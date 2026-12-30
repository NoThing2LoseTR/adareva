use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;
use std::time::Duration;

use serde_json::Value;
use crate::t;

use crate::jobs::{self, Progress};

const BITS_PER_POINT: f64 = 0.1;
const LEAST_RATE: f64 = 2_000_000.0;
const MOST_RATE: f64 = 40_000_000.0;
const MOST_FPS: f64 = 60.0;

pub const VIDEO_ENDINGS: [&str; 17] = ["mp4", "mkv", "webm", "mov", "m4v", "avi", "wmv", "mpg", "mpeg", "ts", "mts", "m2ts", "vob", "flv", "3gp", "ogv", "gif"];
pub const PICTURE_ENDINGS: [&str; 12] = ["png", "jpg", "jpeg", "jfif", "bmp", "gif", "tif", "tiff", "webp", "heic", "heif", "avif"];

pub fn ending(path: &Path) -> String {
    path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default()
}

pub fn home() -> PathBuf {
    std::env::var_os("HOME").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("/tmp"))
}

pub fn data_dir() -> PathBuf {
    std::env::var_os("XDG_DATA_HOME").map(PathBuf::from).unwrap_or_else(|| home().join(".local/share")).join("adareva")
}

pub fn cache_dir() -> PathBuf {
    std::env::var_os("XDG_CACHE_HOME").map(PathBuf::from).unwrap_or_else(|| home().join(".cache")).join("adareva")
}

#[derive(Clone, Debug, PartialEq)]
pub struct Facts {
    pub w: u32,
    pub h: u32,
    pub fps: f64,
    pub seconds: Option<f64>,
    pub wide: bool,
}

fn ratio(s: &str) -> Option<f64> {
    let (a, b) = s.split_once(['/', ':']).unwrap_or((s, "1"));
    let (a, b): (f64, f64) = (a.trim().parse().ok()?, b.trim().parse().ok()?);
    (a > 0.0 && b > 0.0).then_some(a / b)
}

pub fn parse_facts(v: &Value) -> Option<Facts> {
    let s = v.get("streams")?.as_array()?.first()?;
    let (mut w, mut h) = (s.get("width")?.as_u64()? as u32, s.get("height")?.as_u64()? as u32);
    let points = s.get("sample_aspect_ratio").and_then(Value::as_str).and_then(ratio).unwrap_or(1.0);
    let wide = (points - 1.0).abs() >= 0.01;
    if wide {
        w = even(f64::from(w) * points);
    }
    let turned = s
        .get("side_data_list")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|d| d.get("rotation").and_then(Value::as_f64))
        .chain(s.pointer("/tags/rotate").and_then(Value::as_str).and_then(|r| r.parse().ok()))
        .any(|r: f64| (r.abs() - 90.0).abs() < 1.0 || (r.abs() - 270.0).abs() < 1.0);
    if turned {
        std::mem::swap(&mut w, &mut h);
    }
    let fps = s.get("avg_frame_rate").and_then(Value::as_str).and_then(ratio).or_else(|| s.get("r_frame_rate").and_then(Value::as_str).and_then(ratio)).unwrap_or(30.0);
    let seconds = v.pointer("/format/duration").and_then(Value::as_str).and_then(|d| d.parse::<f64>().ok()).filter(|d| *d > 0.0);
    (w > 0 && h > 0).then_some(Facts { w, h, fps, seconds, wide })
}

pub fn facts(path: &Path) -> Result<Facts, String> {
    let exe = jobs::which("ffprobe").ok_or(t!("ffmpeg kurulu değil"))?;
    let mut cmd = Command::new(exe);
    cmd.args(["-v", "error", "-select_streams", "v:0", "-show_entries", "stream=width,height,avg_frame_rate,r_frame_rate,sample_aspect_ratio:stream_side_data=rotation:stream_tags=rotate:format=duration", "-of", "json"]).arg(path);
    let out = jobs::run(cmd, &Progress::quiet(), Duration::from_secs(30)).map_err(|e| t!("Film okunamadı: {}", e))?;
    let v: Value = serde_json::from_str(&out).map_err(|_| t!("Film okunamadı").to_string())?;
    parse_facts(&v).ok_or_else(|| t!("Bu dosyada görüntü yok").into())
}

