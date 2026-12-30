use super::*;
use crate::ui::painter::shot;

fn own() -> Own {
    super::super::plan::own(&serde_json::json!({
        "streams": [
            {"codec_type": "video", "codec_name": "h264", "width": 3840, "height": 2160, "avg_frame_rate": "60/1", "pix_fmt": "yuv420p", "bit_rate": "60000000"},
            {"codec_type": "audio", "codec_name": "aac", "bit_rate": "192000"}
        ],
        "format": {"duration": "100.0", "size": "752400000", "start_time": "0"}
    }))
    .unwrap()
}

fn view() -> View {
    let mut v = View::new("Match.mp4".into());
    v.take(own());
    v.size = (START.0, START.1);
    v.pic.set(RectF { x: 100.0, y: 50.0, w: 400.0, h: 225.0 });
    v.film.set(RectF { x: 100.0 - GRIP, y: 400.0, w: 1000.0 + 2.0 * GRIP, h: 54.0 });
    v
}

const START: (f32, f32) = (1200.0, 780.0);

#[test]
fn nothing_is_wanted_until_something_is_chosen() {
    let mut v = view();
    assert!(!v.touched() && !v.can_save() && v.wish() == Wish::default());
    v.set_silent();
    assert!(v.touched());
    v.reset();
    assert!(!v.touched());
    let coming = Coming { size: (3840, 2160), copy: true, span: (0.0, 100.0), there: false, long: false, bytes: None };
    v.coming = Some(coming.clone());
    assert!(v.can_save());
    v.coming = Some(Coming { there: true, ..coming.clone() });
    assert!(!v.can_save());
    v.coming = Some(Coming { long: true, ..coming });
    assert!(!v.can_save());
}

#[test]
fn another_type_is_chosen_and_an_mp4_again() {
    let f = |id| crate::tools::filee::formats::by_id(id).unwrap();
    let mut v = view();
    v.at = 12.0;
    v.set_goal(Goal::Discord);
    v.set_into(f("gif"));
    assert!(v.goal == Goal::Source && v.touched() && v.save_as() == Some(As { format: f("gif"), at: 12.0 }));
    v.set_goal(Goal::WhatsApp);
    assert!(v.save_as().is_none());
    v.set_goal(Goal::Source);
    v.set_into(f("mkv"));
    v.set_into(f("mp4"));
    assert!(v.save_as().is_none() && !v.touched());
    v.set_into(f("mp3"));
    v.reset();
    assert!(v.save_as().is_none() && !v.touched());
}

#[test]
fn the_ends_of_the_strip_are_dragged() {
    let mut v = view();
    assert_eq!(v.press((100.0 - 5.0, 420.0)), Some(Do::Show));
    assert_eq!(v.drag((300.0 - 5.0, 420.0)), Do::Seek);
    assert!((v.from - 20.0).abs() < 0.01 && (v.at - 20.0).abs() < 0.01, "{} {}", v.from, v.at);
    assert_eq!(v.release(), Do::Show);
    v.press((1100.0 + 5.0, 420.0));
    v.drag((600.0 + 5.0, 420.0));
    assert!((v.to - 50.0).abs() < 0.01);
    v.drag((0.0, 420.0));
    assert!((v.to - v.from - SHORTEST).abs() < 1e-6);
    v.release();
    assert_eq!(v.wish().time, Some((v.from, v.to)));
    assert_eq!(v.press((800.0, 420.0)), Some(Do::Seek));
    assert!((v.at - 70.0).abs() < 0.01);
    v.drag((5000.0, 420.0));
    assert!(v.at < 100.0 && v.at > 99.9);
    v.release();
    v.begin_here();
    assert!(v.from <= v.to - SHORTEST + 1e-9);
}

