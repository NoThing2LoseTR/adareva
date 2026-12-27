#[derive(Clone, Debug, Default)]
pub struct Who {
    pub home: String,
    pub places: Vec<String>,
    pub open: Vec<String>,
    pub ours: Vec<String>,
    pub theirs: Vec<String>,
    pub names: Vec<String>,
    pub pcs: Vec<String>,
    pub keys: Vec<String>,
    pub plain: Vec<String>,
}

const COMMON: [&str; 18] = ["adareva", "adareva", "linux", "windows", "root", "user", "users", "admin", "administrator", "home", "kde", "plasma", "cachyos", "arch", "localhost", "desktop", "laptop", "pc"];

const USER: &str = "‹user›";
const PC: &str = "‹pc›";
const PLACE: &str = "‹address›";
const KEY: &str = "‹key›";
const MAIL: &str = "‹mail›";

pub fn clean(text: &str, who: &Who) -> String {
    text.lines().map(|l| line(l, who)).collect::<Vec<_>>().join("\n")
}

fn line(l: &str, who: &Who) -> String {
    let l: String = l.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
    let l = files(&l, who);
    let l = words(&l, who);
    let mut l = l;
    for (names, instead) in [(&who.keys, KEY), (&who.names, USER), (&who.pcs, PC)] {
        for n in names.iter().filter(|n| n.chars().count() > 2 && !COMMON.contains(&n.to_lowercase().as_str())) {
            l = without(&l, n, instead);
        }
    }
    l
}

fn slashes(s: &str) -> String {
    s.replace('\\', "/")
}

fn begins(start: &str, before: Option<char>, after: Option<char>) -> bool {
    let slash = |c: Option<char>| matches!(c, Some('/' | '\\'));
    if start.ends_with(':') {
        return slash(after) && !before.is_some_and(char::is_alphanumeric);
    }
    if start == r"\\" {
        return before != Some(':') && after.is_some_and(char::is_alphanumeric);
    }
    !after.is_some_and(|c| c.is_alphanumeric() || c == '_' || c == '-')
}

fn files(l: &str, who: &Who) -> String {
    let mut out = String::new();
    let mut rest = l;
    loop {
        let folded = slashes(&fold(rest));
        let first = |start: &str| {
            let start = if start == r"\\" { start } else { start.trim_end_matches(['/', '\\']) };
            let end = |at: usize| at + start.len();
            let fits = |at: &usize| begins(start, rest[..*at].chars().next_back(), rest[end(*at)..].chars().next());
            let open = |at: &usize| who.open.iter().any(|o| folded[*at..].strip_prefix(&slashes(&fold(o))).is_some_and(|r| r.is_empty() || r.starts_with('/')));
            let found = folded.match_indices(&slashes(&fold(start))).map(|(at, _)| at).find(|at| fits(at) && !open(at));
            found.filter(|_| start.len() > 1).map(|at| (at, end(at)))
        };
        let home = first(&who.home).map(|(at, end)| (at, end, "~"));
        let place = who.places.iter().filter_map(|p| first(p).map(|(at, end)| (at, end, p.as_str()))).min();
        let Some((at, end, called)) = [home, place].into_iter().flatten().min_by_key(|(at, ..)| *at) else { break };
        let after = &rest[end..];
        out.push_str(&rest[..at]);
        out.push_str(called);
        let quote = rest[..at].chars().next_back().filter(|c| matches!(c, '"' | '\'' | '`' | '(' | '<'));
        let end = match quote {
            Some(q) => after.find(match q { '(' => ')', '<' => '>', q => q }),
            None => [": ", ", ", "; ", " -> ", " → ", "\t", " (", "\"", "'"].iter().filter_map(|e| after.find(e)).min(),
        }
        .unwrap_or(after.len());
        let path = &after[..end];
        let inside = slashes(path);
        let under = |all: &[String]| called == "~" && all.iter().any(|o| inside.starts_with(&format!("/{o}/")) || inside == format!("/{o}"));
        if inside.is_empty() || under(&who.ours) && !under(&who.theirs) {
            out.push_str(path);
        } else {
            out.push_str("/…");
            let name = inside.rsplit('/').next().unwrap_or("");
            if let Some((_, e)) = name.rsplit_once('.').filter(|(_, e)| (1..=8).contains(&e.len()) && e.chars().all(|c| c.is_ascii_alphanumeric())) {
                out.push('.');
                out.push_str(e);
            }
        }
        rest = &after[end..];
    }
    out + rest
}

fn fold(s: &str) -> String {
    s.chars().map(|c| c.to_lowercase().next().filter(|l| l.len_utf8() == c.len_utf8()).unwrap_or(c)).collect()
}

