use std::collections::{BTreeSet, HashSet};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use serde_json::Value;

use super::isci::Work;
use super::kisi::aur_builds;
use super::silinen::Kind;
use super::{listed, some_of};
use crate::jobs::which;
use crate::media::home;
use crate::t;

const LIST: &str = "https://md.archlinux.org/s/SxbqukK6IA/download";
const RPC: &str = "https://aur.archlinux.org/rpc/v5/info";
const BAD: [&str; 4] = ["atomic-lockfile", "js-digest", "lockfile-js", "nextfile-js"];
const JUNE: std::ops::Range<i64> = 1780963200..1781568000;
const JULY: std::ops::Range<i64> = 1785196800..1785801600;
const RECORDS: &str = "/var/lib/pacman/local";

#[derive(Clone, Debug, Default, PartialEq)]
struct Package {
    name: String,
    base: String,
    built: i64,
    script: String,
}

fn record(desc: &str, script: String) -> Option<Package> {
    let of = |key: &str| desc.split("\n\n").find_map(|b| b.trim_start().strip_prefix(key)?.trim().lines().next()).map(str::to_string);
    let name = of("%NAME%")?;
    Some(Package { base: of("%BASE%").unwrap_or_else(|| name.clone()), built: of("%BUILDDATE%").and_then(|d| d.parse().ok()).unwrap_or(0), name, script })
}

fn packages() -> Vec<Package> {
    let out = Command::new("pacman").arg("-Qmq").env("LC_ALL", "C.UTF-8").stdin(Stdio::null()).stderr(Stdio::null()).output();
    let names: HashSet<String> = out.map(|o| String::from_utf8_lossy(&o.stdout).lines().map(str::to_string).collect()).unwrap_or_default();
    let mut all: Vec<Package> = std::fs::read_dir(RECORDS)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| record(&std::fs::read_to_string(e.path().join("desc")).ok()?, std::fs::read_to_string(e.path().join("install")).unwrap_or_default()))
        .filter(|p| names.contains(&p.name))
        .collect();
    let bases: HashSet<String> = all.iter().map(|p| p.base.clone()).collect();
    all.retain(|p| p.name.strip_suffix("-debug").is_none_or(|n| n != p.base && !bases.contains(n)));
    all.sort_by(|a, b| a.name.cmp(&b.name));
    all
}

fn bad_in(text: &str) -> Option<&'static str> {
    BAD.into_iter().find(|b| text.match_indices(b).any(|(i, _)| {
        let edge = |c: Option<char>| c.is_none_or(|c| !c.is_ascii_alphanumeric() && c != '-');
        edge(text[..i].chars().next_back()) && edge(text[i + b.len()..].chars().next())
    }))
}

fn text_of(path: &Path) -> String {
    const MOST: u64 = 512 << 10;
    if path.symlink_metadata().is_ok_and(|m| m.is_file() && m.len() <= MOST) { std::fs::read(path).map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_default() } else { String::new() }
}

fn bad_build(dir: &Path) -> Option<&'static str> {
    std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.file_name().is_some_and(|n| n == "PKGBUILD") || p.extension().is_some_and(|e| e == "install" || e == "sh" || e == "hook")).find_map(|p| bad_in(&text_of(&p)))
}

fn traces(home: &Path) -> Vec<String> {
    let mut out = Vec::new();
    if home.join(".local/bin/sudo").symlink_metadata().is_ok() {
        out.push("~/.local/bin/sudo".to_string());
    }
    let folders = [".bun/install/cache", ".npm-global/lib/node_modules", ".local/share/pnpm/global/5/node_modules", ".bun/install/global/node_modules"];
    for dir in folders {
        for e in std::fs::read_dir(home.join(dir)).into_iter().flatten().flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            if BAD.iter().any(|b| name == *b || name.strip_prefix(b).is_some_and(|r| r.starts_with('@'))) {
                out.push(format!("~/{dir}/{name}"));
            }
        }
    }
    let mut folders = vec![(home.join(".npm/_cacache/index-v5"), 0)];
    let mut looked = 0;
    while let Some((dir, depth)) = folders.pop() {
        for e in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
            match e.file_type() {
                Ok(t) if t.is_dir() && depth < 3 => folders.push((e.path(), depth + 1)),
                Ok(t) if t.is_file() && looked < 60000 => {
                    looked += 1;
                    if let Some(name) = bad_in(&text_of(&e.path())) {
                        out.push(format!("~/.npm ({name})"));
                    }
                }
                _ => {}
            }
        }
    }
    out.sort();
    out.dedup();
    out
}

