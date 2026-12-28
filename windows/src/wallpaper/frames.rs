use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use super::desk::{self, Slot};
use super::video::{Film, lock, note};
use super::{JOB, Kept, NOT_KEPT, NOT_SET, SETTLE, desk_now, dir, in_ours, keep_yours, ours, own_slots, read_kept, same_path, settled, show_again, write_kept};
use crate::i18n::either;
use crate::log;
use crate::render::image::save_cut;

pub(super) const FRAME: &str = "frame-";
const SOON: Duration = Duration::from_millis(1500);
const OVER: Duration = Duration::from_millis(2500);
const TIMES: usize = 3;
const HOUR: Duration = Duration::from_secs(3600);

#[derive(Clone, Debug, PartialEq)]
pub struct Want {
    pub screen: String,
    pub size: (u32, u32),
    pub film: Film,
}

#[derive(Clone, Debug, Default)]
pub struct Ask {
    pub want: Vec<Want>,
    pub films: Vec<Film>,
    pub changed: bool,
    pub wait: Duration,
}

static LATEST: AtomicU64 = AtomicU64::new(0);
static AGAIN: Mutex<Vec<Instant>> = Mutex::new(Vec::new());

pub fn sync(ask: Ask, up: impl FnOnce() + Send + 'static) {
    let me = LATEST.fetch_add(1, Ordering::Relaxed) + 1;
    if ask.want.is_empty() && !any(&dir()) {
        return;
    }
    crate::net::spawn("frames", move || {
        std::thread::sleep(ask.wait.max(SOON));
        let one = JOB.lock().unwrap_or_else(|e| e.into_inner());
        if LATEST.load(Ordering::Relaxed) != me {
            return;
        }
        let put = put(&dir(), &ask);
        drop(one);
        match put {
            Ok(true) if !ask.want.is_empty() => {
                note(either("izin ekranında görünecek kareler masaüstüne kondu", "frames of the videos were put under them, for the question for permission"));
                std::thread::sleep(OVER);
                up();
            }
            Ok(_) => {}
            Err(e) => log::debug(&format!("frames: {e}")),
        }
    });
}

pub fn leave(app: &Path) {
    let folder = app.join("data").join("wallpapers");
    if any(&folder)
        && let Err(e) = put(&folder, &Ask::default())
    {
        log::debug(&format!("frames: {e}"));
    }
}

fn any(folder: &Path) -> bool {
    std::fs::read_dir(folder).into_iter().flatten().flatten().any(|f| f.file_name().to_string_lossy().starts_with(FRAME))
}

pub(super) fn is_frame(path: &str, folder: &Path) -> bool {
    let p = Path::new(path);
    in_ours(p, folder) && p.file_name().is_some_and(|n| n.to_string_lossy().to_lowercase().starts_with(FRAME))
}

fn mark(film: &Film) -> String {
    let hash = lock::stamp(film).bytes().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3));
    format!("{FRAME}{hash:016x}_")
}

fn file_of(folder: &Path, w: &Want) -> PathBuf {
    folder.join(format!("{}{}x{}.jpg", mark(&w.film), w.size.0, w.size.1))
}

fn done_with(name: &str, now: &[Slot], films: &[Film], folder: &Path) -> bool {
    let shown = now.iter().any(|s| same_path(Path::new(&s.path), &folder.join(name)));
    name.starts_with(FRAME) && !shown && !films.iter().any(|f| name.starts_with(&mark(f)))
}

fn clean(folder: &Path, now: &[Slot], films: &[Film]) {
    let elsewhere: Vec<Slot> = desk::on_virtual_desktops().into_iter().map(|path| Slot { screen: String::new(), path }).collect();
    let shown: Vec<Slot> = now.iter().cloned().chain(elsewhere).collect();
    for f in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        if done_with(&f.file_name().to_string_lossy(), &shown, films, folder) {
            let _ = std::fs::remove_file(f.path());
        }
    }
}

fn target(now: &[Slot], want: &[(String, PathBuf)], kept: &Kept, folder: &Path) -> Vec<Slot> {
    let own = own_slots(kept, now, folder);
    let one = |(s, own): (&Slot, Slot)| match want.iter().find(|(screen, _)| screen.eq_ignore_ascii_case(&s.screen)) {
        Some((_, file)) => Slot { screen: s.screen.clone(), path: file.to_string_lossy().into_owned() },
        None if is_frame(&s.path, folder) => own,
        None => s.clone(),
    };
    now.iter().zip(own).map(one).collect()
}

fn same(a: &[Slot], b: &[Slot]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(a, b)| a.screen == b.screen && same_path(Path::new(&a.path), Path::new(&b.path)))
}

fn may_again(times: &mut Vec<Instant>, now: Instant) -> bool {
    times.retain(|t| now.duration_since(*t) < HOUR);
    let ok = times.len() < TIMES;
    if ok {
        times.push(now);
    }
    ok
}

