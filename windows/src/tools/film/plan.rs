use serde_json::Value;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Own {
    pub w: u32,
    pub h: u32,
    pub fps: f64,
    pub seconds: f64,
    pub rate: f64,
    pub codec: String,
    pub sound: Option<String>,
    pub words: bool,
    pub deep: bool,
    pub hdr: Option<&'static str>,
    pub woven: bool,
    pub wide: f64,
    pub start: f64,
    pub boxed: bool,
    pub bytes: u64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Goal {
    #[default]
    Source,
    YouTube,
    WhatsApp,
    Discord,
    Mail,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Wish {
    pub time: Option<(f64, f64)>,
    pub turn: u8,
    pub mirror: bool,
    pub part: [f64; 4],
    pub silent: bool,
    pub goal: Goal,
    pub side: Option<u32>,
    pub exact: bool,
    pub common: bool,
}

pub const ALL_OF_IT: [f64; 4] = [0.0, 0.0, 1.0, 1.0];

impl Default for Wish {
    fn default() -> Wish {
        Wish { time: None, turn: 0, mirror: false, part: ALL_OF_IT, silent: false, goal: Goal::Source, side: None, exact: false, common: false }
    }
}

pub const SIDES: [(u32, &str); 5] = [(2160, "4K"), (1440, "1440p"), (1080, "1080p"), (720, "720p"), (480, "480p")];

pub fn side_name(side: u32) -> String {
    SIDES.iter().find(|(s, _)| *s == side).map_or_else(|| format!("{side}p"), |(_, n)| n.to_string())
}

const QUALITY: u32 = 18;
pub const TRIES: usize = 3;
const SHARP: f64 = 0.045;
const PLENTY: f64 = 0.2;
const LEAST: f64 = 90_000.0;

impl Goal {
    pub const ALL: [Goal; 5] = [Goal::Source, Goal::YouTube, Goal::WhatsApp, Goal::Discord, Goal::Mail];

    pub fn id(self) -> &'static str {
        match self {
            Goal::Source => "source",
            Goal::YouTube => "youtube",
            Goal::WhatsApp => "whatsapp",
            Goal::Discord => "discord",
            Goal::Mail => "mail",
        }
    }

    pub fn by_id(id: &str) -> Option<Goal> {
        Goal::ALL.into_iter().find(|g| g.id() == id)
    }

    pub fn mb(self) -> Option<u32> {
        match self {
            Goal::Source | Goal::YouTube => None,
            Goal::WhatsApp => Some(64),
            Goal::Discord => Some(20),
            Goal::Mail => Some(18),
        }
    }

    pub fn most(self) -> Option<u32> {
        (self == Goal::WhatsApp).then_some(720)
    }

    fn common(self) -> bool {
        self.mb().is_some()
    }

    fn fps(self) -> f64 {
        match self {
            Goal::Source => f64::INFINITY,
            Goal::WhatsApp => 30.0,
            _ => 60.0,
        }
    }

    fn sound(self) -> u32 {
        match self {
            Goal::Source => 256_000,
            Goal::YouTube => 384_000,
            _ => 128_000,
        }
    }
}

fn even(v: f64) -> u32 {
    ((v / 2.0).round() as u32 * 2).max(2)
}

pub fn bytes(mb: u32) -> u64 {
    u64::from(mb) * 1_000_000
}

impl Own {
    pub fn turned(&self, turn: u8) -> (u32, u32) {
        if turn % 2 == 1 { (self.h, self.w) } else { (self.w, self.h) }
    }

    pub fn worth(&self) -> f64 {
        let k = match self.codec.as_str() {
            "hevc" | "vp9" => 1.6,
            "av1" => 2.0,
            "mpeg2video" | "mjpeg" | "prores" | "dnxhd" | "rawvideo" => 0.6,
            _ => 1.0,
        };
        self.rate * k
    }
}

impl Wish {
    pub fn span(&self, own: &Own) -> (f64, f64) {
        let (from, to) = self.time.unwrap_or((0.0, own.seconds));
        let from = from.clamp(0.0, own.seconds.max(0.0));
        (from, to.clamp(from, own.seconds.max(from)))
    }

    pub fn seconds(&self, own: &Own) -> f64 {
        let (from, to) = self.span(own);
        to - from
    }

    pub fn crop(&self, own: &Own) -> Option<(u32, u32, u32, u32)> {
        let (w, h) = own.turned(self.turn);
        let [x, y, pw, ph] = self.part.map(|v| if v.is_finite() { v.clamp(0.0, 1.0) } else { 0.0 });
        let part = |v: f64, all: u32| ((v * f64::from(all) / 2.0).round() as u32 * 2).clamp(2, (all & !1).max(2));
        let (cw, ch) = (part(pw, w), part(ph, h));
        if cw >= w & !1 && ch >= h & !1 {
            return None;
        }
        let at = |v: f64, all: u32, own: u32| ((v * f64::from(all) / 2.0).round() as u32 * 2).min((all - own.min(all)) & !1);
        Some((cw, ch, at(x, w, cw), at(y, h, ch)))
    }

    fn kept(&self, own: &Own) -> (u32, u32) {
        let (w, h) = own.turned(self.turn);
        self.crop(own).map_or((w, h), |(w, h, ..)| (w, h))
    }

    pub fn size(&self, own: &Own) -> (u32, u32) {
        sized(self.kept(own), self.side)
    }

    fn untouched(&self, own: &Own) -> bool {
        let same = self.side.is_none_or(|s| s == own.w.min(own.h));
        self.crop(own).is_none() && self.turn.is_multiple_of(4) && !self.mirror && same
    }

    pub fn copies(&self, own: &Own) -> bool {
        let common = self.common || self.goal.common();
        let known: &[&str] = if common { &["h264"] } else { &["h264", "hevc", "av1"] };
        let cut = self.time.is_some() && self.span(own).0 > 0.0;
        let good = !(common && (own.deep || own.hdr.is_some())) && !own.woven && (own.wide - 1.0).abs() < 0.01;
        let small = self.goal.most().is_none_or(|m| own.w.min(own.h) <= m) && self.goal.mb().is_none_or(|mb| self.taken_over(own) <= bytes(mb) as f64 * 0.95);
        self.untouched(own) && known.contains(&own.codec.as_str()) && good && small && !(cut && self.exact)
    }

    pub fn taken_over(&self, own: &Own) -> f64 {
        let part = if own.seconds > 0.0 { self.seconds(own) / own.seconds } else { 1.0 };
        let sound = if self.silent { 0.0 } else { 1.0 };
        let all = if sound == 0.0 && own.rate > 0.0 { own.rate * own.seconds / 8.0 } else { own.bytes as f64 };
        all * part
    }

    pub fn is_whole(&self, own: &Own) -> bool {
        let whole = self.time.is_none() || (self.seconds(own) - own.seconds).abs() < 0.05;
        whole && self.untouched(own) && !(self.silent && own.sound.is_some())
    }

    pub fn is_there(&self, own: &Own) -> bool {
        let heard = own.sound.as_deref().is_none_or(|s| matches!(s, "aac" | "mp3"));
        own.boxed && heard && self.is_whole(own) && self.copies(own)
    }

    fn sounds(&self, own: &Own) -> bool {
        !self.silent && own.sound.is_some()
    }
}

fn sized(own: (u32, u32), side: Option<u32>) -> (u32, u32) {
    let k = side.map_or(1.0, |s| f64::from(s) / f64::from(own.0.min(own.1).max(1)));
    (even(f64::from(own.0) * k), even(f64::from(own.1) * k))
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Numbers {
    pub size: (u32, u32),
    pub fps: f64,
    pub video: u32,
    pub sound: u32,
}

fn recommended(size: (u32, u32), fps: f64) -> f64 {
    let quick = fps > 32.0;
    let points = f64::from(size.0) * f64::from(size.1);
    let per = match points {
        p if p > 6_000_000.0 => if quick { 68.0 } else { 45.0 },
        p if p > 3_000_000.0 => if quick { 24.0 } else { 16.0 },
        p if p > 1_500_000.0 => if quick { 12.0 } else { 8.0 },
        p if p > 700_000.0 => if quick { 7.5 } else { 5.0 },
        _ => if quick { 4.0 } else { 2.5 },
    };
    per * 1e6
}

pub fn numbers(own: &Own, wish: &Wish, less: f64) -> Option<Numbers> {
    let kept = wish.kept(own);
    let known = if own.fps.is_finite() && own.fps > 0.0 { own.fps } else { 30.0 };
    let fps = known.min(wish.goal.fps());
    if own.w == 0 || own.h == 0 {
        return None;
    }
    let Some(mb) = wish.goal.mb() else {
        let size = wish.size(own);
        let points = |s: (u32, u32)| f64::from(s.0) * f64::from(s.1);
        let same = own.worth() * 1.5 * (points(size) / f64::from(own.w) / f64::from(own.h)).powf(0.75);
        let video = same.max(recommended(size, fps)).min(200e6);
        return Some(Numbers { size, fps, video: video as u32, sound: if wish.sounds(own) { wish.goal.sound() } else { 0 } });
    };
    let seconds = wish.seconds(own);
    if !(seconds.is_finite() && seconds > 0.0) {
        return None;
    }
    let all = bytes(mb) as f64 * 8.0 * 0.96 * less / seconds;
    let sound = match all {
        _ if !wish.sounds(own) => 0.0,
        a if a >= 900_000.0 => 128_000.0,
        a if a >= 250_000.0 => 96_000.0,
        _ => 64_000.0,
    };
    let video = all - sound;
    if video < LEAST {
        return None;
    }
    let short = kept.0.min(kept.1);
    let most = wish.side.unwrap_or(1080).min(wish.goal.most().unwrap_or(u32::MAX)).min(short);
    let bits = |s: (u32, u32), fps: f64, each: f64| f64::from(s.0) * f64::from(s.1) * fps * each;
    let slow = fps.min(30.0);
    let sides = [most, 1080, 720, 540, 480, 360];
    let mut fitting = sides.into_iter().filter(|s| *s <= most).map(|s| sized(kept, Some(s)));
    let size = fitting.find(|s| video >= bits(*s, slow, SHARP)).unwrap_or_else(|| sized(kept, Some(most.min(360))));
    let fps = if fps > slow && video >= bits(size, slow, SHARP) * 1.5 { fps } else { slow };
    let had = if own.rate > 0.0 { own.worth() * 1.5 } else { f64::INFINITY };
    let video = video.min(bits(size, fps, PLENTY)).min(had.max(LEAST));
    Some(Numbers { size, fps, video: video as u32, sound: sound as u32 })
}

pub fn less(mb: u32, made: u64, before: f64) -> f64 {
    before * (bytes(mb) as f64 / made.max(1) as f64).min(1.0) * 0.96
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Coder {
    Copy,
    Nvidia,
    Amd,
    Intel,
    Plain,
}

pub const CARDS: [Coder; 3] = [Coder::Nvidia, Coder::Amd, Coder::Intel];

pub fn coders(own: &Own, wish: &Wish, cards: &[Coder]) -> Vec<Coder> {
    let mut all = Vec::new();
    if wish.copies(own) {
        all.push(Coder::Copy);
    }
    if wish.goal.mb().is_none() {
        all.extend(cards);
    }
    all.push(Coder::Plain);
    all
}

fn words(a: &[&str]) -> Vec<String> {
    a.iter().map(|w| w.to_string()).collect()
}

fn stays_bright(own: &Own, wish: &Wish) -> bool {
    own.hdr.is_some() && matches!(wish.goal, Goal::Source | Goal::YouTube) && !wish.common
}

pub const TAMED: &str = "zscale=t=linear:npl=100,format=gbrpf32le,zscale=p=bt709,tonemap=tonemap=hable:desat=0,zscale=t=bt709:m=bt709:r=tv";

pub fn filters(own: &Own, wish: &Wish, n: &Numbers) -> String {
    let mut f: Vec<String> = Vec::new();
    if own.woven {
        f.push("bwdif=mode=send_frame:deint=interlaced".into());
    }
    if (own.wide - 1.0).abs() >= 0.01 {
        let (w, h) = (own.w, own.h);
        f.push(format!("scale={}:{},setsar=1", even(f64::from(w)), even(f64::from(h))));
    }
    match wish.turn % 4 {
        1 => f.push("transpose=clock".into()),
        2 => f.push("hflip,vflip".into()),
        3 => f.push("transpose=cclock".into()),
        _ => {}
    }
    if wish.mirror {
        f.push("hflip".into());
    }
    if let Some((w, h, x, y)) = wish.crop(own) {
        f.push(format!("crop={w}:{h}:{x}:{y}"));
    }
    if n.size != wish.kept(own) {
        f.push(format!("scale={}:{}:flags=lanczos", n.size.0, n.size.1));
    }
    if n.fps < own.fps - 0.5 {
        f.push(format!("fps={}", n.fps));
    }
    let bright = stays_bright(own, wish);
    if own.hdr.is_some() && !bright {
        f.push(TAMED.into());
    }
    f.push(if bright { "format=yuv420p10le" } else { "format=yuv420p" }.into());
    f.join(",")
}

fn quality(coder: Coder, bright: bool, most: f64) -> Vec<String> {
    let q = QUALITY.to_string();
    let (room, most) = (format!("{}", (most * 2.0) as u64), format!("{}", most as u64));
    let better = (QUALITY + 2).to_string();
    let mut a = match (coder, bright) {
        (Coder::Nvidia, false) => words(&["-c:v", "h264_nvenc", "-preset", "p6", "-tune", "hq", "-rc", "vbr", "-cq", &q, "-b:v", "0", "-spatial-aq", "1", "-profile:v", "high"]),
        (Coder::Nvidia, true) => words(&["-c:v", "hevc_nvenc", "-preset", "p6", "-tune", "hq", "-rc", "vbr", "-cq", &q, "-b:v", "0", "-spatial-aq", "1", "-profile:v", "main10"]),
        (Coder::Amd, false) => words(&["-c:v", "h264_amf", "-quality", "quality", "-rc", "cqp", "-qp_i", &q, "-qp_p", &q, "-qp_b", &better]),
        (Coder::Amd, true) => words(&["-c:v", "hevc_amf", "-quality", "quality", "-rc", "cqp", "-qp_i", &q, "-qp_p", &q]),
        (Coder::Intel, false) => words(&["-c:v", "h264_qsv", "-preset", "slow", "-global_quality", &q]),
        (Coder::Intel, true) => words(&["-c:v", "hevc_qsv", "-preset", "slow", "-global_quality", &q]),
        (_, false) => words(&["-c:v", "libx264", "-preset", "medium", "-crf", &q, "-profile:v", "high"]),
        (_, true) => words(&["-c:v", "libx265", "-preset", "medium", "-crf", &q, "-x265-params", "log-level=error"]),
    };
    if matches!(coder, Coder::Nvidia | Coder::Plain) {
        a.extend(words(&["-maxrate", &most, "-bufsize", &room]));
    }
    if bright {
        a.extend(words(&["-tag:v", "hvc1"]));
    }
    a
}

const NOWHERE: &str = if cfg!(windows) { "NUL" } else { "/dev/null" };

pub fn time(t: f64) -> String {
    format!("{t:.6}")
}

pub fn open_at(own: &Own, start: f64, copy: bool, from: &str) -> (Vec<String>, f64) {
    let ahead = if own.boxed || copy { 0.0 } else { start.min(LOOK_BACK) };
    let mut a = if start > ahead { seek(own, start - ahead) } else { Vec::new() };
    a.extend(words(&["-i", from]));
    (a, ahead)
}

pub fn runs(own: &Own, wish: &Wish, coder: Coder, less: f64, from: &str, to: &str, log: &str) -> Option<Vec<Vec<String>>> {
    let (start, _) = wish.span(own);
    let (mut head, ahead) = open_at(own, start, coder == Coder::Copy, from);
    if ahead > 0.0 {
        head.extend(words(&["-ss", &time(ahead)]));
    }
    if wish.time.is_some() {
        head.extend(words(&["-t", &time(wish.seconds(own))]));
    }
    head.extend(words(&["-map", "0:V:0", "-sn", "-dn"]));
    let end = words(&["-movflags", "+faststart", "-f", "mp4", to]);
    let aac = own.sound.as_deref() == Some("aac");
    let sound = |bits: u32, copy: bool, two: bool| -> Vec<String> {
        if !wish.sounds(own) {
            return words(&["-an"]);
        }
        let mut a = words(&["-map", "0:a:0"]);
        if copy {
            a.extend(words(&["-c:a", "copy"]));
        } else {
            a.extend(words(&["-c:a", "aac", "-b:a", &bits.to_string()]));
            a.extend(if two { words(&["-ac", "2", "-ar", "48000"]) } else { Vec::new() });
        }
        a
    };
    if coder == Coder::Copy {
        let mut a = head;
        a.extend(words(&["-c:v", "copy"]));
        if own.codec == "hevc" {
            a.extend(words(&["-tag:v", "hvc1"]));
        }
        a.extend(sound(256_000, aac || own.sound.as_deref() == Some("mp3"), false));
        a.extend(end);
        return Some(vec![a]);
    }
    let n = numbers(own, wish, less)?;
    let seen = words(&["-vf", &filters(own, wish, &n)]);
    if wish.goal.mb().is_none() {
        let mut a = head;
        a.extend(seen);
        a.extend(quality(coder, stays_bright(own, wish), f64::from(n.video) * 1.5));
        if let Some(how) = own.hdr.filter(|_| stays_bright(own, wish)) {
            a.extend(words(&["-color_primaries", "bt2020", "-color_trc", how, "-colorspace", "bt2020nc"]));
        }
        if wish.goal == Goal::YouTube {
            let gap = (n.fps / 2.0).round().max(1.0).to_string();
            a.extend(words(&["-g", &gap, "-bf", "2"]));
        }
        a.extend(sound(n.sound, aac && wish.goal == Goal::Source, wish.goal != Goal::Source));
        a.extend(end);
        return Some(vec![a]);
    }
    let rate = |k: f64| format!("{}", (f64::from(n.video) * k) as u64);
    let write = |pass: &str| {
        let mut a = head.clone();
        a.extend(seen.clone());
        a.extend(words(&["-c:v", "libx264", "-preset", "medium", "-profile:v", "high", "-b:v", &rate(1.0), "-maxrate", &rate(2.0), "-bufsize", &rate(4.0), "-pass", pass, "-passlogfile", log]));
        a
    };
    let mut first = write("1");
    first.extend(words(&["-an", "-f", "mp4", NOWHERE]));
    let mut second = write("2");
    second.extend(sound(n.sound, false, true));
    second.extend(end);
    Some(vec![first, second])
}

pub const PROBE: [&str; 6] = [
    "-v",
    "error",
    "-show_entries",
    "stream=codec_type,codec_name,width,height,avg_frame_rate,r_frame_rate,bit_rate,pix_fmt,color_transfer,field_order,sample_aspect_ratio:stream_side_data=rotation:stream_tags=rotate,BPS:stream_disposition=attached_pic:format=start_time,duration,bit_rate,size,format_name",
    "-of",
    "json",
];

fn number(v: &Value) -> Option<f64> {
    v.as_str().and_then(|t| t.trim().parse().ok()).or_else(|| v.as_f64()).filter(|n: &f64| n.is_finite())
}

fn ratio(v: &Value, sign: char) -> Option<f64> {
    let (a, b) = v.as_str()?.split_once(sign)?;
    let (a, b): (f64, f64) = (a.trim().parse().ok()?, b.trim().parse().ok()?);
    (a > 0.0 && b > 0.0).then_some(a / b)
}

const WORDS: [&str; 19] = [
    "subrip", "srt", "ass", "ssa", "webvtt", "mov_text", "text", "microdvd", "sami", "realtext", "subviewer", "subviewer1", "jacosub", "mpl2", "pjs", "vplayer", "stl", "eia_608", "ttml",
];

pub fn own(v: &Value) -> Option<Own> {
    let all = v.get("streams")?.as_array()?;
    let of = |kind: &str| all.iter().find(|s| s["codec_type"] == kind && s.pointer("/disposition/attached_pic").and_then(Value::as_u64) != Some(1));
    let s = of("video")?;
    let side = |name: &str| s.get(name).and_then(Value::as_u64).and_then(|n| u32::try_from(n).ok()).filter(|n| *n > 0);
    let (mut w, mut h) = (side("width")?, side("height")?);
    let wide = ratio(&s["sample_aspect_ratio"], ':').unwrap_or(1.0);
    if (wide - 1.0).abs() >= 0.01 {
        w = even(f64::from(w) * wide);
    }
    let turned = s["side_data_list"].as_array().into_iter().flatten().filter_map(|d| number(&d["rotation"])).chain(s.pointer("/tags/rotate").and_then(number)).any(|r| (r.abs() - 90.0).abs() < 1.0 || (r.abs() - 270.0).abs() < 1.0);
    if turned {
        std::mem::swap(&mut w, &mut h);
    }
    let seconds = number(&v["format"]["duration"]).unwrap_or(0.0).max(0.0);
    let whole = || number(&v["format"]["bit_rate"]).or_else(|| number(&v["format"]["size"]).filter(|_| seconds > 0.0).map(|b| b * 8.0 / seconds));
    let sound = of("audio");
    let heard = sound.map_or(0.0, |a| number(&a["bit_rate"]).unwrap_or(128_000.0));
    let rate = number(&s["bit_rate"]).or_else(|| s.pointer("/tags/BPS").and_then(number)).or_else(|| whole().map(|r| (r - heard).max(0.0))).unwrap_or(0.0);
    let word = |name: &str| s[name].as_str().unwrap_or_default().to_lowercase();
    let dots = word("pix_fmt");
    Some(Own {
        w,
        h,
        fps: ratio(&s["avg_frame_rate"], '/').or_else(|| ratio(&s["r_frame_rate"], '/')).filter(|f| *f < 1000.0).unwrap_or(30.0),
        seconds,
        rate,
        codec: word("codec_name"),
        sound: sound.map(|a| a["codec_name"].as_str().unwrap_or_default().to_lowercase()),
        words: all.iter().any(|s| s["codec_type"] == "subtitle" && s["codec_name"].as_str().is_some_and(|c| WORDS.contains(&c))),
        deep: dots.contains("10") || dots.contains("12") || dots.starts_with("p01"),
        hdr: ["smpte2084", "arib-std-b67"].into_iter().find(|t| word("color_transfer") == *t),
        woven: matches!(word("field_order").as_str(), "tt" | "bb" | "tb" | "bt"),
        wide,
        start: number(&v["format"]["start_time"]).unwrap_or(0.0),
        boxed: v["format"]["format_name"].as_str().unwrap_or_default().split(',').any(|f| f == "mp4"),
        bytes: number(&v["format"]["size"]).unwrap_or(0.0) as u64,
    })
}

pub fn seek(own: &Own, at: f64) -> Vec<String> {
    let at = at + own.start;
    if at > 0.0 { words(&["-seek_timestamp", "1", "-ss", &time(at)]) } else { Vec::new() }
}

const LOOK_BACK: f64 = 12.0;

pub fn before_args(own: &Own, at: f64) -> Vec<String> {
    words(&["-v", "error", "-select_streams", "V:0", "-show_entries", "packet=pts_time,flags", "-of", "csv=p=0", "-read_intervals", &format!("{}%{}", time((at - LOOK_BACK).max(0.0) + own.start), time(at + own.start + 0.05))])
}

pub fn before(own: &Own, said: &str, at: f64) -> Option<f64> {
    let whole = |l: &str| {
        let mut f = l.trim().split(',');
        let t: f64 = f.next()?.trim().parse().ok()?;
        f.next()?.contains('K').then_some(t)
    };
    let near = (1.0 / own.fps.max(1.0)).clamp(0.02, 0.05);
    said.lines().filter_map(whole).map(|t| t - own.start).rfind(|t| *t <= at + near).map(|t| t.max(0.0))
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Tag {
    For(Goal),
    Side(u32),
    Cropped,
    Shorter,
    Turned,
    Silent,
    Edited,
    Same,
}

pub fn tag(own: &Own, wish: &Wish) -> Tag {
    if wish.goal != Goal::Source {
        return Tag::For(wish.goal);
    }
    let shorter = wish.time.is_some() && (wish.seconds(own) - own.seconds).abs() >= 0.05;
    let sized = wish.side.filter(|s| *s != own.w.min(own.h));
    let all = [
        wish.crop(own).map(|_| Tag::Cropped),
        shorter.then_some(Tag::Shorter),
        (!wish.turn.is_multiple_of(4) || wish.mirror).then_some(Tag::Turned),
        wish.silent.then_some(Tag::Silent),
        sized.map(Tag::Side),
    ];
    let mut all = all.into_iter().flatten();
    match (all.next(), all.next()) {
        (Some(one), None) => one,
        (Some(_), Some(_)) => Tag::Edited,
        _ => Tag::Same,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn film(w: u32, h: u32, fps: f64, seconds: f64) -> Own {
        Own { w, h, fps, seconds, rate: 60e6, codec: "h264".into(), sound: Some("aac".into()), wide: 1.0, boxed: true, bytes: (60e6 * seconds / 8.0) as u64, ..Own::default() }
    }

    fn to(goal: Goal) -> Wish {
        Wish { goal, ..Wish::default() }
    }

    fn told(own: &Own, wish: &Wish, coder: Coder) -> String {
        runs(own, wish, coder, 1.0, "in.mkv", "out.mp4", "log").unwrap().iter().map(|r| r.join(" ")).collect::<Vec<_>>().join(" | ")
    }

    #[test]
    fn what_ffprobe_says_is_read_as_the_film_is_shown() {
        let v = json!({"streams": [
            {"codec_type": "audio", "codec_name": "aac", "bit_rate": "192000"},
            {"codec_type": "video", "codec_name": "mjpeg", "width": 600, "height": 600, "disposition": {"attached_pic": 1}},
            {"codec_type": "video", "codec_name": "hevc", "width": 3840, "height": 2160, "avg_frame_rate": "60000/1001", "pix_fmt": "yuv420p10le", "color_transfer": "arib-std-b67",
             "sample_aspect_ratio": "1:1", "field_order": "progressive", "side_data_list": [{"rotation": -90}]}
        ], "format": {"duration": "12.5", "bit_rate": "50192000", "size": "78425000", "format_name": "mov,mp4,m4a,3gp,3g2,mj2"}});
        let o = own(&v).unwrap();
        assert_eq!((o.w, o.h, o.codec.as_str(), o.sound.as_deref()), (2160, 3840, "hevc", Some("aac")));
        assert_eq!((o.rate, o.seconds, o.deep, o.hdr, o.woven, o.boxed, o.bytes), (50e6, 12.5, true, Some("arib-std-b67"), false, true, 78_425_000));
        assert!((o.fps - 59.94).abs() < 0.01);
        let v = json!({"streams": [{"codec_type": "video", "codec_name": "mpeg2video", "width": 720, "height": 576, "avg_frame_rate": "25/1", "sample_aspect_ratio": "64:45", "field_order": "tt"}], "format": {"duration": "2"}});
        let o = own(&v).unwrap();
        assert_eq!((o.w, o.h, o.woven, o.sound, o.rate), (1024, 576, true, None, 0.0));
        assert!(own(&json!({"streams": [{"codec_type": "audio"}]})).is_none() && own(&json!({})).is_none());
    }

    #[test]
    fn a_picture_that_stays_as_it_is_is_taken_over() {
        let own = film(3840, 2160, 60.0, 100.0);
        assert!(Wish::default().copies(&own) && Wish::default().is_there(&own) && to(Goal::YouTube).is_there(&own));
        assert!(!Wish::default().is_there(&Own { boxed: false, ..own.clone() }), "an MKV becomes an MP4");
        let cut = Wish { time: Some((10.0, 20.0)), ..Wish::default() };
        assert!(cut.copies(&own) && !cut.is_there(&own));
        assert_eq!(told(&own, &cut, Coder::Copy), "-seek_timestamp 1 -ss 10.000000 -i in.mkv -t 10.000000 -map 0:V:0 -sn -dn -c:v copy -map 0:a:0 -c:a copy -movflags +faststart -f mp4 out.mp4");
        assert!(!Wish { exact: true, ..cut.clone() }.copies(&own));
        assert!(Wish { exact: true, time: Some((0.0, 20.0)), ..Wish::default() }.copies(&own), "its end is exact as it is");
        for w in [Wish { turn: 1, ..cut.clone() }, Wish { mirror: true, ..cut.clone() }, Wish { part: [0.1, 0.0, 0.5, 1.0], ..cut.clone() }, Wish { side: Some(1080), ..cut.clone() }, to(Goal::Discord)] {
            assert!(!w.copies(&own) && coders(&own, &w, &[])[..] == [Coder::Plain], "{w:?}");
        }
        assert!(Wish { side: Some(2160), silent: true, ..Wish::default() }.copies(&own));
        assert!(told(&own, &Wish { silent: true, ..Wish::default() }, Coder::Copy).contains(" -an "));
        let hevc = Own { codec: "hevc".into(), sound: Some("opus".into()), ..own.clone() };
        assert!(Wish::default().copies(&hevc) && !Wish { common: true, ..Wish::default() }.copies(&hevc));
        let said = told(&hevc, &Wish::default(), Coder::Copy);
        assert!(said.contains("-tag:v hvc1") && said.contains("-c:a aac -b:a 256000"), "{said}");
        assert_eq!(coders(&own, &cut, &CARDS), [Coder::Copy, Coder::Nvidia, Coder::Amd, Coder::Intel, Coder::Plain]);
    }

    #[test]
    fn a_part_of_the_picture_stays_in_whole_pairs_of_points() {
        let own = film(3840, 2160, 30.0, 10.0);
        let middle = Wish { part: [0.25, 0.25, 0.5, 0.5], ..Wish::default() };
        assert_eq!((middle.crop(&own), middle.size(&own)), (Some((1920, 1080, 960, 540)), (1920, 1080)));
        let upright = Wish { turn: 1, part: [0.0, 0.5, 1.0, 0.5], ..Wish::default() };
        assert_eq!((upright.crop(&own), upright.size(&own)), (Some((2160, 1920, 0, 1920)), (2160, 1920)));
        let said = told(&own, &upright, Coder::Plain);
        assert!(said.contains("-vf transpose=clock,crop=2160:1920:0:1920,format=yuv420p -c:v libx264"), "{said}");
        for part in [[0.9, 0.9, 0.5, 0.5], [0.0, 0.0, 0.0, 0.0], [0.333, 0.777, 0.111, 0.2], [f64::NAN, -1.0, 2.0, 0.5]] {
            let (w, h, x, y) = Wish { part, ..Wish::default() }.crop(&own).unwrap();
            assert!(w >= 2 && h >= 2 && x + w <= 3840 && y + h <= 2160 && [w, h, x, y].iter().all(|v| v.is_multiple_of(2)), "{part:?}: {w} {h} {x} {y}");
        }
        assert_eq!(Wish { part: [0.0001, 0.0, 0.9999, 1.0], ..Wish::default() }.crop(&own), None);
    }

    #[test]
    fn a_film_gets_the_size_it_is_asked_for() {
        let own = film(3840, 2160, 30.0, 10.0);
        let at = |own: &Own, side| Wish { side: Some(side), ..Wish::default() }.size(own);
        assert_eq!((at(&own, 1440), at(&own, 1080), at(&own, 720), at(&own, 480)), ((2560, 1440), (1920, 1080), (1280, 720), (854, 480)));
        assert_eq!(at(&film(1080, 1920, 30.0, 1.0), 720), (720, 1280));
        assert_eq!(at(&film(1920, 1080, 30.0, 1.0), 2160), (3840, 2160), "bigger when asked");
        assert_eq!(at(&film(2560, 1080, 30.0, 1.0), 720), (1706, 720));
        assert_eq!((side_name(2160), side_name(1080), side_name(600)), ("4K".into(), "1080p".into(), "600p".into()));
        let said = told(&own, &Wish { side: Some(1080), ..Wish::default() }, Coder::Nvidia);
        assert!(said.contains("scale=1920:1080:flags=lanczos,format=yuv420p -c:v h264_nvenc") && said.contains("-cq 18") && said.contains("-c:a copy"), "{said}");
    }

    #[test]
    fn made_anew_it_gets_as_many_bits_as_it_had() {
        let own = film(3840, 2160, 60.0, 10.0);
        let bits = |own: &Own, w: &Wish| f64::from(numbers(own, w, 1.0).unwrap().video) / 1e6;
        assert_eq!(bits(&own, &Wish { turn: 1, ..Wish::default() }), 90.0);
        assert!((bits(&own, &Wish { side: Some(1080), ..Wish::default() }) - 31.8).abs() < 0.1);
        let poor = Own { rate: 1e6, ..own.clone() };
        assert_eq!(bits(&poor, &to(Goal::YouTube)), 68.0);
        assert!(bits(&Own { codec: "hevc".into(), ..own.clone() }, &Wish::default()) > 140.0);
        assert!(bits(&Own { rate: 1e12, ..own }, &Wish::default()) <= 200.0);
    }

    #[test]
    fn youtube_gets_what_it_asks_for() {
        let own = Own { sound: Some("opus".into()), codec: "vp9".into(), ..film(1920, 1080, 60.0, 10.0) };
        let said = told(&own, &Wish { side: Some(1440), ..to(Goal::YouTube) }, Coder::Plain);
        assert!(said.contains("scale=2560:1440") && said.contains("-crf 18") && said.contains("-g 30 -bf 2") && said.contains("-b:a 384000 -ac 2 -ar 48000"), "{said}");
        let bright = Own { hdr: Some("smpte2084"), deep: true, ..film(3840, 2160, 30.0, 10.0) };
        let said = told(&bright, &Wish { mirror: true, ..to(Goal::YouTube) }, Coder::Plain);
        assert!(said.contains("format=yuv420p10le") && said.contains("libx265") && said.contains("-color_trc smpte2084") && !said.contains("tonemap"), "{said}");
        assert!(told(&bright, &to(Goal::WhatsApp), Coder::Plain).contains("tonemap=hable"));
    }

    #[test]
    fn a_film_gets_as_sharp_as_the_room_allows() {
        let one = |goal, seconds, w, h, fps| numbers(&film(w, h, fps, seconds), &to(goal), 1.0);
        let short = one(Goal::Discord, 20.0, 3840, 2160, 60.0).unwrap();
        assert_eq!((short.size, short.fps, short.sound), ((1920, 1080), 60.0, 128_000));
        assert_eq!(one(Goal::Discord, 90.0, 1920, 1080, 30.0).unwrap().size, (1280, 720));
        assert_eq!(one(Goal::Discord, 90.0, 1920, 1080, 60.0).unwrap().fps, 30.0, "sharp rather than smooth");
        assert_eq!(one(Goal::Discord, 800.0, 1920, 1080, 30.0).unwrap().size, (640, 360));
        assert_eq!(one(Goal::Discord, 7_200.0, 1920, 1080, 30.0), None, "two hours don't fit into 20 MB");
        for s in [5.0, 20.0, 45.0, 120.0, 400.0, 900.0] {
            let n = one(Goal::Discord, s, 1920, 1080, 30.0).unwrap();
            assert!(f64::from(n.video + n.sound) * s / 8.0 <= 19_210_000.0, "{s}: {n:?}");
        }
        assert_eq!(one(Goal::Discord, 90.0, 1080, 1920, 30.0).unwrap().size, (720, 1280));
        assert_eq!(one(Goal::Mail, 10.0, 320, 240, 30.0).unwrap().size, (320, 240));
        assert_eq!(numbers(&film(1920, 1080, 30.0, 45.0), &Wish { silent: true, ..to(Goal::Mail) }, 1.0).unwrap().sound, 0);
        assert_eq!(one(Goal::Mail, f64::NAN, 1920, 1080, 30.0), None);
        let w = one(Goal::WhatsApp, 60.0, 3840, 2160, 60.0).unwrap();
        assert_eq!((w.size, w.fps), ((1280, 720), 30.0));
        assert_eq!(one(Goal::WhatsApp, 700.0, 3840, 2160, 60.0).unwrap().size, (854, 480));
        let small = Own { rate: 4e6, bytes: 5_000_000, ..film(1280, 720, 30.0, 10.0) };
        for g in [Goal::WhatsApp, Goal::Discord, Goal::Mail] {
            assert!(to(g).is_there(&small) && to(g).copies(&small));
            assert!(!to(g).is_there(&Own { boxed: false, ..small.clone() }) && !to(g).copies(&Own { codec: "hevc".into(), ..small.clone() }));
        }
        assert!(!to(Goal::WhatsApp).copies(&Own { w: 1920, h: 1080, ..small.clone() }) && to(Goal::Discord).copies(&Own { w: 1920, h: 1080, ..small }));
        let piece = Wish { time: Some((10.0, 12.0)), ..to(Goal::Discord) };
        assert!(piece.copies(&film(1920, 1080, 30.0, 100.0)) && !to(Goal::Discord).copies(&film(1920, 1080, 30.0, 100.0)));
        let cut = Wish { time: Some((3_000.0, 3_020.0)), ..to(Goal::Discord) };
        assert_eq!(numbers(&film(1920, 1080, 30.0, 7_200.0), &cut, 1.0).unwrap().size, (1920, 1080));
        let poor = Own { rate: 1_000_000.0, ..film(1920, 1080, 30.0, 10.0) };
        assert_eq!(numbers(&poor, &to(Goal::Discord), 1.0).unwrap().video, 1_500_000);
    }

    #[test]
    fn what_has_to_fit_is_looked_at_twice() {
        let r = runs(&film(1920, 1080, 30.0, 60.0), &to(Goal::Discord), Coder::Plain, 1.0, "a.mp4", "b.mp4", "log").unwrap();
        assert_eq!(r.len(), 2);
        let said = |i: usize| r[i].join(" ");
        assert!(said(0).contains("-pass 1") && said(0).ends_with(&format!("-an -f mp4 {NOWHERE}")) && said(1).contains("-pass 2") && said(1).ends_with("-f mp4 b.mp4"), "{r:?}");
        let next = less(20, 25_000_000, 1.0);
        assert!((next - 0.768).abs() < 0.001);
        let own = film(1920, 1080, 30.0, 300.0);
        assert!(numbers(&own, &to(Goal::Discord), next).unwrap().video < numbers(&own, &to(Goal::Discord), 1.0).unwrap().video);
    }

    #[test]
    fn it_begins_at_the_last_whole_picture() {
        let own = film(1920, 1080, 30.0, 60.0);
        let before = |said: &str, at: f64| super::before(&own, said, at);
        assert_eq!(before("8.341333,K__\n8.375000,___\n", 9.9), Some(8.341333));
        assert_eq!((before("4.000000,K__\n10.010000,K__\n", 10.0), before("4.0,K__\n10.021,K__\n", 10.0), before("4.0,K__\n10.045,K__\n", 10.0)), (Some(10.01), Some(10.021), Some(4.0)));
        assert_eq!((before("12.0,K__", 10.0), before("", 1.0), before("N/A,K__", 1.0), before("0.000000,K__", 1.0)), (None, None, None, Some(0.0)));
        let tv = Own { start: 1.4, ..own.clone() };
        assert_eq!((super::before(&tv, "9.400000,K__", 9.9).map(|t| (t * 1e6).round() / 1e6), before_args(&tv, 9.9)[9].as_str()), (Some(8.0), "1.400000%11.350000"));
    }

    #[test]
    fn a_new_film_is_called_after_what_was_done_to_it() {
        let own = film(3840, 2160, 30.0, 10.0);
        let of = |w: Wish| tag(&own, &w);
        assert_eq!(of(to(Goal::YouTube)), Tag::For(Goal::YouTube));
        assert_eq!(of(Wish { side: Some(1080), ..Wish::default() }), Tag::Side(1080));
        assert_eq!(of(Wish { part: [0.0, 0.0, 0.5, 1.0], ..Wish::default() }), Tag::Cropped);
        assert_eq!(of(Wish { time: Some((1.0, 3.0)), ..Wish::default() }), Tag::Shorter);
        assert_eq!(of(Wish { time: Some((1.0, 3.0)), turn: 1, ..Wish::default() }), Tag::Edited);
        assert_eq!((of(Wish { silent: true, ..Wish::default() }), of(Wish::default())), (Tag::Silent, Tag::Same));
        assert!(Goal::ALL.iter().all(|g| Goal::by_id(g.id()) == Some(*g)) && Goal::by_id("x").is_none());
    }
}