fn fetch(args: &[String]) -> Option<String> {
    which("curl")?;
    let mut c = Command::new("curl");
    c.args(["-fsSL", "--proto", "=https", "--proto-redir", "=https", "--retry", "1", "--connect-timeout", "15", "--max-time", "40", "--max-filesize", "8000000"]).args(args);
    let out = c.stdin(Stdio::null()).stderr(Stdio::null()).output().ok()?;
    out.status.success().then(|| String::from_utf8_lossy(&out.stdout).into_owned())
}

fn list_of(note: &str) -> HashSet<String> {
    let block = note.split("```").nth(1).unwrap_or("");
    let names: HashSet<String> = block.split_whitespace().filter(|n| n.bytes().all(|b| b.is_ascii_alphanumeric() || b"@._+-".contains(&b))).map(str::to_string).collect();
    if names.len() > 300 { names } else { HashSet::new() }
}

fn known(answer: &str) -> Option<(BTreeSet<String>, BTreeSet<String>)> {
    let v: Value = serde_json::from_str(answer).ok()?;
    let all = v["results"].as_array().filter(|_| v["type"] == "multiinfo")?;
    let names = |f: &dyn Fn(&Value) -> bool| all.iter().filter(|r| f(r)).filter_map(|r| r["Name"].as_str().map(str::to_string)).collect();
    Some((names(&|_| true), names(&|r| r["Maintainer"].is_null())))
}

pub fn ask() {
    let all = packages();
    println!("= sayi {}", all.len());
    for p in &all {
        if let Some(bad) = bad_in(&p.script) {
            println!("= betik {} {bad}", p.name);
        }
    }
    for dir in aur_builds() {
        if let Some(bad) = bad_build(&dir) {
            println!("= derleme {} {bad}", dir.file_name().unwrap_or_default().to_string_lossy());
        }
    }
    for t in traces(&home()) {
        println!("= iz {t}");
    }
    if all.is_empty() {
        return;
    }
    let june: Vec<&Package> = all.iter().filter(|p| JUNE.contains(&p.built)).collect();
    if !june.is_empty() {
        let list = fetch(&[LIST.into()]).map(|t| list_of(&t)).unwrap_or_default();
        if list.is_empty() {
            println!("= listesiz x");
        }
        for p in june {
            if list.contains(&p.name) || list.contains(&p.base) {
                println!("= liste {}", p.name);
            } else if list.is_empty() {
                println!("= haziran {}", p.name);
            }
        }
    }
    for p in all.iter().filter(|p| JULY.contains(&p.built)) {
        println!("= temmuz {}", p.name);
    }
    for some in all.chunks(80) {
        let mut args = vec!["-G".to_string(), RPC.into()];
        for p in some {
            args.extend(["--data-urlencode".into(), format!("arg[]={}", p.name)]);
        }
        let Some((has, orphans)) = fetch(&args).and_then(|t| known(&t)) else {
            println!("= cevapsiz x");
            return;
        };
        for p in some {
            if !has.contains(&p.name) {
                println!("= yok {}", p.name);
            } else if orphans.contains(&p.name) {
                println!("= bakan {}", p.name);
            }
        }
    }
}

fn odd_units(dir: &Path) -> Vec<String> {
    let mut out: Vec<String> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x == "service"))
        .filter(|e| {
            let text = text_of(&e.path());
            let of = |key: &str| text.lines().find_map(|l| l.trim().strip_prefix(key)).map(str::trim).unwrap_or("");
            let program = of("ExecStart=").trim_start_matches(['-', '@', ':', '+', '!']).split_whitespace().next().unwrap_or("");
            of("Restart=") == "always" && matches!(of("RestartSec="), "30" | "30s") && program.strip_prefix("/var/lib/").is_some_and(|p| !p.is_empty() && p.split('/').count() <= 2)
        })
        .map(|e| e.path().to_string_lossy().into_owned())
        .collect();
    out.sort();
    out
}