fn words(l: &str, who: &Who) -> String {
    let ends = |c: char| c.is_whitespace() || matches!(c, '"' | '\'' | '`' | '(' | ')' | '<' | '>' | '[' | ']' | '{' | '}' | '|');
    let stop = |c: char, word: &str| ends(c) || matches!(c, ',' | ';' | '=') && !word.contains("://");
    let mut out = String::new();
    let mut word = String::new();
    for c in l.chars().chain(['\n']) {
        if stop(c, &word) {
            out.push_str(&if who.plain.iter().any(|p| *p == word) { word.clone() } else { one(&word) });
            word.clear();
            if c != '\n' {
                out.push(c);
            }
        } else {
            word.push(c);
        }
    }
    out
}

fn one(w: &str) -> String {
    if w.len() < 5 {
        return w.into();
    }
    if let Some((kind, rest)) = w.split_once("://") {
        let (place, path) = rest.find('/').map_or((rest, ""), |i| rest.split_at(i));
        let place = place.rsplit('@').next().unwrap_or(place);
        let path = path.split(['?', '#']).next().unwrap_or("");
        return format!("{kind}://{}{path}", host(place));
    }
    let bare = w.trim_end_matches(['.', ':']);
    let tail = &w[bare.len()..];
    let said = if is_mail(bare) {
        MAIL.to_string()
    } else if is_mac(bare) || is_v6(bare) {
        PLACE.to_string()
    } else if is_key(bare) {
        KEY.to_string()
    } else {
        host(bare)
    };
    said + tail
}

fn host(place: &str) -> String {
    let (ip, port) = match place.rsplit_once(':') {
        Some((ip, port)) if !port.is_empty() && port.bytes().all(|b| b.is_ascii_digit()) => (ip, Some(port)),
        _ => (place, None),
    };
    let bare = ip.split('/').next().unwrap_or(ip);
    if !is_v4(bare) || matches!(bare, "127.0.0.1" | "0.0.0.0") {
        return place.into();
    }
    format!("{PLACE}{}", port.map(|p| format!(":{p}")).unwrap_or_default())
}

fn is_v4(s: &str) -> bool {
    let p: Vec<&str> = s.split('.').collect();
    p.len() == 4 && p.iter().all(|p| (1..=3).contains(&p.len()) && p.bytes().all(|b| b.is_ascii_digit()) && p.parse::<u16>().is_ok_and(|n| n < 256))
}

fn is_mac(s: &str) -> bool {
    [':', '-', '_'].iter().any(|sep| {
        let p: Vec<&str> = s.split(*sep).collect();
        let p = if *sep == '_' && p.len() == 7 { &p[1..] } else { &p[..] };
        p.len() == 6 && p.iter().all(|p| p.len() == 2 && p.bytes().all(|b| b.is_ascii_hexdigit()))
    })
}

fn is_v6(s: &str) -> bool {
    let s = s.split(['%', '/']).next().unwrap_or(s);
    let p: Vec<&str> = s.split(':').collect();
    let hex = p.iter().all(|p| p.len() <= 4 && p.bytes().all(|b| b.is_ascii_hexdigit()));
    hex && s.len() > 5 && (p.len() == 8 || s.contains("::")) && s != "::1"
}

fn is_mail(s: &str) -> bool {
    let Some((a, b)) = s.split_once('@') else { return false };
    !a.is_empty() && b.contains('.') && b.chars().all(|c| c.is_alphanumeric() || matches!(c, '.' | '-')) && ![".service", ".socket", ".slice", ".timer", ".scope", ".target", ".mount"].iter().any(|e| b.ends_with(e))
}

fn is_key(s: &str) -> bool {
    let hex = s.bytes().filter(u8::is_ascii_hexdigit).count();
    let digits = s.bytes().filter(u8::is_ascii_digit).count();
    (hex == s.len() && s.len() >= 24) || (s.len() >= 32 && s.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'+' | b'/')) && !s.starts_with('/') && !s.contains("--") && digits >= 6 && s.bytes().any(|b| b.is_ascii_uppercase()) && s.bytes().any(|b| b.is_ascii_lowercase()))
}

fn without(l: &str, name: &str, instead: &str) -> String {
    let (low, name) = (fold(l), fold(name));
    let mut out = String::new();
    let mut from = 0;
    let edge = |c: Option<char>| c.is_none_or(|c| !c.is_alphanumeric());
    while let Some(at) = low[from..].find(&name).map(|i| from + i) {
        let end = at + name.len();
        if edge(low[..at].chars().next_back()) && edge(low[end..].chars().next()) {
            out.push_str(&l[from..at]);
            out.push_str(instead);
        } else {
            out.push_str(&l[from..end]);
        }
        from = end;
    }
    out + &l[from..]
}