#[derive(Clone, Debug, PartialEq)]
pub struct Plan {
    pub cut: (u32, u32),
    pub size: (u32, u32),
    pub fps: Option<f64>,
    pub rate: u32,
}

fn even(v: f64) -> u32 {
    ((v / 2.0).round() as u32 * 2).max(2)
}

pub fn plan(f: &Facts, (sw, sh): (u32, u32)) -> Plan {
    let shape = sw as f64 / sh.max(1) as f64;
    let own = f.w as f64 / f.h.max(1) as f64;
    let cut = if own > shape { (even(f.h as f64 * shape).min(f.w & !1), f.h & !1) } else { (f.w & !1, even(f.w as f64 / shape).min(f.h & !1)) };
    let size = if cut.0 > sw { (even(sw as f64), even(sh as f64)) } else { cut };
    let fps = (f.fps > MOST_FPS + 0.5).then_some(MOST_FPS);
    let out_fps = fps.unwrap_or(f.fps).clamp(1.0, MOST_FPS);
    let rate = (BITS_PER_POINT * size.0 as f64 * size.1 as f64 * out_fps).clamp(LEAST_RATE, MOST_RATE) as u32;
    Plan { cut, size, fps, rate }
}

fn has_nvenc() -> bool {
    static HAS: OnceLock<bool> = OnceLock::new();
    *HAS.get_or_init(|| {
        let Some(exe) = jobs::which("ffmpeg") else { return false };
        let mut cmd = Command::new(exe);
        cmd.args(["-hide_banner", "-encoders"]);
        jobs::run(cmd, &Progress::quiet(), Duration::from_secs(10)).is_ok_and(|o| o.contains("h264_nvenc"))
    })
}

pub fn plain_stem(path: &Path) -> String {
    let stem = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let clean: String = stem.chars().map(|c| if c.is_alphanumeric() || matches!(c, ' ' | '-' | '_') { c } else { '-' }).collect();
    let clean = clean.trim().chars().take(60).collect::<String>();
    if clean.is_empty() { t!("video").into() } else { clean }
}

pub fn prepare_video(source: &Path, screen: (u32, u32), progress: &Progress) -> Result<String, String> {
    if !source.is_file() {
        return Err(t!("Dosya bulunamadı: {}", source.display()));
    }
    let f = facts(source)?;
    let p = plan(&f, screen);
    let dir = data_dir().join("videolar");
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let out = dir.join(format!("{}-{}x{}.mp4", plain_stem(source), p.size.0, p.size.1));
    let newer = |a: &Path, b: &Path| -> bool {
        let at = |x: &Path| std::fs::metadata(x).and_then(|m| m.modified()).ok();
        matches!((at(a), at(b)), (Some(x), Some(y)) if x >= y)
    };
    if out.is_file() && newer(&out, source) && std::fs::metadata(&out).is_ok_and(|m| m.len() > 0) {
        progress.set(1.0);
        return Ok(out.to_string_lossy().into_owned());
    }
    let tmp = dir.join(format!(".{}.yapiliyor.mp4", std::process::id()));
    let shown = if f.wide { format!("scale={}:{},setsar=1,", f.w & !1, f.h & !1) } else { String::new() };
    let filters = format!(
        "bwdif=mode=send_frame:deint=interlaced,{shown}crop={}:{},scale={}:{}:flags=lanczos{},format=yuv420p",
        p.cut.0,
        p.cut.1,
        p.size.0,
        p.size.1,
        p.fps.map(|r| format!(",fps={r}")).unwrap_or_default()
    );
    let (rate, most, room) = (p.rate.to_string(), (p.rate as u64 * 3 / 2).to_string(), (p.rate as u64 * 2).to_string());
    let src = source.to_string_lossy().into_owned();
    let dst = tmp.to_string_lossy().into_owned();
    let mut encoders: Vec<Vec<&str>> = Vec::new();
    if has_nvenc() {
        encoders.push(vec!["-c:v", "h264_nvenc", "-preset", "p5", "-rc", "vbr", "-cq", "21", "-b:v", &rate, "-maxrate", &most, "-bufsize", &room, "-profile:v", "high"]);
    }
    encoders.push(vec!["-c:v", "libx264", "-preset", "medium", "-crf", "20", "-maxrate", &most, "-bufsize", &room, "-profile:v", "high"]);
    let mut last = String::new();
    for enc in encoders {
        let mut args: Vec<&str> = vec!["-i", &src, "-map", "0:v:0", "-an", "-sn", "-dn", "-vf", &filters];
        args.extend(enc);
        args.extend(["-movflags", "+faststart", &dst]);
        match jobs::ffmpeg(&args, f.seconds, progress, (0.0, 1.0)) {
            Ok(()) => {
                std::fs::rename(&tmp, &out).map_err(|e| e.to_string())?;
                return Ok(out.to_string_lossy().into_owned());
            }
            Err(e) if progress.stopped() => {
                let _ = std::fs::remove_file(&tmp);
                return Err(e);
            }
            Err(e) => last = e,
        }
    }
    let _ = std::fs::remove_file(&tmp);
    Err(t!("Film hazırlanamadı: {}", last))
}

