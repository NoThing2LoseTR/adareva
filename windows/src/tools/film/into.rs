use super::formats::{Family, Format};
use super::plan::{self, Goal, Own, Wish};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct As {
    pub format: &'static Format,
    pub at: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Keeps {
    Film,
    Sound,
    Moving,
    Still,
    Words,
}

pub fn keeps(f: &Format) -> Keeps {
    match (f.id, f.group.family()) {
        ("gif" | "apng" | "webp", _) => Keeps::Moving,
        (_, Family::Video) => Keeps::Film,
        (_, Family::Sound) => Keeps::Sound,
        (_, Family::Subtitles) => Keeps::Words,
        _ => Keeps::Still,
    }
}

const SHOWN: [(Family, &[&str]); 6] = [
    (Family::Video, &["mp4", "mkv", "mov", "webm", "avi", "m4v", "wmv", "mpg", "ts", "flv", "3gp"]),
    (Family::Sound, &["mp3", "m4a", "wav", "flac", "ogg", "opus", "aac", "wma", "m4r", "ac3"]),
    (Family::Pictures, &["gif", "webp", "png", "jpg", "apng", "avif", "heic", "tiff", "bmp", "ico", "svg", "psd"]),
    (Family::Subtitles, &["srt", "vtt", "ass"]),
    (Family::Documents, &["pdf", "docx"]),
    (Family::Books, &[]),
];

pub fn list(own: &Own, is: Option<&'static Format>, mp4: &'static Format, offered: &[&'static Format]) -> Vec<(Family, Vec<&'static Format>)> {
    let itself = is.filter(|f| f.made && keeps(f) == Keeps::Film);
    let has = |f: &Format| match keeps(f) {
        Keeps::Sound => own.sound.is_some(),
        Keeps::Words => own.words,
        _ => true,
    };
    let mut all: Vec<&'static Format> = vec![mp4];
    for f in itself.into_iter().chain(offered.iter().copied()) {
        if !all.contains(&f) && has(f) {
            all.push(f);
        }
    }
    let under = |(family, known): &(Family, &[&str])| {
        let mut these: Vec<&'static Format> = all.iter().copied().filter(|f| f.group.family() == *family).collect();
        these.sort_by_key(|f| known.iter().position(|id| *id == f.id).unwrap_or(known.len()));
        (*family, these)
    };
    SHOWN.iter().map(under).filter(|(_, these)| !these.is_empty()).collect()
}

fn takes(f: &Format, codec: &str) -> bool {
    match f.id {
        "mp4" | "mkv" => matches!(codec, "h264" | "hevc" | "av1"),
        "mov" | "m4v" | "ts" | "m2ts" => matches!(codec, "h264" | "hevc"),
        _ => false,
    }
}

const MOVING_SIDE: u32 = 720;

pub fn counts(own: &Own, wish: &Wish, f: &Format) -> Wish {
    match keeps(f) {
        Keeps::Film => Wish { goal: Goal::Source, exact: wish.exact || !takes(f, &own.codec), ..wish.clone() },
        Keeps::Sound => Wish { time: wish.time, ..Wish::default() },
        Keeps::Moving => Wish { goal: Goal::Source, silent: false, exact: true, ..wish.clone() },
        Keeps::Still => Wish { goal: Goal::Source, silent: false, time: None, ..wish.clone() },
        Keeps::Words => Wish::default(),
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum First {
    Itself,
    Film(Wish),
    Sound(Wish),
    Picture(Wish),
}

pub fn first(own: &Own, counts: Wish, f: &Format) -> First {
    let whole = counts.is_whole(own);
    match keeps(f) {
        Keeps::Words => First::Itself,
        Keeps::Still => First::Picture(Wish { common: true, ..counts }),
        _ if whole => First::Itself,
        Keeps::Film => First::Film(counts),
        Keeps::Sound => First::Sound(counts),
        Keeps::Moving => {
            let side = counts.side.unwrap_or(u32::MAX).min(MOVING_SIDE);
            let (w, h) = counts.crop(own).map_or((own.w, own.h), |(w, h, ..)| (w, h));
            First::Film(Wish { silent: true, common: true, side: (w.min(h) > side).then_some(side), ..counts })
        }
    }
}

pub fn is_there(own: &Own, counts: &Wish, is: Option<&'static Format>, f: &Format) -> bool {
    keeps(f) == Keeps::Film && is.is_some_and(|is| is.id == f.id) && counts.is_whole(own)
}

pub fn copies(own: &Own, counts: &Wish, f: &Format) -> bool {
    keeps(f) == Keeps::Film && takes(f, &own.codec) && (counts.is_whole(own) || counts.copies(own))
}

fn words(a: &[&str]) -> Vec<String> {
    a.iter().map(|w| w.to_string()).collect()
}

pub fn sound_args(own: &Own, wish: &Wish, from: &str, to: &str) -> Vec<String> {
    let mut a = plan::seek(own, wish.span(own).0);
    a.extend(words(&["-i", from, "-t", &plan::time(wish.seconds(own)), "-map", "0:a:0", "-vn", "-sn", "-dn", "-c:a", "flac", "-f", "flac", to]));
    a
}

pub fn picture_args(own: &Own, wish: &Wish, at: f64, from: &str, to: &str) -> Vec<String> {
    let last = own.seconds - 1.5 / own.fps.max(1.0);
    let (mut a, ahead) = plan::open_at(own, at.min(last).max(0.0), false, from);
    if ahead > 0.0 {
        a.extend(words(&["-ss", &plan::time(ahead)]));
    }
    let n = plan::Numbers { size: wish.size(own), fps: own.fps, video: 0, sound: 0 };
    a.extend(words(&["-map", "0:V:0", "-frames:v", "1", "-vf", &plan::filters(own, wish, &n), "-c:v", "png", "-update", "1", "-f", "image2", to]));
    a
}

#[cfg(test)]
mod tests {
    use super::super::formats::by_id;
    use super::*;

    fn f(id: &str) -> &'static Format {
        by_id(id).unwrap()
    }

    fn film() -> Own {
        Own { w: 3840, h: 2160, fps: 30.0, seconds: 60.0, rate: 60e6, codec: "h264".into(), sound: Some("aac".into()), wide: 1.0, boxed: true, bytes: 450_000_000, ..Own::default() }
    }

    fn cut() -> Wish {
        Wish { time: Some((10.0, 20.0)), ..Wish::default() }
    }

    fn made(own: &Own, wish: &Wish, id: &str) -> First {
        first(own, counts(own, wish, f(id)), f(id))
    }

    #[test]
    fn the_known_ones_come_first_under_their_headings() {
        let offered: Vec<&'static Format> = ["avi", "3g2", "mkv", "wv", "mp3", "bmp", "gif", "srt", "pdf", "cbz"].map(f).into();
        let shown = |own: &Own, is: &str| list(own, Some(f(is)), f("mp4"), &offered).iter().map(|(_, these)| these.iter().map(|f| f.id).collect::<Vec<_>>().join(" ")).collect::<Vec<_>>();
        assert_eq!(shown(&film(), "mp4"), ["mp4 mkv avi 3g2", "mp3 wv", "gif bmp", "pdf", "cbz"]);
        let own = Own { sound: None, words: true, ..film() };
        assert_eq!(shown(&own, "webm"), ["mp4 mkv webm avi 3g2", "gif bmp", "srt", "pdf", "cbz"]);
        assert_eq!(list(&film(), Some(f("ifo")), f("mp4"), &[]), [(Family::Video, vec![f("mp4")])]);
    }

    #[test]
    fn a_film_goes_into_another_one_as_it_is_where_that_takes_it() {
        let own = film();
        assert_eq!((made(&own, &Wish::default(), "mkv"), made(&own, &Wish::default(), "webm")), (First::Itself, First::Itself));
        assert_eq!(made(&own, &cut(), "mkv"), First::Film(cut()));
        let copies = |own: &Own, wish: &Wish, id| copies(own, &counts(own, wish, f(id)), f(id));
        assert!(copies(&own, &cut(), "mkv") && copies(&own, &Wish::default(), "mov") && !copies(&own, &Wish::default(), "webm"));
        assert!(!copies(&own, &Wish { mirror: true, ..Wish::default() }, "mkv"));
        assert!(!copies(&Own { codec: "av1".into(), ..own.clone() }, &Wish::default(), "mov"));
        assert_eq!(made(&own, &cut(), "webm"), First::Film(Wish { exact: true, ..cut() }));
        let there = |is, id, wish: &Wish| is_there(&own, &counts(&own, wish, f(id)), Some(f(is)), f(id));
        assert!(there("mkv", "mkv", &Wish::default()) && !there("mkv", "mkv", &cut()) && !there("mkv", "mov", &Wish::default()) && !there("mp4", "mp3", &Wish::default()));
    }

    #[test]
    fn only_what_is_left_of_it_counts() {
        let own = film();
        let all = Wish { turn: 1, mirror: true, part: [0.0, 0.0, 0.5, 1.0], silent: true, side: Some(1080), ..cut() };
        assert_eq!((made(&own, &Wish { silent: true, ..Wish::default() }, "mp3"), made(&own, &all, "mp3")), (First::Itself, First::Sound(cut())));
        assert_eq!(made(&own, &all, "srt"), First::Itself);
        let First::Picture(w) = made(&own, &all, "png") else { panic!() };
        assert!(w.time.is_none() && w.turn == 1 && w.mirror && w.side == Some(1080) && w.common);
        assert_eq!(made(&own, &Wish { silent: true, ..Wish::default() }, "gif"), First::Itself);
        let First::Film(w) = made(&own, &cut(), "gif") else { panic!() };
        assert!(w.silent && w.exact && w.side == Some(720) && w.time == cut().time);
        let First::Film(w) = made(&Own { w: 640, h: 360, ..own }, &cut(), "webp") else { panic!() };
        assert_eq!(w.side, None);
    }

    #[test]
    fn the_sound_and_the_picture_are_taken_where_they_are_wanted() {
        let own = film();
        let s = sound_args(&own, &cut(), "a.mp4", "a.flac").join(" ");
        assert_eq!(s, "-seek_timestamp 1 -ss 10.000000 -i a.mp4 -t 10.000000 -map 0:a:0 -vn -sn -dn -c:a flac -f flac a.flac");
        let p = |own: &Own, wish: &Wish, at| picture_args(own, wish, at, "a.ts", "a.png").join(" ");
        let part = Wish { part: [0.0, 0.0, 0.5, 1.0], ..Wish::default() };
        assert_eq!(p(&own, &part, 5.0), "-seek_timestamp 1 -ss 5.000000 -i a.ts -map 0:V:0 -frames:v 1 -vf crop=1920:2160:0:0,format=yuv420p -c:v png -update 1 -f image2 a.png");
        assert!(p(&own, &part, 60.0).contains("-ss 59.950000 "));
        assert!(p(&Own { boxed: false, ..own.clone() }, &part, 20.0).starts_with("-seek_timestamp 1 -ss 8.000000 -i a.ts -ss 12.000000 "));
        assert!(p(&own, &part, 0.0).starts_with("-i a.ts "));
    }
}