pub fn encoded(text: &str) -> String {
    let mut out = String::new();
    for b in text.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(b as char),
            b' ' => out.push('+'),
            b => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

const MOST: usize = 7600;

fn too_long(address: &str) -> bool {
    encoded(address).len() > MOST
}

pub fn form(page: &str, fields: &[(&str, &str)], what: &str, records: &[(String, String)]) -> String {
    let start = fields.iter().fold(format!("{page}/issues/new?template=sorun.yml"), |a, (k, v)| a + &format!("&{k}={}", encoded(v)));
    let whole = |kept: &[Vec<&str>]| {
        let mut text = what.to_string();
        for ((head, _), lines) in records.iter().zip(kept).filter(|(_, l)| !l.is_empty()) {
            text += &format!("\n\n{head}\n```text\n{}\n```", lines.join("\n"));
        }
        format!("{start}&what={}", encoded(&text))
    };
    let mut kept: Vec<Vec<&str>> = vec![Vec::new(); records.len()];
    let mut left: Vec<Vec<&str>> = records.iter().map(|(_, t)| t.lines().filter(|l| !l.trim().is_empty()).collect()).collect();
    let mut full = false;
    while !full && left.iter().any(|l| !l.is_empty()) {
        for i in 0..records.len() {
            for _ in 0..if i == 0 { 3 } else { 1 } {
                let Some(l) = left[i].pop() else { break };
                kept[i].insert(0, short(l));
                if too_long(&whole(&kept)) {
                    kept[i].remove(0);
                    full = true;
                    break;
                }
            }
        }
    }
    whole(&kept)
}

fn short(l: &str) -> &str {
    l.char_indices().nth(220).map_or(l, |(at, _)| &l[..at])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ada() -> Who {
        let s = |all: &[&str]| all.iter().map(|s| s.to_string()).collect();
        Who { home: "/home/ada".into(), places: s(&["/home", "/run/media", "/mnt"]), ours: s(&[".config/adareva", ".local/share/adareva"]), theirs: s(&[".local/share/adareva/videolar"]), keys: s(&["R58M12ABCDE"]), names: s(&["ada", "Ada Lovelace"]), pcs: s(&["ada-pc", "Kule"]), ..Who::default() }
    }

    #[test]
    fn strange_records_do_no_harm() {
        let sample = "Dec 24 kule adareva[812]: /home/ada/Videos/x y.mp4: a1:b2:c3:d4:e5:f6 192.168.1.37:80 fe80::1%lo ada@example.org\nC:\\Users\\Ada\\a.txt https://x.example/p?q=1 user@1000 \u{1b}[31mğ";
        crate::bent::text(sample, 4000, |t| {
            let clean = clean(t, &ada());
            assert!(!clean.contains("/home/a") && !clean.chars().any(|c| c.is_control() && c != '\n' && c != '\t'), "{t:?} -> {clean:?}");
            let address = form("https://example.org/x", &[("a", "b")], "what", &[("log".into(), clean)]);
            assert!(address.bytes().all(|b| b.is_ascii_graphic()) && !too_long(&address), "{address}");
        });
    }

    #[test]
    fn who_it_is_isnt_told() {
        let c = |t: &str| clean(t, &ada());
        assert_eq!(c("Dec 24 kule adareva-sensors[812]: port 8642: in use"), "Dec 24 ‹pc› adareva-sensors[812]: port 8642: in use");
        assert_eq!(c("user ada (Ada Lovelace) on ADA-PC, not Adana or adamant"), "user ‹user› (‹user› Lovelace) on ‹user›-PC, not Adana or adamant");
        assert_eq!(c("mail ada.l@example.org, unit user@1000.service"), "mail ‹mail›, unit user@1000.service");
        assert_eq!(c("a\u{1b}[31mred\u{7}"), "a [31mred ");
    }

    #[test]
    fn addresses_and_keys_arent_told() {
        let c = |t: &str| clean(t, &ada());
        assert_eq!(c("client 192.168.1.37:51234 of 192.168.1.0/24, 10.0.0.5."), "client ‹address›:51234 of ‹address›, ‹address›.");
        assert_eq!(c("on 127.0.0.1:8643 and [::1], 0.0.0.0"), "on 127.0.0.1:8643 and [::1], 0.0.0.0");
        let own = Who { plain: vec!["0.9.6.1".into()], ..ada() };
        assert_eq!(clean("Adareva 0.9.6.1 on 10.0.0.5", &own), "Adareva 0.9.6.1 on ‹address›", "a version is no address");
        assert_eq!(c("fe80::1c2b:3cff:fe4d:5e6f%enp5s0 a1:b2:c3:d4:e5:f6 dev_A1_B2_C3_D4_E5_F6"), "‹address› ‹address› ‹address›");
        assert_eq!(c("http://192.168.1.37:8642/kod?no=482913 https://example.org/a/b?token=x#y"), "http://‹address›:8642/kod https://example.org/a/b");
        assert_eq!(c(concat!("key 0123456789abcdef0123456789abcdef, ghp", "_16C7e42F292c6912E7710c838347Ae178B4a")), "key ‹key›, ‹key›");
        for same in ["2026-12-24T19:02:11+0300 Adareva 0.9.1", "6.18.2-3-cachyos 10.0.26100.1", "NVIDIA 595.45.04.0", "9ab12cd at 12:34:56.789", "org.adareva.island/contents/ui/main.qml:512:13: TypeError", "plasma-plasmashell.service: Main process exited"] {
            assert_eq!(c(same), same);
        }
    }

    #[test]
    fn the_users_files_are_told_by_their_ending() {
        let c = |t: &str| clean(t, &ada());
        assert_eq!(c("Film: /home/ada/Videolar/Tatil 2024 Kaş.mp4: no such file"), "Film: ~/….mp4: no such file");
        assert_eq!(c("open \"/home/ada/Belgeler/Maaş (yeni).pdf\" failed"), "open \"~/….pdf\" failed");
        assert_eq!(c("file:///home/ada/Resimler/ben%20ve%20o.jpg, then"), "file://~/….jpg, then");
        assert_eq!(c("/run/media/ada/Yedek/x.mkv"), "/run/media/….mkv");
        assert_eq!(c("/home/ada/.config/adareva/sensors.conf: Permission denied"), "~/.config/adareva/sensors.conf: Permission denied");
        assert_eq!(c("/home/ada/.local/share/adarevax/a"), "~/…");
        assert_eq!(c("/home/ada/.local/share/adareva/videolar/Tatil-3840x2160.mp4"), "~/….mp4");
        assert_eq!(c("telefon R58M12ABCDE: closed"), "telefon ‹key›: closed");
        assert_eq!(c("in /home/ada: nothing; /home/adam/x"), "in ~: nothing; /home/…");
        let s = |all: &[&str]| all.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let win = Who { home: r"C:\Users\Ada".into(), places: s(&["C:", "D:", r"\\"]), open: s(&["C:/Windows", "C:/Program Files", "C:/Program Files (x86)"]), ours: s(&["AppData/Local/Adareva"]), names: s(&["Ada"]), ..Who::default() };
        let w = |t: &str| clean(t, &win);
        assert_eq!(w(r"c:\users\ada\AppData\Local\Adareva\config.toml, C:\Users\Ada\Videos\a b.mp4"), r"~\AppData\Local\Adareva\config.toml, ~/….mp4");
        assert_eq!(w(r"D:\Filmler\Düğün 2019.mkv: no such file; C:\USERS\ADA~1\x.tmp"), "D:/….mkv: no such file; ~/….tmp");
        assert_eq!(w(r"C:\Program Files\HWiNFO64\HWiNFO64.EXE: closed, C:\Windows\System32\d3d11.dll, C:\WindowsYedek\a.txt"), r"C:\Program Files\HWiNFO64\HWiNFO64.EXE: closed, C:\Windows\System32\d3d11.dll, C:/….txt");
        assert_eq!(w(r"\\KULE\Filmler\a.mp4 https://example.org/x \\?\DISPLAY#MON32A1#5"), r"\\/…");
        assert_eq!(w(r"see https://example.org/x and \\?\DISPLAY#MON32A1#5, Word: D: 5"), r"see https://example.org/x and \\?\DISPLAY#MON32A1#5, Word: D: 5");
        assert_eq!(c("İİİ /home/ada/x.txt: İ ada"), "İİİ ~/….txt: İ ‹user›");
    }

    #[test]
    fn the_form_has_the_newest_lines_there_is_room_for() {
        let long: String = (0..400).map(|i| format!("satır {i} ığüşöç\n")).collect();
        let a = form("https://example.org/p", &[("system", "Windows 11"), ("version", "0.9.1")], "\n\n---\nAdareva 0.9.1", &[("Son kayıtlar".into(), long), ("Öbürleri".into(), "bir\niki\n".into()), ("Boş".into(), String::new())]);
        assert!(a.starts_with("https://example.org/p/issues/new?template=sorun.yml&system=Windows+11&version=0.9.1&what=%0A%0A---%0AAdareva+0.9.1"), "{a}");
        assert!(a.is_ascii() && !too_long(&a) && encoded(&a).len() > MOST - 400, "{}", encoded(&a).len());
        assert!(a.contains("sat%C4%B1r+399+") && !a.contains("sat%C4%B1r+1+"), "the newest");
        assert!(a.contains("bir%0Aiki") && !a.contains("Bo%C5%9F"));
        let little = form("https://example.org/p", &[], "x", &[("K".into(), "a".into())]);
        assert!(little.ends_with("&what=x%0A%0AK%0A%60%60%60text%0Aa%0A%60%60%60"), "{little}");
    }
}