pub fn look(w: &mut Work) -> bool {
    w.say(t!("AUR paketlerine bakılıyor"));
    let told = w.as_user(&["aur-denetim"]);
    let of = |key: &str| told.iter().filter_map(|l| l.strip_prefix(key)?.strip_prefix(' ')).map(str::to_string).collect::<Vec<String>>();
    let Some(count) = of("sayi").first().and_then(|n| n.parse::<usize>().ok()) else { return false };
    let mut traces = of("iz");
    traces.extend(["pids", "names", "inodes"].iter().map(|n| PathBuf::from(format!("/sys/fs/bpf/hidden_{n}"))).filter(|p| p.exists()).map(|p| p.to_string_lossy().into_owned()));
    traces.extend(odd_units(Path::new("/etc/systemd/system")));
    let first = |lines: Vec<String>| lines.iter().map(|l| l.split(' ').next().unwrap_or("").to_string()).collect::<Vec<_>>();
    let mut bad = first(of("betik"));
    bad.extend(of("liste"));
    bad.sort();
    bad.dedup();
    let builds: Vec<String> = first(of("derleme")).into_iter().filter(|b| !bad.contains(b)).collect();
    if !bad.is_empty() {
        w.tell(t!("Ele geçirilmiş AUR paketi kurulu: {}. İnternetten çık, paketi kaldır ({}) ve şifrelerini başka bir cihazdan değiştir; en güvenlisi sistemi yeniden kurmak.", listed(&bad), format!("sudo pacman -Rns {}", bad.join(" "))), false, "", Kind::EachTime);
    }
    if !builds.is_empty() {
        w.tell(t!("AUR derleme klasöründe zararlı yazılım indiren betik var: {}. O paketi kurduysan zararlı yazılım çalışmış demektir: şifrelerini başka bir cihazdan değiştir, en güvenlisi sistemi yeniden kurmak.", listed(&builds)), false, "", Kind::EachTime);
    }
    if !traces.is_empty() {
        w.tell(t!("AUR'dan yayılan zararlı yazılımın izi bulundu: {}. Bunları sen koymadıysan internetten çık, şifrelerini başka bir cihazdan değiştir ve sistemi yeniden kur.", listed(&traces)), false, "", Kind::EachTime);
    }
    let days = of("temmuz");
    if !days.is_empty() {
        w.advise(t!("28 Temmuz – 3 Ağustos 2026 arasında AUR'daki birçok pakete zararlı yazılım konmuştu; bu paketler o günlerde derlenmiş: {}. Emin olmak için kaldırıp yeniden kur.", some_of(&days, 6, t!("paket"))));
    }
    let days = of("haziran");
    if !days.is_empty() {
        w.advise(t!("9–15 Haziran 2026 arasında AUR'daki birçok pakete zararlı yazılım konmuştu; bu paketler o günlerde derlenmiş, Arch'ın listesine ise şu an ulaşılamadı: {}. İnternet varken yeniden dene ya da kaldırıp yeniden kur.", some_of(&days, 6, t!("paket"))));
    }
    let (gone, alone) = (of("yok"), of("bakan"));
    if !gone.is_empty() {
        w.advise(t!("Hiçbir depoda ve AUR'da bulunmayan paketler kurulu: {}. Güncelleme almazlar; kullanmıyorsan kaldır.", some_of(&gone, 6, t!("paket"))));
    }
    if !alone.is_empty() {
        w.advise(t!("AUR'da bakan kimsesi kalmamış paketler kurulu: {}. Böyle paketleri başkası devralıp değiştirebilir; güncellerken neyin değiştiğine bak.", some_of(&alone, 6, t!("paket"))));
    }
    let mut text = t!("{} paket AUR'dan ya da elle kurulmuş.\n", count);
    for (name, list) in [(t!("Zararlı olanlar"), &bad), (t!("Zararlı betik bulunan derlemeler"), &builds), (t!("Zararlı yazılımın izleri"), &traces), (t!("AUR'da bulunmayanlar"), &gone), (t!("Bakan kimsesi olmayanlar"), &alone)] {
        text += &format!("{name}: {}\n", if list.is_empty() { t!("yok").to_string() } else { list.join(", ") });
    }
    w.report("aur.txt", &text);
    let asked = !told.iter().any(|l| l.starts_with("cevapsiz"));
    if bad.is_empty() && builds.is_empty() && traces.is_empty() {
        w.did(match count {
            0 => t!("AUR'dan kurulmuş paket yok; zararlı yazılımın izi de yok.").to_string(),
            _ if asked => t!("AUR paketleri denetlendi ({} paket); bilinen zararlı yok.", count),
            _ => t!("AUR paketleri denetlendi ({} paket); bilinen zararlı yok. AUR'a ulaşılamadığı için kaldırılmış paketlere bakılamadı.", count),
        });
    } else {
        w.did(t!("AUR paketleri denetlendi ({} paket).", count));
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_record_says_when_it_was_built() {
        let desc = "%NAME%\npaket-git\n\n%VERSION%\n1.0-1\n\n%BASE%\npaket\n\n%BUILDDATE%\n1781200000\n\n%INSTALLDATE%\n1781300000\n\n";
        let p = record(desc, "post_install() { npm install atomic-lockfile minimist chalk; }".into()).unwrap();
        assert_eq!((p.name.as_str(), p.base.as_str(), p.built), ("paket-git", "paket", 1781200000));
        assert!(JUNE.contains(&p.built) && !JULY.contains(&p.built));
        assert_eq!(bad_in(&p.script), Some("atomic-lockfile"));
        assert_eq!(record("%NAME%\nx\n\n", String::new()).unwrap(), Package { name: "x".into(), base: "x".into(), ..Package::default() });
        assert_eq!(record("", String::new()), None);
        assert_eq!(bad_in("bun install 'js-digest'"), Some("js-digest"));
        assert_eq!(bad_in("my-lockfile-js-parser and js-digester"), None, "other names with it in them");
    }

    #[test]
    fn archs_list_is_read_and_anything_else_isnt() {
        let names: Vec<String> = (0..400).map(|i| format!("paket-{i}+git")).collect();
        let note = format!("# Affected packages\nSome words here.\n```\n{} 1code @x/y;rm\n```\nmore words", names.join(" "));
        let list = list_of(&note);
        assert_eq!(list.len(), 401);
        assert!(list.contains("paket-7+git") && list.contains("1code") && !list.contains("words"));
        assert!(list_of("<html>Not found</html>").is_empty());
        assert!(list_of("```\na b c\n```").is_empty(), "too short to be it");
    }

    #[test]
    fn the_aurs_answer_tells_what_it_has() {
        let (has, alone) = known(r#"{"resultcount":2,"results":[{"Name":"a","Maintainer":"ada"},{"Name":"b","Maintainer":null}],"type":"multiinfo","version":5}"#).unwrap();
        assert_eq!((has.len(), alone.into_iter().collect::<Vec<_>>()), (2, vec!["b".to_string()]));
        assert_eq!(known(r#"{"error":"Too many requests","results":[],"type":"error","version":5}"#), None);
        assert_eq!(known("<html>"), None);
    }

    #[test]
    fn traces_are_found() {
        let dir = std::env::temp_dir().join(format!("adareva-aur-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        for d in [".local/bin", ".bun/install/cache/js-digest@4.2.2", ".bun/install/cache/chalk@5", ".npm/_cacache/index-v5/aa/bb", "unit", "clone/x"] {
            std::fs::create_dir_all(dir.join(d)).unwrap();
        }
        assert_eq!(traces(&dir), ["~/.bun/install/cache/js-digest@4.2.2"]);
        std::fs::write(dir.join(".local/bin/sudo"), "x").unwrap();
        std::fs::write(dir.join(".npm/_cacache/index-v5/aa/bb/cc"), "{\"key\":\"make-fetch-happen:request-cache:https://registry.npmjs.org/atomic-lockfile\"}").unwrap();
        assert_eq!(traces(&dir), ["~/.bun/install/cache/js-digest@4.2.2", "~/.local/bin/sudo", "~/.npm (atomic-lockfile)"]);
        let unit = |name: &str, text: &str| std::fs::write(dir.join("unit").join(name), text).unwrap();
        unit("kotu.service", "[Service]\nExecStart=/var/lib/xkqz/xkqz --run\nRestart=always\nRestartSec=30\n");
        unit("iyi.service", "[Service]\nExecStart=/usr/bin/rclone mount\nRestart=always\nRestartSec=30\n");
        unit("iyi2.service", "[Service]\nExecStart=/var/lib/x/y\nRestart=on-failure\nRestartSec=30\n");
        assert_eq!(odd_units(&dir.join("unit")), [dir.join("unit/kotu.service").to_string_lossy()]);
        std::fs::write(dir.join("clone/x/PKGBUILD"), "pkgname=x\nbuild() {\n  npm install lockfile-js\n}\n").unwrap();
        assert_eq!(bad_build(&dir.join("clone/x")), Some("lockfile-js"));
        std::fs::write(dir.join("clone/x/PKGBUILD"), "pkgname=x\n").unwrap();
        assert_eq!(bad_build(&dir.join("clone/x")), None);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