fn put(folder: &Path, ask: &Ask) -> Result<bool, String> {
    let now = desk::now().map_err(|e| format!("Windows doesn't say what it shows: {:#010x}", e.code().0))?;
    if now.is_empty() {
        return Err("no screen".into());
    }
    let mut files = Vec::new();
    for w in ask.want.iter().filter(|w| now.iter().any(|s| s.screen.eq_ignore_ascii_case(&w.screen))) {
        let file = file_of(folder, w);
        match if file.is_file() { Ok(()) } else { make(w, &file) } {
            Ok(()) => files.push((w.screen.clone(), file)),
            Err(e) => log::debug(&format!("frames: {e}")),
        }
    }
    let kept = read_kept(folder)?;
    let goal = target(&now, &files, &kept, folder);
    let films = goal.iter().any(|s| is_frame(&s.path, folder));
    let runs = films && desk::slide_show().is_some();
    if same(&now, &goal) && !runs && (ask.changed || !films || for_all_is_right(&goal, &kept)) {
        clean(folder, &now, &ask.films);
        return Ok(false);
    }
    if goal.iter().any(|s| s.path.is_empty()) && kept.yours.is_empty() {
        return Err("no picture of the user's own is kept".into());
    }
    if ask.changed && !may_again(&mut AGAIN.lock().unwrap_or_else(|e| e.into_inner()), Instant::now()) {
        return Err("another program puts its picture up again and again: left to it".into());
    }
    let mut next = keep_yours(folder, &now, &kept).map_err(|e| {
        log::debug(&format!("keeping the old wallpaper failed: {e}"));
        NOT_KEPT
    })?;
    if !next.daily.is_empty() && now.iter().any(|s| ours(&s.path, folder).is_some()) {
        next.daily.clear();
        write_kept(folder, &next).map_err(|e| e.to_string())?;
    }
    let way = if films { desk::Way::default() } else { next.way };
    if films {
        desk::set_way(way);
    }
    desk::set_each(&goal).map_err(|e| format!("{NOT_SET}: {:#010x}", e.code().0))?;
    if !settled(|s| same(s, &goal), desk_now, SETTLE) {
        return Err(NOT_SET.into());
    }
    desk::set_way(way);
    let all = desk::for_all(&goal, desk::main_screen().as_deref()).map(|s| s.path.clone()).filter(|_| films).unwrap_or_default();
    if next.all != all {
        next.all = all;
        if let Err(e) = write_kept(folder, &next) {
            log::debug(&format!("kept.json: {e}"));
        }
    }
    if !films {
        show_again(&next);
    }
    let screens = goal.iter().filter(|s| is_frame(&s.path, folder)).count();
    log::debug(&format!("frames: on {screens} of {} screens; for all of them: {}", goal.len(), told(&desk::common(), folder)));
    clean(folder, &goal, &ask.films);
    Ok(true)
}

fn told(path: &str, folder: &Path) -> String {
    let name = path.rsplit(['\\', '/']).next().unwrap_or_default();
    match path {
        "" => "none".into(),
        _ if is_frame(path, folder) => "a frame".into(),
        _ if is_windows_copy(name) => "Windows' own copy".into(),
        _ => path.into(),
    }
}

fn is_windows_copy(name: &str) -> bool {
    name.eq_ignore_ascii_case("TranscodedWallpaper")
}

fn for_all_is_right(goal: &[Slot], kept: &Kept) -> bool {
    desk::for_all(goal, desk::main_screen().as_deref()).is_some_and(|s| is_for_all(&s.path, &desk::common(), &kept.all))
}

fn is_for_all(path: &str, common: &str, set: &str) -> bool {
    let same = |a: &str, b: &str| same_path(Path::new(a), Path::new(b));
    let copy = common.rsplit(['\\', '/']).next().is_some_and(is_windows_copy);
    same(path, common) || (copy && same(path, set))
}