#[test]
fn the_frame_is_dragged_by_its_corners_and_moved_by_its_middle() {
    let mut v = view();
    v.raw = Some((100.0, 50.0));
    assert_eq!(v.arrows(), Some((-1, -1)));
    v.raw = Some((300.0, 50.0));
    assert_eq!(v.arrows(), Some((0, -1)));
    v.raw = Some((300.0, 150.0));
    assert_eq!(v.arrows(), None, "all of it can't be moved");
    v.press((100.0, 50.0));
    v.drag((200.0, 50.0 + 112.5));
    assert_eq!(v.release(), Do::Show);
    let near = |a: Part, b: Part| a.iter().zip(b).all(|(a, b)| (a - b).abs() < 0.01);
    assert!(near(v.part, [0.25, 0.5, 0.75, 0.5]), "{:?}", v.part);
    v.raw = Some((300.0, 200.0));
    assert_eq!(v.arrows(), Some((0, 0)));
    v.press((300.0, 200.0));
    v.drag((260.0, 100.0));
    v.release();
    assert!(near(v.part, [0.15, 0.056, 0.75, 0.5]), "{:?}", v.part);
    v.press((300.0, 100.0));
    assert_eq!(v.release(), Do::Toggle);
    v.set_shape(3);
    let square = |v: &View| (v.part[2] * 16.0 / (v.part[3] * 9.0) - 1.0).abs() < 0.02;
    assert!(square(&v), "{:?}", v.part);
    let f = v.frame_rect();
    v.press((f.x + f.w, f.y + f.h));
    v.drag((f.x + f.w - 40.0, f.y + f.h));
    v.release();
    assert!(square(&v), "{:?}", v.part);
}

#[test]
fn turned_the_frame_and_its_shape_turn_too() {
    let mut v = view();
    v.set_shape(1);
    v.turn_to(true);
    assert_eq!((v.turn, SHAPES[v.shape].0, v.seen()), (1, "9:16", (2160, 3840)));
    v.turn_to(false);
    assert_eq!((v.turn, SHAPES[v.shape].0), (0, "16:9"));
    v.flip();
    v.turn_to(true);
    assert_eq!((v.turn, v.mirror), (3, true));
    v.set_shape(4);
    v.turn_to(true);
    assert_eq!(v.shape, 0, "5:4 isn't in the list");
}

#[test]
fn what_has_to_fit_does_not_get_bigger() {
    let mut v = view();
    v.set_side(Some(2160));
    v.set_goal(Goal::WhatsApp);
    assert_eq!(v.side, None);
    assert!(v.allowed(720) && !v.allowed(1080));
    v.set_goal(Goal::Discord);
    assert!(v.allowed(2160));
    v.set_goal(Goal::YouTube);
    assert!(SIDES.iter().all(|(s, _)| v.allowed(*s)));
}

#[test]
fn a_picture_is_asked_for_as_big_as_it_is_seen() {
    let mut v = view();
    assert_eq!(v.wanted(1.0, 1920.0), (400, 226));
    assert_eq!(v.wanted(2.0, 1920.0), (800, 450));
    assert_eq!(v.wanted(8.0, 1920.0), (1920, 1080));
    v.pic.set(RectF { x: 0.0, y: 0.0, w: 225.0, h: 400.0 });
    v.turn = 1;
    assert_eq!(v.wanted(1.0, 1920.0), (400, 226));
}

fn check(v: &View, hits: &[(RectF, Hit)]) {
    let (w, h) = v.size;
    for (i, (r, hit)) in hits.iter().enumerate() {
        assert!(r.x >= 0.0 && r.y >= 0.0 && r.x + r.w <= w + 0.5 && r.y + r.h <= h + 0.5, "{hit:?} {r:?}");
        for (o, other) in &hits[i + 1..] {
            let over = r.x + 0.5 < o.x + o.w && o.x + 0.5 < r.x + r.w && r.y + 0.5 < o.y + o.h && o.y + 0.5 < r.y + r.h;
            assert!(!over, "{hit:?} {r:?} over {other:?} {o:?}");
        }
    }
}

fn shown(name: &str, size: (f32, f32), set: impl Fn(&mut Painter, &mut View)) {
    shot::take(name, size.0 as u32, size.1 as u32, |p| {
        let mut v = view();
        v.size = size;
        let pictures = |p: &mut Painter, v: &mut View| {
            v.frame = Some(shot::landscape(p, 960, 540, 2));
            for i in 0..STRIP {
                v.strip[i] = Some(shot::landscape(p, 96, 54, i % 3));
            }
        };
        pictures(p, &mut v);
        v.at = 31.0;
        v.coming = Some(Coming { size: (3840, 2160), copy: true, span: (0.0, 100.0), there: true, long: false, bytes: Some(752_400_000) });
        set(p, &mut v);
        if crate::i18n::rtl() {
            p.mirror(size.0);
        }
        let mut hits = Vec::new();
        v.draw(p, true, &mut hits);
        if v.clamp_scroll() {
            hits.clear();
            v.draw(p, true, &mut hits);
        }
        check(&v, &hits);
    });
}