pub fn thumbnail(path: &Path) -> Result<PathBuf, String> {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let meta = std::fs::metadata(path).map_err(|e| e.to_string())?;
    let mut h = DefaultHasher::new();
    path.hash(&mut h);
    meta.len().hash(&mut h);
    meta.modified().ok().hash(&mut h);
    let dir = cache_dir().join("kucuk");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let out = dir.join(format!("{:016x}.jpg", h.finish()));
    if out.is_file() {
        return Ok(out);
    }
    let src = path.to_string_lossy().into_owned();
    let dst = out.to_string_lossy().into_owned();
    let quiet = Progress::quiet();
    let tries: [&[&str]; 2] = [&["-ss", "1", "-i", &src], &["-i", &src]];
    for t in tries {
        let mut args: Vec<&str> = t.to_vec();
        args.extend(["-frames:v", "1", "-vf", "scale=320:-2", "-q:v", "5", &dst]);
        if jobs::ffmpeg(&args, None, &quiet, (0.0, 1.0)).is_ok() && out.is_file() {
            return Ok(out);
        }
    }
    Err(t!("Küçük resim yapılamadı").into())
}

#[derive(Clone, Debug, PartialEq)]
pub struct Screen {
    pub name: String,
    pub x: i64,
    pub y: i64,
    pub w: u32,
    pub h: u32,
    pub primary: bool,
}

pub fn parse_screens(v: &Value) -> Vec<Screen> {
    let mut out = Vec::new();
    for o in v.get("outputs").and_then(Value::as_array).into_iter().flatten() {
        let on = o.get("enabled").and_then(Value::as_bool).unwrap_or(false) && o.get("connected").and_then(Value::as_bool).unwrap_or(false);
        let turned = matches!(o.get("rotation").and_then(Value::as_u64), Some(2 | 8));
        let mode = o.get("currentModeId").and_then(|id| {
            o.get("modes")?.as_array()?.iter().find(|m| m.get("id").map(Value::to_string) == Some(id.to_string()))?.get("size").cloned()
        });
        let size = |v: &Value| Some((v.get("width")?.as_u64()? as u32, v.get("height")?.as_u64()? as u32));
        let (w, h) = match (mode.as_ref().and_then(size), o.get("size").and_then(size)) {
            (Some((w, h)), _) if turned => (h, w),
            (Some(wh), _) => wh,
            (None, Some((w, h))) if turned => (w.min(h), w.max(h)),
            (None, Some(wh)) => wh,
            (None, None) => continue,
        };
        if !on || w == 0 || h == 0 {
            continue;
        }
        out.push(Screen {
            name: o.get("name").and_then(Value::as_str).unwrap_or_default().to_string(),
            x: o.pointer("/pos/x").and_then(Value::as_i64).unwrap_or(0),
            y: o.pointer("/pos/y").and_then(Value::as_i64).unwrap_or(0),
            w,
            h,
            primary: o.get("priority").and_then(Value::as_u64) == Some(1),
        });
    }
    out
}