fn make(w: &Want, file: &Path) -> Result<(), String> {
    let part = file.with_extension("part");
    let bytes = lock::frame(&w.film).map_err(|e| format!("no frame of the film: {:#010x}", e.code().0))?;
    save_cut(&bytes, w.size, &part).map_err(|e| format!("the frame wasn't saved: {:#010x}", e.code().0))?;
    std::fs::rename(&part, file).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    const FOLDER: &str = r"E:\App\data\wallpapers";

    fn slot(screen: &str, path: &str) -> Slot {
        Slot { screen: screen.into(), path: path.into() }
    }

    fn kept() -> Kept {
        Kept { yours: vec![("A".into(), "yours-1-0.jpg".into()), ("B".into(), "yours-1-1.png".into())], ..Kept::default() }
    }

    #[test]
    fn the_records_tell_what_is_behind_the_question_for_permission() {
        let t = |p: &str| told(p, Path::new(FOLDER));
        assert_eq!((t(""), t(r"E:\App\data\wallpapers\frame-1_8x8.jpg")), ("none".into(), "a frame".into()));
        assert_eq!(t(r"C:\Users\Ada\AppData\Roaming\Microsoft\Windows\Themes\TranscodedWallpaper"), "Windows' own copy");
        assert_eq!(t(r"C:\Windows\Web\Wallpaper\Windows\img0.jpg"), r"C:\Windows\Web\Wallpaper\Windows\img0.jpg");
    }

    #[test]
    fn a_frame_isnt_put_up_again_because_windows_tells_of_its_own_copy() {
        const A: &str = r"E:\App\data\wallpapers\frame-1_3840x2160.jpg";
        const COPY: &str = r"C:\Users\Ada\AppData\Roaming\Microsoft\Windows\Themes\TranscodedWallpaper";
        assert!(is_for_all(A, A, "") && is_for_all(A, &A.to_uppercase(), ""));
        assert!(is_for_all(A, COPY, A), "that is a copy of it");
        assert!(!is_for_all(A, COPY, ""), "of something else, for all that is known");
        assert!(!is_for_all(A, COPY, r"E:\App\data\wallpapers\frame-2_3840x2160.jpg"));
        assert!(!is_for_all(A, r"C:\Windows\Web\Wallpaper\Windows\img0.jpg", A));
    }

    #[test]
    fn each_film_has_a_frame_of_its_own_for_each_size() {
        let film = |file: &str| Film { file: file.into(), ..Film::default() };
        let want = |size, file: &str| Want { screen: "A".into(), size, film: film(file) };
        let folder = Path::new(FOLDER);
        let a = file_of(folder, &want((3840, 2160), r"C:\a.mp4"));
        assert_eq!(a, file_of(folder, &want((3840, 2160), r"C:\a.mp4")));
        assert_ne!(a, file_of(folder, &want((3840, 2160), r"C:\b.mp4")));
        assert_ne!(a, file_of(folder, &want((1080, 1920), r"C:\a.mp4")));
        assert!(is_frame(&a.to_string_lossy(), folder) && is_frame(&a.to_string_lossy().to_uppercase(), folder));
        assert!(is_frame(r"C:\Old\data\wallpapers\frame-1_2x3.jpg", folder));
        for other in [r"C:\Pictures\frame-1_2x3.jpg", r"E:\App\data\wallpapers\yours-1-0.jpg", ""] {
            assert!(!is_frame(other, folder), "{other}");
        }
    }

    #[test]
    fn screens_with_a_film_get_its_frame_and_others_keep_what_they_have() {
        let folder = Path::new(FOLDER);
        let frame = folder.join("frame-1_3840x2160.jpg");
        let now = [slot("A", r"C:\mine.jpg"), slot("B", r"C:\other.jpg")];
        let goal = target(&now, &[("a".into(), frame.clone())], &Kept::default(), folder);
        assert_eq!(goal, [slot("A", &frame.to_string_lossy()), slot("B", r"C:\other.jpg")]);
        assert!(same(&goal, &target(&goal, &[("A".into(), frame.clone())], &kept(), folder)), "nothing to do any more");
        let back = target(&goal, &[], &kept(), folder);
        assert_eq!(back, [slot("A", &folder.join("yours-1-0.jpg").to_string_lossy()), slot("B", r"C:\other.jpg")]);
        let picked = [slot("A", r"E:\App\data\wallpapers\ps-7_1920x1080.jpg"), slot("B", r"C:\other.jpg")];
        assert!(same(&picked, &target(&picked, &[], &kept(), folder)));
    }

    #[test]
    fn a_frame_stays_while_a_screen_shows_it_or_its_film_is_there() {
        let folder = Path::new(FOLDER);
        let film = |file: &str| Film { file: file.into(), ..Film::default() };
        let name = |file: &str| file_of(folder, &Want { screen: "A".into(), size: (1920, 1080), film: film(file) }).file_name().unwrap().to_string_lossy().into_owned();
        let (a, b) = (name(r"C:\a.mp4"), name(r"C:\b.mp4"));
        let shows = [slot("A", &folder.join(&a).to_string_lossy())];
        assert!(!done_with(&a, &shows, &[], folder), "on the desktop");
        assert!(done_with(&b, &shows, &[film(r"C:\a.mp4")], folder));
        assert!(!done_with(&b, &shows, &[film(r"C:\b.mp4")], folder), "its screen is off: Windows shows it again later");
        for other in ["yours-1-0.jpg", "kept.json", "ps-7_1920x1080.jpg"] {
            assert!(!done_with(other, &[], &[], folder), "{other}");
        }
    }

    #[test]
    fn a_program_that_insists_on_its_picture_gets_its_way_for_an_hour() {
        let start = Instant::now();
        let mut times = Vec::new();
        for i in 0..TIMES as u64 {
            assert!(may_again(&mut times, start + Duration::from_secs(60 * i)));
        }
        assert!(!may_again(&mut times, start + Duration::from_secs(600)));
        assert!(may_again(&mut times, start + HOUR + Duration::from_secs(1)), "the first is an hour ago");
    }
}
