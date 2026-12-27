use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::UNIX_EPOCH;

use serde::{Deserialize, Serialize};
use windows::Foundation::TimeSpan;
use windows::Media::Editing::{MediaClip, MediaComposition, VideoFramePrecision};
use windows::Storage::StorageFile;
use windows::Storage::Streams::{DataReader, IRandomAccessStream};
use windows::System::UserProfile::LockScreen;
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};
use windows::core::{HSTRING, Interface};

use super::Film;
use crate::log;

const MAX_W: u32 = 3840;
const MAX_H: u32 = 2160;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
struct Done {
    from: String,
}

static ONE: Mutex<()> = Mutex::new(());

fn folder() -> PathBuf {
    let dir = crate::config::data_dir().join("wallpapers");
    let _ = std::fs::create_dir_all(&dir);
    dir
}

fn done_file(folder: &Path) -> PathBuf {
    folder.join("lock.json")
}

fn yours(folder: &Path) -> PathBuf {
    folder.join("lock-yours.jpg")
}

fn remember(folder: &Path, from: String) {
    if let Err(e) = crate::kept::save(&done_file(folder), &Done { from }) {
        log::debug(&format!("lock.json: {e}"));
    }
}

pub fn frame_size(w: u32, h: u32) -> (u32, u32) {
    if w == 0 || h == 0 {
        return (1920, 1080);
    }
    let k = (MAX_W as f64 / w as f64).min(MAX_H as f64 / h as f64).min(1.0);
    (((w as f64 * k).round() as u32).max(1), ((h as f64 * k).round() as u32).max(1))
}

pub fn frame_at(duration: i64) -> i64 {
    (duration / 3).max(0)
}

pub(crate) fn stamp(film: &Film) -> String {
    let (len, secs) = std::fs::metadata(&film.file)
        .map(|m| (m.len(), m.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs())))
        .unwrap_or((0, 0));
    format!("{}|{len}|{secs}", film.file)
}

pub fn set(film: Film) {
    let _ = std::thread::Builder::new().name("lock-screen".into()).spawn(move || {
        let _one = ONE.lock();
        let (folder, key) = (folder(), stamp(&film));
        let done: Done = crate::kept::load(&done_file(&folder));
        if done.from == key {
            return;
        }
        own_apartment();
        if done.from.is_empty()
            && let Err(e) = keep(&yours(&folder))
        {
            log::debug(&format!("the lock screen's own picture: {e}"));
        }
        match make_and_set(&film) {
            Ok(()) => remember(&folder, key),
            Err(e) => log::debug(&format!("lock screen: {e}")),
        }
    });
}

pub fn give_back() {
    let folder = folder();
    if crate::kept::load::<Done>(&done_file(&folder)).from.is_empty() {
        return;
    }
    let _ = std::thread::Builder::new().name("lock-screen".into()).spawn(move || back_in(&folder));
}

pub fn leave(app: &Path) {
    let folder = app.join("data").join("wallpapers");
    if yours(&folder).is_file() {
        let _ = std::thread::spawn(move || back_in(&folder)).join();
    }
}

fn back_in(folder: &Path) {
    let _one = ONE.lock();
    own_apartment();
    let own = yours(folder);
    if own.is_file() {
        let set = || StorageFile::GetFileFromPathAsync(&HSTRING::from(own.as_path()))?.join().and_then(|f| LockScreen::SetImageFileAsync(&f)?.join());
        if let Err(e) = set() {
            log::debug(&format!("the lock screen's own picture: {e}"));
            return;
        }
        let _ = std::fs::remove_file(&own);
    }
    remember(folder, String::new());
}

fn own_apartment() {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    }
}

fn keep(file: &Path) -> windows::core::Result<()> {
    let bytes = read(&LockScreen::GetImageStream()?)?;
    crate::kept::write_plain(file, &bytes).map_err(|e| windows::core::Error::new(windows::Win32::Foundation::E_FAIL, e.to_string()))
}

fn make_and_set(film: &Film) -> windows::core::Result<()> {
    LockScreen::SetImageStreamAsync(&take(film)?)?.join()
}

pub(crate) fn frame(film: &Film) -> windows::core::Result<Vec<u8>> {
    read(&take(film)?)
}

fn read(stream: &IRandomAccessStream) -> windows::core::Result<Vec<u8>> {
    let size = stream.Size()? as u32;
    let reader = DataReader::CreateDataReader(&stream.GetInputStreamAt(0)?)?;
    reader.LoadAsync(size)?.join()?;
    let mut bytes = vec![0u8; size as usize];
    reader.ReadBytes(&mut bytes)?;
    Ok(bytes)
}

fn take(film: &Film) -> windows::core::Result<IRandomAccessStream> {
    let file = StorageFile::GetFileFromPathAsync(&HSTRING::from(film.file.as_str()))?.join()?;
    let clip = MediaClip::CreateFromFileAsync(&file)?.join()?;
    let at = frame_at(clip.OriginalDuration()?.duration);
    let comp = MediaComposition::new()?;
    comp.Clips()?.Append(&clip)?;
    let (w, h) = frame_size(film.w, film.h);
    let picture = comp.GetThumbnailAsync(TimeSpan { duration: at }, w as i32, h as i32, VideoFramePrecision::NearestFrame)?.join()?;
    picture.cast()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_frame_keeps_the_films_shape_up_to_4k() {
        assert_eq!(frame_size(3840, 2160), (3840, 2160));
        assert_eq!(frame_size(1080, 1920), (1080, 1920), "portrait as it is");
        assert_eq!(frame_size(7680, 4320), (3840, 2160));
        assert_eq!(frame_size(5120, 1440), (3840, 1080), "ultrawide");
        assert_eq!(frame_size(0, 0), (1920, 1080), "size unknown");
    }

    #[test]
    fn whose_picture_it_is_stands_in_a_file() {
        let dir = std::env::temp_dir().join(format!("np-lock-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let from = || crate::kept::load::<Done>(&done_file(&dir)).from;
        assert!(from().is_empty(), "nothing of ours yet");
        remember(&dir, "film|1|2".into());
        assert_eq!(from(), "film|1|2");
        assert!(!yours(&dir).is_file());
        back_in(&dir);
        assert!(from().is_empty());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_frame_is_a_third_of_the_way_in() {
        assert_eq!(frame_at(1_500_000_000), 500_000_000);
        assert_eq!(frame_at(0), 0);
        assert_eq!(frame_at(-5), 0);
    }
}