fn session(shown: &str) -> Vec<(String, String)> {
    const NAMES: [&str; 6] = ["WAYLAND_DISPLAY", "DISPLAY", "XAUTHORITY", "XDG_SESSION_TYPE", "XDG_CURRENT_DESKTOP", "KDE_SESSION_VERSION"];
    shown.lines().filter_map(|l| l.split_once('=')).filter(|(k, v)| NAMES.contains(k) && !v.is_empty() && !v.starts_with('$')).map(|(k, v)| (k.to_string(), v.to_string())).collect()
}

fn display() -> Option<Vec<(String, String)>> {
    let has = |all: &[(String, String)]| all.iter().any(|(k, _)| k == "WAYLAND_DISPLAY" || k == "DISPLAY");
    let own: Vec<(String, String)> = ["WAYLAND_DISPLAY", "DISPLAY"].iter().filter_map(|k| Some((k.to_string(), std::env::var(k).ok().filter(|v| !v.is_empty())?))).collect();
    if has(&own) {
        return Some(Vec::new());
    }
    let out = Command::new("systemctl").args(["--user", "show-environment"]).env("LC_ALL", "C.UTF-8").output().ok()?;
    Some(session(&String::from_utf8_lossy(&out.stdout))).filter(|all| has(all))
}

pub fn screens() -> Vec<Screen> {
    let Some(exe) = jobs::which("kscreen-doctor") else { return Vec::new() };
    let Some(env) = display() else { return Vec::new() };
    let mut cmd = Command::new(exe);
    cmd.arg("-j").envs(env);
    jobs::run(cmd, &Progress::quiet(), Duration::from_secs(10)).ok().and_then(|o| serde_json::from_str::<Value>(&o).ok()).map(|v| parse_screens(&v)).unwrap_or_default()
}