#[test]
#[ignore = "a picture to look at"]
fn picture_film_window() {
    shot::speak();
    shown("film", START, |_, _| {});
    shown("film-kirpilan", START, |_, v| {
        v.set_goal(Goal::Discord);
        (v.from, v.to, v.at) = (12.4, 48.0, 30.0);
        v.part = [0.3, 0.05, 0.28, 0.9];
        v.shape = 2;
        v.coming = Some(Coming { size: (608, 1080), copy: false, span: (12.4, 48.0), there: false, long: false, bytes: None });
    });
    shown("film-kesilen", START, |_, v| {
        (v.from, v.to, v.playing) = (13.5, 48.0, true);
        v.coming = Some(Coming { size: (3840, 2160), copy: true, span: (12.0, 48.0), there: false, long: false, bytes: Some(270_000_000) });
        v.raw = Some((400.0, 300.0));
    });
    shown("film-yapilan", START, |_, v| {
        v.set_goal(Goal::YouTube);
        v.turn_to(true);
        v.flip();
        v.set_silent();
        v.job = Some((Step::Converting, 0.42));
        v.coming = Some(Coming { size: (2160, 3840), copy: false, span: (0.0, 100.0), there: false, long: false, bytes: None });
    });
    shown("film-biten", START, |_, v| {
        v.set_side(Some(1080));
        v.made = Some((PathBuf::from(r"D:\Match - 1080p.mp4"), (752_400_000, 214_000_000)));
        v.coming = Some(Coming { size: (1920, 1080), copy: false, span: (0.0, 100.0), there: false, long: false, bytes: None });
    });
    shown("film-kucuk", (900.0, 560.0), |_, v| {
        v.set_goal(Goal::WhatsApp);
        v.from = 5.0;
        v.scroll = 120.0;
        v.coming = Some(Coming { size: (1280, 720), copy: false, span: (5.0, 100.0), there: false, long: true, bytes: None });
    });
    for (name, id, scroll) in [("film-uzanti", "mkv", 560.0), ("film-uzanti-ses", "mp3", 900.0), ("film-uzanti-gif", "gif", 9000.0)] {
        shown(name, START, |_, v| {
            let all: Vec<_> = crate::tools::filee::table::ALL.iter().filter(|f| f.made && FILMS.contains(&f.id)).collect();
            let of = |id: &str| *all.iter().find(|f| f.id == id).unwrap();
            let need = vec![(of("gif"), vec![packs::by_id("filee").unwrap()])];
            v.kinds = Kinds { all: into::list(&own(), None, all.iter().find(|f| f.id == "mp4").unwrap(), &all), need };
            v.set_into(all.iter().find(|f| f.id == id).unwrap());
            v.scroll = scroll;
            v.coming = Some(Coming { size: (3840, 2160), copy: id == "mkv", span: (0.0, 100.0), there: false, long: false, bytes: (id == "mkv").then_some(752_400_000) });
        });
    }
    shown("film-okunamayan", (900.0, 560.0), |_, v| {
        v.own = None;
        v.trouble = Some(tr("The video can't be read").into());
    });
    shown("film-goruntusuz", (900.0, 560.0), |_, v| {
        (v.frame, v.blind) = (None, true);
        v.set_side(Some(4320));
        v.failed = Some(tr("This file couldn't be converted").into());
        v.coming = Some(Coming { size: (7680, 4320), copy: false, span: (0.0, 100.0), there: false, long: false, bytes: None });
    });
}

const FILMS: [&str; 88] = [
    "3g2", "3gp", "aac", "ac3", "aiff", "amr", "apng", "ass", "au", "avi", "avif", "bmp", "caf", "cbz", "cur", "dds", "docx", "dv", "eac3", "eps", "flac", "flv", "gif", "heic", "hwpx", "icns", "ico", "jp2", "jpg", "jxl", "lrc", "m2ts",
    "m4a", "m4b", "m4r", "m4v", "miff", "mka", "mkv", "mng", "mov", "mp2", "mp3", "mp4", "mpg", "mxf", "odg", "ogg", "ogv", "opus", "pam", "pcx", "pdf", "pdn", "pfm", "png", "ppm", "ps", "psb", "psd", "qoi", "ras", "sgi", "smi", "srt", "sub", "svg",
    "tga", "tiff", "ts", "tta", "ttml", "vob", "voc", "vtf", "vtt", "w64", "wav", "wbmp", "weba", "webm", "webp", "wma", "wmv", "wv", "xbm", "xcf", "xpm",
];