pub fn main_screen(all: &[Screen]) -> Option<usize> {
    let lying = |s: &Screen| s.w >= s.h;
    let first = all.iter().position(|s| s.primary).or(if all.is_empty() { None } else { Some(0) })?;
    if lying(&all[first]) {
        return Some(first);
    }
    all.iter().enumerate().filter(|(_, s)| lying(s)).max_by_key(|(_, s)| s.w as u64 * s.h as u64).map(|(i, _)| i).or(Some(first))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn the_sessions_display_is_found_in_what_systemd_knows() {
        let shown = "HOME=/home/ada\nLANG=tr_TR.UTF-8\nWAYLAND_DISPLAY=wayland-0\nDISPLAY=:1\nXAUTHORITY=/run/user/1000/xauth_abc\nXDG_SESSION_TYPE=wayland\nPATH=$'/usr/bin\\n'\nDISPLAY=\n";
        let got = session(shown);
        assert_eq!(got.len(), 4);
        assert!(got.contains(&("WAYLAND_DISPLAY".into(), "wayland-0".into())) && got.contains(&("XDG_SESSION_TYPE".into(), "wayland".to_string())));
        assert!(session("HOME=/home/ada\n").is_empty());
    }

    #[test]
    fn a_turned_screen_stands_upright_whatever_kscreen_calls_its_size() {
        let modes = json!([{"id": "1", "size": {"width": 1920, "height": 1080}}]);
        for size in [json!({"width": 1080, "height": 1920}), json!({"width": 1920, "height": 1080})] {
            let v = json!({"outputs": [{"name": "HDMI-A-1", "enabled": true, "connected": true, "rotation": 2, "pos": {"x": 0, "y": 0}, "size": size, "currentModeId": "1", "modes": modes}]});
            let s = parse_screens(&v);
            assert_eq!((s[0].w, s[0].h), (1080, 1920));
            let v = json!({"outputs": [{"name": "HDMI-A-1", "enabled": true, "connected": true, "rotation": 8, "pos": {"x": 0, "y": 0}, "size": size}]});
            assert_eq!((parse_screens(&v)[0].w, parse_screens(&v)[0].h), (1080, 1920));
        }
        let main = json!({"outputs": [{"name": "DP-1", "enabled": true, "connected": true, "rotation": 1, "pos": {"x": 1080, "y": 0}, "size": {"width": 3840, "height": 2160}, "currentModeId": "7", "modes": [{"id": "7", "size": {"width": 3840, "height": 2160}}]}]});
        assert_eq!((parse_screens(&main)[0].w, parse_screens(&main)[0].h), (3840, 2160));
    }

    #[test]
    fn a_film_is_read_turned_as_it_is_shown() {
        let v = json!({"streams":[{"width":3840,"height":2160,"avg_frame_rate":"60000/1001","r_frame_rate":"60/1"}],"format":{"duration":"12.5"}});
        assert_eq!(parse_facts(&v), Some(Facts { w: 3840, h: 2160, fps: 60000.0 / 1001.0, seconds: Some(12.5), wide: false }));
        let phone = json!({"streams":[{"width":1920,"height":1080,"avg_frame_rate":"30/1","side_data_list":[{"rotation":-90}]}],"format":{}});
        let f = parse_facts(&phone).unwrap();
        assert_eq!((f.w, f.h, f.seconds, f.wide), (1080, 1920, None, false));
        let dvd = |points: &str| parse_facts(&json!({"streams":[{"width":720,"height":576,"avg_frame_rate":"25/1","sample_aspect_ratio":points}],"format":{}})).map(|f| (f.w, f.h, f.wide));
        assert_eq!((dvd("64:45"), dvd("1:1"), dvd("0:1")), (Some((1024, 576, true)), Some((720, 576, false)), Some((720, 576, false))));
        assert_eq!(parse_facts(&json!({"streams":[]})), None);
    }

    #[test]
    fn a_film_is_cut_to_its_screen_and_never_made_bigger() {
        let uhd = Facts { w: 3840, h: 2160, fps: 60.0, seconds: None, wide: false };
        let p = plan(&uhd, (3840, 2160));
        assert_eq!((p.cut, p.size, p.fps), ((3840, 2160), (3840, 2160), None));
        assert_eq!(p.rate, 40_000_000);
        let side = plan(&uhd, (1080, 1920));
        assert_eq!((side.cut, side.size), ((1216, 2160), (1080, 1920)));
        let small = plan(&Facts { w: 1280, h: 720, fps: 120.0, seconds: None, wide: false }, (3840, 2160));
        assert_eq!((small.cut, small.size, small.fps), ((1280, 720), (1280, 720), Some(60.0)));
        assert_eq!(plan(&Facts { w: 1280, h: 720, fps: 30.0, seconds: None, wide: false }, (1080, 1920)).size, (406, 720));
    }

    #[test]
    fn screens_are_read_turned_and_the_main_one_found() {
        let v = json!({"outputs":[
            {"name":"DP-1","enabled":true,"connected":true,"pos":{"x":1080,"y":0},"size":{"width":3840,"height":2160},"rotation":1,"priority":1},
            {"name":"HDMI-A-1","enabled":true,"connected":true,"pos":{"x":0,"y":0},"size":{"width":1920,"height":1080},"rotation":2,"priority":2},
            {"name":"DP-2","enabled":false,"connected":true,"pos":{"x":0,"y":0},"size":{"width":1920,"height":1080},"rotation":1,"priority":3}
        ]});
        let s = parse_screens(&v);
        assert_eq!(s.len(), 2);
        assert_eq!((s[0].w, s[0].h, s[0].x, s[0].primary), (3840, 2160, 1080, true));
        assert_eq!((s[1].w, s[1].h), (1080, 1920));
        assert_eq!(main_screen(&s), Some(0));
        let upright_first = vec![Screen { primary: true, ..s[1].clone() }, Screen { primary: false, ..s[0].clone() }];
        assert_eq!(main_screen(&upright_first), Some(1));
    }

    #[test]
    fn file_names_stay_plain() {
        assert_eq!(plain_stem(Path::new("/x/Deniz Kenarı (4K)!.mp4")), "Deniz Kenarı -4K--");
        assert_eq!(plain_stem(Path::new("/x/.mp4")), "-mp4");
    }
}
