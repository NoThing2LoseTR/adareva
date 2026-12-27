use std::collections::BTreeMap;
use std::io::Write;
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::Command;

use super::birlestir::{KEPT, Kind, kind, languages, replace, said};
use super::isci::Work;
use super::isler::has_server;
use super::{listed, some_of, zaman};
use crate::jobs::which;
use crate::t;

const CONF: &str = "/etc/pacman.conf";
const LANGUAGES: &str = "/etc/locale.gen";
const MARK: &str = "/etc/pacman.conf.bozuk";
const ACCOUNTS: [&str; 6] = ["/etc/passwd", "/etc/shadow", "/etc/group", "/etc/gshadow", "/etc/subuid", "/etc/subgid"];
const PLAIN: &str = "[options]\nHoldPkg     = pacman glibc\nArchitecture = auto\nCheckSpace\nParallelDownloads = 5\nSigLevel    = Required DatabaseOptional\nLocalFileSigLevel = Optional\n\n[core]\nInclude = /etc/pacman.d/mirrorlist\n\n[extra]\nInclude = /etc/pacman.d/mirrorlist\n\n[multilib]\nInclude = /etc/pacman.d/mirrorlist\n";

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Trouble {
    gone: bool,
    meant: bool,
    empty: Vec<String>,
    silent: bool,
    marked: bool,
}

impl Trouble {
    pub fn any(&self) -> bool {
        self.packages() || self.silent || self.marked
    }

    pub fn packages(&self) -> bool {
        self.gone || !self.empty.is_empty()
    }

    pub fn sure(&self) -> bool {
        self.any() && !(self.meant && self.empty.is_empty())
    }

    pub fn words(&self) -> String {
        let mut all = Vec::new();
        if self.gone {
            all.push(t!("paket depoları ayarda yok").to_string());
        }
        if !self.empty.is_empty() {
            all.push(t!("indirme sunucusu yok ({})", some_of(&self.empty, 3, t!("depo"))));
        }
        if self.silent {
            all.push(t!("dil listesinde açık dil yok").into());
        }
        if self.marked && all.is_empty() {
            all.push(t!("elle onarılmış, öbür ayarlara daha bakılmamış").into());
        }
        listed(&all)
    }
}

pub enum Told {
    Did(String),
    Warned(String),
}

type Repo = (String, usize);

struct Pc {
    root: PathBuf,
    read: fn(&Path, &Path) -> Option<Vec<Repo>>,
}

pub fn look() -> Trouble {
    if which("pacman-conf").is_none() { Trouble::default() } else { this().look() }
}

fn this() -> Pc {
    Pc { root: "/".into(), read: |_, conf| as_pacman_reads(conf) }
}

fn as_pacman_reads(conf: &Path) -> Option<Vec<Repo>> {
    let out = Command::new("pacman-conf").arg("--config").arg(conf).env("LC_ALL", "C").output().ok()?;
    out.status.success().then(|| repos_in(&String::from_utf8_lossy(&out.stdout)))
}

fn repos_in(dump: &str) -> Vec<Repo> {
    let mut all: Vec<Repo> = Vec::new();
    for l in dump.lines().map(str::trim) {
        if let Some(name) = l.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            all.push((name.into(), 0));
        } else if let (Some(last), Some(("Server", _))) = (all.last_mut(), l.split_once('=').map(|(k, v)| (k.trim(), v))) {
            last.1 += 1;
        }
    }
    all.retain(|(name, _)| name != "options");
    all
}

fn lists_in(conf: &str) -> Vec<String> {
    let mut all: Vec<String> = Vec::new();
    for (_, p) in said(conf).iter().filter_map(|l| l.split_once('=')).filter(|(k, _)| k.trim() == "Include") {
        let p = p.trim();
        if p.starts_with('/') && !p.contains(['*', '?', '[']) && !p.contains("/../") && !all.iter().any(|a| a == p) {
            all.push(p.into());
        }
    }
    all
}

fn has_cachyos(conf: &str) -> bool {
    said(conf).iter().any(|l| l.starts_with("[cachyos"))
}

fn build(cpuinfo: &str, synced: &[String]) -> &'static str {
    let flags: Vec<&str> = cpuinfo.lines().find_map(|l| l.strip_prefix("flags")?.split_once(':')).map_or(Vec::new(), |(_, f)| f.split_whitespace().collect());
    let has = |all: &[&str]| all.iter().all(|f| flags.contains(f));
    let v3 = has(&["avx", "avx2", "bmi1", "bmi2", "f16c", "fma", "abm", "movbe"]);
    let v4 = v3 && has(&["avx512f", "avx512bw", "avx512cd", "avx512dq", "avx512vl"]);
    let zen4 = v4 && cpuinfo.contains("AuthenticAMD");
    let runs: Vec<&str> = [("znver4", zen4), ("v4", v4), ("v3", v3)].into_iter().filter(|(_, r)| *r).map(|(b, _)| b).collect();
    let had = runs.iter().find(|b| synced.iter().any(|s| *s == format!("cachyos-{b}") || *s == format!("cachyos-extra-{b}")));
    had.or(runs.first()).copied().unwrap_or("")
}

fn rebuilt(conf: &str, build: &str) -> String {
    let mut own = Vec::new();
    if !build.is_empty() {
        let list = if build == "znver4" { "v4" } else { build };
        own.extend(["", "core-", "extra-"].map(|part| (format!("cachyos-{part}{build}"), format!("cachyos-{list}-mirrorlist"))));
    }
    own.push(("cachyos".into(), "cachyos-mirrorlist".into()));
    let (mut out, mut put, mut multilib) = (Vec::new(), false, false);
    for l in conf.lines() {
        let bare = l.trim();
        if !put && bare.starts_with('[') && bare != "[options]" {
            put = true;
            for (name, list) in &own {
                out.push(format!("[{name}]\nInclude = /etc/pacman.d/{list}\n"));
            }
        }
        if bare.trim_start_matches('#').trim() == "[multilib]" {
            multilib = true;
            out.push("[multilib]".into());
        } else if multilib && bare.trim_start_matches('#').trim_start().starts_with("Include") {
            multilib = false;
            out.push(bare.trim_start_matches('#').trim_start().into());
        } else {
            out.push(l.into());
        }
    }
    out.join("\n") + "\n"
}

fn everywhere(list: &str) -> Vec<String> {
    let cachyos = |arch: &str| ["cdn77", "download"].map(|s| format!("Server = https://{s}.cachyos.org/repo/{arch}/$repo")).to_vec();
    match list.rsplit('/').next().unwrap_or(list) {
        "mirrorlist" => ["fastly", "geo"].map(|s| format!("Server = https://{s}.mirror.pkgbuild.com/$repo/os/$arch")).to_vec(),
        "cachyos-mirrorlist" => cachyos("$arch"),
        "cachyos-v3-mirrorlist" => cachyos("$arch_v3"),
        "cachyos-v4-mirrorlist" => cachyos("$arch_v4"),
        _ => Vec::new(),
    }
}

fn spoken(locale_conf: &str) -> Vec<String> {
    let mut all: Vec<String> = Vec::new();
    for (k, v) in locale_conf.lines().filter_map(|l| l.trim().split_once('=')) {
        let v = v.trim_matches(['"', '\'', ' ']);
        if (k == "LANG" || k.starts_with("LC_")) && !v.is_empty() && !["C", "POSIX", "C.UTF-8"].contains(&v) && !all.iter().any(|a| a == v) {
            all.push(v.into());
        }
    }
    all
}

fn lines_for(languages: &[String], list: &str) -> String {
    let known: Vec<&str> = list.lines().map(|l| l.trim_start_matches('#').trim()).collect();
    let line = |l: &String| known.iter().find(|k| k.split_whitespace().next() == Some(l)).map_or(format!("{l} UTF-8"), |k| k.to_string());
    languages.iter().map(line).collect::<Vec<_>>().join("\n") + "\n"
}

fn brought(files: &str) -> Vec<(&str, &str)> {
    files.lines().skip_while(|l| *l != "%BACKUP%").skip(1).take_while(|l| !l.is_empty() && !l.starts_with('%')).filter_map(|l| l.rsplit_once('\t')).collect()
}

fn package_of(folder: &str) -> &str {
    folder.rsplitn(3, '-').last().unwrap_or(folder)
}

fn sums(files: &[PathBuf]) -> BTreeMap<PathBuf, String> {
    let mut all = BTreeMap::new();
    for some in files.chunks(200) {
        let Ok(out) = Command::new("md5sum").arg("--").args(some).env("LC_ALL", "C").output() else { continue };
        all.extend(String::from_utf8_lossy(&out.stdout).lines().filter_map(|l| l.split_once("  ")).map(|(sum, p)| (PathBuf::from(p), sum.to_string())));
    }
    all
}

#[derive(Clone, Debug, PartialEq)]
enum From {
    Picture(u32),
    Copy(PathBuf),
}

impl Pc {
    fn at(&self, path: &str) -> PathBuf {
        self.root.join(path.trim_start_matches('/'))
    }

    fn text(&self, path: &str) -> String {
        std::fs::read_to_string(self.at(path)).unwrap_or_default()
    }

    fn is_cachyos(&self) -> bool {
        self.text("/etc/os-release").lines().any(|l| matches!(l.trim(), "ID=cachyos" | "ID=\"cachyos\""))
    }

    fn whole(&self, repos: &[Repo]) -> bool {
        !repos.is_empty() && repos.iter().all(|(_, n)| *n > 0) && self.enough(repos)
    }

    fn enough(&self, repos: &[Repo]) -> bool {
        if self.is_cachyos() { repos.iter().any(|(name, _)| name.starts_with("cachyos")) } else { !repos.is_empty() }
    }

    fn look(&self) -> Trouble {
        let repos = (self.read)(&self.root, &self.at(CONF)).unwrap_or_default();
        let gone = !self.enough(&repos);
        Trouble {
            gone,
            meant: gone && !repos.is_empty() && !self.as_brought(CONF, "pacman"),
            empty: repos.into_iter().filter(|(_, n)| *n == 0).map(|(name, _)| name).collect(),
            silent: self.at(LANGUAGES).is_file() && said(&self.text(LANGUAGES)).is_empty() && !spoken(&self.text("/etc/locale.conf")).is_empty() && !self.has_package("glibc-locales"),
            marked: self.at(MARK).is_file(),
        }
    }

    fn record(&self, package: &str) -> Option<PathBuf> {
        std::fs::read_dir(self.at("/var/lib/pacman/local")).into_iter().flatten().flatten().find(|e| e.file_name().to_str().is_some_and(|f| f.contains('-') && package_of(f) == package)).map(|e| e.path())
    }

    fn has_package(&self, name: &str) -> bool {
        self.record(name).is_some()
    }

    fn as_brought(&self, path: &str, package: &str) -> bool {
        let files = self.record(package).and_then(|r| std::fs::read_to_string(r.join("files")).ok()).unwrap_or_default();
        let (rel, file) = (path.trim_start_matches('/'), self.at(path));
        brought(&files).iter().any(|(p, sum)| *p == rel && sums(std::slice::from_ref(&file)).get(&file).is_some_and(|s| s == sum))
    }

    fn pictures(&self) -> Vec<(u32, PathBuf)> {
        let mut all: Vec<(u32, PathBuf)> = std::fs::read_dir(self.at("/.snapshots"))
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|e| Some((e.file_name().to_str()?.parse().ok()?, e.path().join("snapshot"))))
            .filter(|(_, p)| p.join("etc").is_dir())
            .collect();
        all.sort_by_key(|(n, _)| std::cmp::Reverse(*n));
        all
    }

    fn earlier(&self, path: &str) -> Vec<(From, String)> {
        let rel = path.trim_start_matches('/');
        let mut copies: Vec<PathBuf> = std::fs::read_dir(self.at(KEPT)).into_iter().flatten().flatten().map(|e| e.path().join(rel)).collect();
        copies.sort();
        copies.reverse();
        let all = self.pictures().into_iter().map(|(n, p)| (From::Picture(n), p.join(rel))).chain(copies.into_iter().map(|p| (From::Copy(p.clone()), p)));
        let mut out: Vec<(From, String)> = Vec::new();
        for (from, file) in all {
            if let Ok(text) = std::fs::read_to_string(file)
                && !out.iter().any(|(_, t)| *t == text)
            {
                out.push((from, text));
            }
        }
        out
    }

    fn beside(&self) -> Vec<(From, String)> {
        let mut all: Vec<PathBuf> = std::fs::read_dir(self.at("/etc"))
            .into_iter()
            .flatten()
            .flatten()
            .filter(|e| e.file_name().to_str().is_some_and(|n| n.starts_with("pacman.conf.") && !n.ends_with(".pacnew")))
            .map(|e| e.path())
            .collect();
        all.sort_by_key(|p| std::cmp::Reverse(p.metadata().and_then(|m| m.modified()).ok()));
        all.into_iter().filter_map(|p| Some((From::Copy(p.clone()), std::fs::read_to_string(p).ok()?))).collect()
    }

    fn keep(&self, kept: &Path, path: &str) -> bool {
        let (file, to) = (self.at(path), kept.join(path.trim_start_matches('/')));
        !file.exists() || to.exists() || to.parent().is_some_and(|d| std::fs::create_dir_all(d).is_ok()) && std::fs::copy(&file, to).is_ok()
    }

    fn put(&self, kept: &Path, path: &str, text: &str) -> bool {
        let file = self.at(path);
        if !self.keep(kept, path) {
            return false;
        }
        if file.is_file() {
            return replace(&file, text).is_ok();
        }
        !file.exists() && std::fs::OpenOptions::new().write(true).create_new(true).mode(0o644).open(&file).and_then(|mut f| f.write_all(text.as_bytes())).is_ok()
    }

    fn list_back(&self, kept: &Path, list: &str, tell: &mut dyn FnMut(Told)) {
        let now = self.text(list);
        if has_server(&now) {
            return;
        }
        let last = std::iter::once(self.text(&format!("{list}-backup")));
        let had = last.chain(self.earlier(list).into_iter().map(|(_, t)| t)).find(|t| has_server(t));
        let text = had.unwrap_or_else(|| everywhere(list).into_iter().chain(now.lines().map(str::to_string)).collect::<Vec<_>>().join("\n") + "\n");
        if has_server(&text) && self.put(kept, list, &text) {
            let n = text.lines().filter(|l| has_server(l)).count();
            tell(Told::Did(t!("Sunucu listesi geri geldi: {} ({} sunucu).", list.rsplit('/').next().unwrap_or(list), n)));
        }
    }

    fn holds(&self, kept: &Path, text: &str) -> bool {
        let trial = kept.join("deneme.conf");
        let _ = std::fs::remove_file(&trial);
        let written = std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&trial).and_then(|mut f| f.write_all(text.as_bytes()));
        let fine = written.is_ok() && (self.read)(&self.root, &trial).is_some_and(|r| self.whole(&r));
        let _ = std::fs::remove_file(&trial);
        fine
    }

    fn packages_back(&self, found: &Trouble, kept: &Path, tell: &mut dyn FnMut(Told)) {
        let now = self.text(CONF);
        let mut ways: Vec<(Option<From>, String)> = Vec::new();
        if found.gone {
            let cachyos = self.is_cachyos();
            ways.extend(self.earlier(CONF).into_iter().chain(self.beside()).filter(|(_, t)| *t != now && (!cachyos || has_cachyos(t))).map(|(f, t)| (Some(f), t)));
            if cachyos {
                let synced: Vec<String> = std::fs::read_dir(self.at("/var/lib/pacman/sync")).into_iter().flatten().flatten().filter_map(|e| Some(e.file_name().to_str()?.strip_suffix(".db")?.to_string())).collect();
                let build = build(&self.text("/proc/cpuinfo"), &synced);
                ways.push((None, rebuilt(if (self.read)(&self.root, &self.at(CONF)).is_some_and(|r| !r.is_empty()) { &now } else { PLAIN }, build)));
            }
        } else {
            ways.push((None, now.clone()));
        }
        for (from, text) in ways {
            for list in lists_in(&text) {
                self.list_back(kept, &list, tell);
            }
            if !self.holds(kept, &text) || text != now && !self.put(kept, CONF, &text) {
                continue;
            }
            if text != now {
                tell(Told::Did(match from {
                    Some(From::Picture(n)) => t!("Paket ayarı geri geldi ({} numaralı geri dönüş noktasındaki hâli).", n),
                    Some(From::Copy(p)) => t!("Paket ayarı geri geldi ({} dosyasındaki hâli).", p.display()),
                    None => t!("Paket ayarına CachyOS'un depoları yeniden yazıldı.").into(),
                }));
            }
            return;
        }
    }

    fn languages_back(&self, kept: &Path, tell: &mut dyn FnMut(Told)) {
        let (now, spoken) = (self.text(LANGUAGES), spoken(&self.text("/etc/locale.conf")));
        let had = self.earlier(LANGUAGES).into_iter().map(|(_, t)| t).find(|t| !said(t).is_empty());
        let on = had.unwrap_or_else(|| {
            let mut all = spoken.clone();
            if !all.iter().any(|l| l == "en_US.UTF-8") {
                all.push("en_US.UTF-8".into());
            }
            lines_for(&all, &now)
        });
        let text = languages(&on, &now);
        if !self.put(kept, LANGUAGES, &text) {
            return;
        }
        tell(Told::Did(t!("Dil listesinde açık olan diller geri geldi: {}.", some_of(&said(&text).iter().map(|l| l.split_whitespace().next().unwrap_or(l).to_string()).collect::<Vec<_>>(), 4, t!("dil")))));
        let plain = |l: &str| l.to_lowercase().replace('-', "");
        let made = |l: &String| Command::new("locale").arg("-a").output().is_ok_and(|o| String::from_utf8_lossy(&o.stdout).lines().any(|m| plain(m) == plain(l)));
        if self.root == Path::new("/") && !spoken.iter().all(made) {
            let _ = Command::new("locale-gen").output();
        }
    }

    fn others(&self) -> Vec<(String, PathBuf)> {
        let records = |root: &Path| root.join("var/lib/pacman/local");
        let mut now: BTreeMap<String, (String, String)> = BTreeMap::new();
        for e in std::fs::read_dir(records(&self.root)).into_iter().flatten().flatten() {
            let (Ok(files), Some(folder)) = (std::fs::read_to_string(e.path().join("files")), e.file_name().to_str().map(str::to_string)) else { continue };
            now.extend(brought(&files).into_iter().filter(|(p, _)| p.starts_with("etc/")).map(|(p, sum)| (p.to_string(), (sum.to_string(), package_of(&folder).to_string()))));
        }
        now.retain(|p, _| self.at(p).symlink_metadata().is_ok_and(|m| m.is_file()));
        let sum = sums(&now.keys().map(|p| self.at(p)).collect::<Vec<_>>());
        now.retain(|p, (brought, _)| sum.get(&self.at(p)) == Some(brought));
        let pictures = self.pictures();
        let mut folders: BTreeMap<u32, Vec<String>> = BTreeMap::new();
        let mut out = Vec::new();
        for (path, (_, package)) in &now {
            let Ok(mine) = std::fs::read(self.at(path)) else { continue };
            let Some((n, picture)) = pictures.iter().find(|(_, p)| std::fs::read(p.join(path)).is_ok_and(|old| old != mine)) else { continue };
            let there = folders.entry(*n).or_insert_with(|| std::fs::read_dir(records(picture)).into_iter().flatten().flatten().filter_map(|e| e.file_name().into_string().ok()).collect());
            let then = there.iter().find(|f| package_of(f) == package).and_then(|f| std::fs::read_to_string(records(picture).join(f).join("files")).ok());
            let old = picture.join(path);
            if then.is_some_and(|t| brought(&t).iter().any(|(p, sum)| p == path && sums(std::slice::from_ref(&old)).get(&old).is_some_and(|s| s != sum))) {
                out.push((format!("/{path}"), old));
            }
        }
        out
    }

    fn others_back(&self, kept: &Path, tell: &mut dyn FnMut(Told)) {
        let (mut back, mut left) = (Vec::new(), Vec::new());
        for (path, old) in self.others() {
            if ACCOUNTS.contains(&path.as_str()) || [CONF, LANGUAGES].contains(&path.as_str()) || path.starts_with("/etc/pacman.d/") {
                continue;
            }
            if kind(&path) != Kind::Leave && std::fs::read_to_string(&old).is_ok_and(|text| self.put(kept, &path, &text)) { back.push(path) } else { left.push(path) }
        }
        if !back.is_empty() {
            tell(Told::Did(t!("Paketin ilk hâline dönmüş {} ayar dosyası da eski hâline geldi: {}.", back.len(), some_of(&back, 6, t!("dosya")))));
        }
        if !left.is_empty() {
            tell(Told::Warned(t!("Şunlar da paketin ilk hâline dönmüş, ama oturum açmayı etkileyebileceği için dokunulmadı: {}.", some_of(&left, 6, t!("dosya")))));
        }
    }

    fn mend(&self, kept: &Path, tell: &mut dyn FnMut(Told)) -> bool {
        let found = self.look();
        if !found.any() {
            tell(Told::Did(t!("Paket depoları ve sunucu listeleri yerinde.").into()));
            return true;
        }
        let private = |d: &Path| std::fs::set_permissions(d, std::fs::Permissions::from_mode(0o700));
        if std::fs::create_dir_all(kept).and_then(|_| kept.parent().map_or(Ok(()), private)).and_then(|_| private(kept)).is_err() {
            tell(Told::Warned(t!("Paket ayarı onarılmadı: eskisini saklayacak yer açılamadı.").into()));
            return false;
        }
        if found.packages() {
            self.packages_back(&found, kept, tell);
        }
        if found.silent {
            self.languages_back(kept, tell);
        }
        if found.gone || found.silent || found.marked {
            self.others_back(kept, tell);
        }
        if found.marked && self.keep(kept, MARK) {
            let _ = std::fs::remove_file(self.at(MARK));
        }
        let left = self.look();
        if left.any() {
            tell(Told::Warned(t!("Paket ayarı tam onarılamadı: {}.", left.words())));
        }
        if std::fs::remove_dir(kept).is_err() {
            tell(Told::Did(t!("Bundan önceki hâlleri {} klasöründe duruyor.", kept.display())));
        }
        !left.any()
    }
}

pub fn run(w: &mut Work) -> bool {
    w.say(t!("Paket depolarına ve sunucu listelerine bakılıyor"));
    let kept = Path::new(KEPT).join(format!("{}-depo", w.dir.file_name().unwrap_or_default().to_string_lossy()));
    this().mend(&kept, &mut |told| match told {
        Told::Did(s) => w.did(s),
        Told::Warned(s) => w.warn(s),
    })
}

pub fn main(args: &[String]) -> i32 {
    unsafe extern "C" {
        fn geteuid() -> u32;
    }
    if args.first().is_none_or(|a| a != "onar") {
        let found = look();
        if found.any() {
            println!("{}", found.words());
        }
        return if found.sure() { 3 } else if found.any() { 4 } else { 0 };
    }
    if unsafe { geteuid() } != 0 {
        return 5;
    }
    let kept = Path::new(KEPT).join(format!("{}_depo", zaman::stamp(zaman::now())));
    let fine = this().mend(&kept, &mut |told| match told {
        Told::Did(s) => println!("  \x1b[32m✓\x1b[0m {s}"),
        Told::Warned(s) => println!("  \x1b[33m!\x1b[0m {s}"),
    });
    i32::from(!fine)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn by_hand(root: &Path, conf: &Path) -> Option<Vec<Repo>> {
        let text = std::fs::read_to_string(conf).ok()?;
        let mut dump = String::new();
        for l in said(&text) {
            match l.split_once('=').map(|(k, v)| (k.trim(), v.trim())) {
                Some(("Include", p)) => dump += &std::fs::read_to_string(root.join(p.trim_start_matches('/'))).unwrap_or_default().lines().filter(|l| has_server(l)).map(|l| format!("{l}\n")).collect::<String>(),
                _ if l == "bozuk satır [" => return None,
                _ => dump += &format!("{l}\n"),
            }
        }
        Some(repos_in(&dump))
    }

    const BRINGS: &str = "#\n# /etc/pacman.conf\n#\n[options]\nHoldPkg     = pacman glibc\nArchitecture = auto\n#Color\nParallelDownloads = 5\n\n#[core-testing]\n#Include = /etc/pacman.d/mirrorlist\n\n[core]\nInclude = /etc/pacman.d/mirrorlist\n\n[extra]\nInclude = /etc/pacman.d/mirrorlist\n\n#[multilib-testing]\n#Include = /etc/pacman.d/mirrorlist\n\n#[multilib]\n#Include = /etc/pacman.d/mirrorlist\n\n#[custom]\n#Server = file:///srv/custompkgs\n";
    const ZEN4: &str = "vendor_id\t: AuthenticAMD\nflags\t\t: fpu avx f16c fma abm movbe avx2 bmi1 bmi2 avx512f avx512dq avx512cd avx512bw avx512vl avx512_bf16\n";

    struct Tried {
        pc: Pc,
        told: Vec<String>,
    }

    impl Tried {
        fn new(name: &str) -> Tried {
            let root = std::env::temp_dir().join(format!("adareva-depo-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&root);
            let t = Tried { pc: Pc { root, read: by_hand }, told: Vec::new() };
            t.file("etc/os-release", "NAME=\"CachyOS Linux\"\nID=cachyos\nID_LIKE=arch\n");
            t.file("etc/pacman.conf", BRINGS);
            t.file("etc/pacman.d/mirrorlist", "## Germany\n#Server = https://a/$repo/os/$arch\n#Server = https://b/$repo/os/$arch\n");
            for v in ["", "v3-", "v4-"] {
                t.file(&format!("etc/pacman.d/cachyos-{v}mirrorlist"), "Server = https://c/repo/$arch/$repo\n");
            }
            t.file("etc/locale.conf", "LANG=tr_TR.UTF-8\nLC_TIME=\"tr_TR.UTF-8\"\n");
            t.file("etc/locale.gen", "# diller\ntr_TR.UTF-8 UTF-8\n");
            t.file("proc/cpuinfo", ZEN4);
            t.record("", "pacman-7.1.0.r9.g54d9411-6", &[("etc/pacman.conf", BRINGS)]);
            t
        }
        fn record(&self, root: &str, package: &str, files: &[(&str, &str)]) {
            let f = self.pc.root.join("md5");
            let sum = |text: &str| {
                std::fs::write(&f, text).unwrap();
                sums(std::slice::from_ref(&f)).remove(&f).unwrap()
            };
            let lines: String = files.iter().map(|(p, text)| format!("{p}\t{}\n", sum(text))).collect();
            self.file(&format!("{root}var/lib/pacman/local/{package}/files"), &format!("%FILES%\netc/\n\n%BACKUP%\n{lines}\n"));
        }
        fn file(&self, path: &str, text: &str) {
            let p = self.pc.root.join(path);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, text).unwrap();
        }
        fn read(&self, path: &str) -> String {
            self.pc.text(path)
        }
        fn mend(&mut self) -> bool {
            let kept = self.pc.root.join("var/lib/adareva-bakim/ayar-yedek/simdi");
            let mut told = Vec::new();
            let fine = self.pc.mend(&kept, &mut |t| {
                told.push(match t {
                    Told::Did(s) => format!("+ {s}"),
                    Told::Warned(s) => format!("! {s}"),
                })
            });
            self.told = told;
            fine
        }
        fn names(&self) -> Vec<String> {
            (self.pc.read)(&self.pc.root, &self.pc.at(CONF)).unwrap().into_iter().map(|(n, _)| n).collect()
        }
    }
    impl Drop for Tried {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.pc.root);
        }
    }

    fn own() -> String {
        rebuilt(BRINGS, "znver4").replace("#Color", "Color\nILoveCandy")
    }

    #[test]
    fn a_lost_conf_comes_back_from_the_newest_picture_that_has_it() {
        let mut t = Tried::new("resim");
        assert_eq!(t.pc.look(), Trouble { gone: true, empty: vec!["core".into(), "extra".into()], ..Trouble::default() });
        assert_eq!(t.pc.look().words(), "paket depoları ayarda yok ve indirme sunucusu yok (core ve extra)");
        t.file("etc/pacman.d/mirrorlist-backup", &"Server = https://hizli/$repo/os/$arch\n".repeat(74));
        t.file(".snapshots/9/snapshot/etc/pacman.conf", &format!("{}# dokuz\n", own()));
        t.file(".snapshots/12/snapshot/etc/pacman.conf", &format!("{}# on iki\n", own()));
        t.file(".snapshots/101/snapshot/etc/pacman.conf", BRINGS);
        assert!(t.mend(), "{:?}", t.told);
        assert!(t.read(CONF).ends_with("# on iki\n") && t.read(CONF).contains("\nILoveCandy\n"));
        assert_eq!(t.names(), ["cachyos-znver4", "cachyos-core-znver4", "cachyos-extra-znver4", "cachyos", "core", "extra", "multilib"]);
        assert_eq!(t.told[..2], ["+ Sunucu listesi geri geldi: mirrorlist (74 sunucu).", "+ Paket ayarı geri geldi (12 numaralı geri dönüş noktasındaki hâli)."]);
        let kept = t.pc.root.join("var/lib/adareva-bakim/ayar-yedek");
        assert_eq!(std::fs::read_to_string(kept.join("simdi/etc/pacman.conf")).unwrap(), BRINGS);
        assert!(kept.join("simdi/etc/pacman.d/mirrorlist").is_file() && kept.metadata().unwrap().permissions().mode() & 0o777 == 0o700);
        assert!(!t.pc.look().any() && t.mend());
        assert_eq!(t.told, ["+ Paket depoları ve sunucu listeleri yerinde."]);
    }

    #[test]
    fn without_a_picture_cachyos_own_lines_are_written() {
        let mut t = Tried::new("yazilan");
        assert!(t.mend(), "{:?}", t.told);
        assert_eq!(t.names(), ["cachyos-znver4", "cachyos-core-znver4", "cachyos-extra-znver4", "cachyos", "core", "extra", "multilib"]);
        let conf = t.read(CONF);
        assert!(conf.contains("[cachyos-extra-znver4]\nInclude = /etc/pacman.d/cachyos-v4-mirrorlist\n\n[cachyos]\nInclude = /etc/pacman.d/cachyos-mirrorlist\n\n[core]\n"), "{conf}");
        assert!(conf.contains("\n#[multilib-testing]\n#Include = /etc/pacman.d/mirrorlist\n\n[multilib]\nInclude = /etc/pacman.d/mirrorlist\n\n#[custom]\n#Server"), "{conf}");
        let list = t.read("/etc/pacman.d/mirrorlist");
        assert!(list.starts_with("Server = https://fastly.mirror.pkgbuild.com/$repo/os/$arch\nServer = https://geo.") && list.contains("#Server = https://b/"), "{list}");
        let mut t = Tried::new("okunmaz");
        t.file("etc/pacman.conf", "bozuk satır [\n");
        assert!(t.pc.look().gone && t.mend(), "{:?}", t.told);
        assert_eq!(t.names().len(), 7);
    }

    #[test]
    fn a_copy_that_was_kept_does_too_but_not_one_from_before_cachyos() {
        let mut t = Tried::new("kopya");
        t.file("etc/pacman.conf.bak", &BRINGS.replace("#Color", "Color"));
        t.file("var/lib/adareva-bakim/ayar-yedek/2026-12-24_05/etc/pacman.conf", &format!("{}# saklanan\n", own()));
        t.file(".snapshots/3/snapshot/etc/pacman.d/mirrorlist", "Server = https://resimdeki/$repo\n");
        assert!(t.mend(), "{:?}", t.told);
        assert!(t.read(CONF).ends_with("# saklanan\n") && t.read("/etc/pacman.d/mirrorlist").contains("resimdeki"));
        let mut t = Tried::new("sonraki");
        t.file(".snapshots/8/snapshot/etc/pacman.conf", &format!("{}\n[baskasi]\nInclude = /etc/pacman.d/baskasi-mirrorlist\n", own()));
        t.file(".snapshots/7/snapshot/etc/pacman.conf", &format!("{}# yedi\n", own()));
        assert!(t.mend(), "{:?}", t.told);
        assert!(t.read(CONF).ends_with("# yedi\n") && !t.pc.at("/etc/pacman.d/baskasi-mirrorlist").exists());
    }

    #[test]
    fn repositories_that_the_user_took_out_are_only_spoken_of() {
        let t = Tried::new("bilerek");
        t.file("etc/pacman.d/mirrorlist", "Server = https://a/$repo\n");
        assert!(t.pc.look().any() && t.pc.look().sure(), "as the package brings it");
        t.file("etc/pacman.conf", &BRINGS.replace("#Color", "Color"));
        assert!(t.pc.look().any() && t.pc.look().packages() && !t.pc.look().sure());
        t.file("etc/pacman.d/mirrorlist", "");
        assert!(t.pc.look().sure());
    }

    #[test]
    fn a_list_that_was_emptied_comes_back_and_the_conf_stays() {
        let mut t = Tried::new("liste");
        t.file("etc/pacman.conf", &own());
        t.file("etc/pacman.d/cachyos-v4-mirrorlist", "");
        assert_eq!(t.pc.look().words(), "indirme sunucusu yok (cachyos-znver4, cachyos-core-znver4, cachyos-extra-znver4 ve 3 depo daha)");
        assert!(t.mend(), "{:?}", t.told);
        assert_eq!(t.read(CONF), own());
        assert!(t.read("/etc/pacman.d/cachyos-v4-mirrorlist").starts_with("Server = https://cdn77.cachyos.org/repo/$arch_v4/$repo\n"));
        assert_eq!(t.told.len(), 3, "{:?}", t.told);
        let mut t = Tried::new("arch");
        t.file("etc/os-release", "ID=arch\n");
        t.file("etc/pacman.d/mirrorlist", "Server = https://a/$repo\n");
        assert!(!t.pc.look().any());
        t.file("etc/pacman.d/mirrorlist", "#Server = https://a/$repo\n");
        assert!(t.pc.look().empty.len() == 2 && t.mend() && t.read(CONF) == BRINGS, "{:?}", t.told);
    }

    #[test]
    fn languages_and_other_settings_that_were_emptied_come_back() {
        let mut t = Tried::new("ayarlar");
        t.file("etc/pacman.conf", &own());
        t.file("etc/pacman.d/mirrorlist", "Server = https://a/$repo\n");
        t.file("etc/pacman.conf.bozuk", BRINGS);
        t.file("etc/locale.gen", "# yeni\n#en_US.UTF-8 UTF-8  \n#tr_TR.UTF-8 UTF-8  \n");
        for (p, text) in [("etc/x.conf", "yeni\n"), ("etc/pam.d/x", "yeni\n"), ("etc/y.conf", "sürüm 2\n"), ("etc/z.conf", "benim\n")] {
            t.file(p, text);
        }
        t.record("", "paket-2-1", &[("etc/x.conf", "yeni\n"), ("etc/pam.d/x", "yeni\n"), ("etc/y.conf", "sürüm 2\n"), ("etc/z.conf", "yeni\n"), ("etc/yok.conf", "yeni\n")]);
        let then = ".snapshots/40/snapshot/";
        for (p, text) in [("etc/x.conf", "benim\n"), ("etc/pam.d/x", "benim\n"), ("etc/y.conf", "sürüm 1\n"), ("etc/z.conf", "başka\n"), ("etc/locale.gen", "tr_TR.UTF-8 UTF-8\nen_US.UTF-8 UTF-8\n")] {
            t.file(&format!("{then}{p}"), text);
        }
        t.record(then, "paket-1-1", &[("etc/x.conf", "eski\n"), ("etc/pam.d/x", "eski\n"), ("etc/y.conf", "sürüm 1\n"), ("etc/z.conf", "eski\n")]);
        t.file(".snapshots/41/snapshot/etc/x.conf", "yeni\n");
        assert_eq!(t.pc.look(), Trouble { silent: true, marked: true, ..Trouble::default() });
        assert!(t.mend(), "{:?}", t.told);
        assert_eq!(t.read(LANGUAGES), "# yeni\nen_US.UTF-8 UTF-8\ntr_TR.UTF-8 UTF-8\n");
        assert_eq!(["x.conf", "pam.d/x", "y.conf", "z.conf"].map(|p| t.read(&format!("/etc/{p}"))), ["benim\n", "yeni\n", "sürüm 2\n", "benim\n"]);
        assert!(!t.pc.at(MARK).exists());
        assert_eq!(t.told[..3], ["+ Dil listesinde açık olan diller geri geldi: en_US.UTF-8 ve tr_TR.UTF-8.", "+ Paketin ilk hâline dönmüş 1 ayar dosyası da eski hâline geldi: /etc/x.conf.", "! Şunlar da paketin ilk hâline dönmüş, ama oturum açmayı etkileyebileceği için dokunulmadı: /etc/pam.d/x."]);
        let mut t = Tried::new("dil");
        t.file("etc/pacman.conf", &own());
        t.file("etc/pacman.d/mirrorlist", "Server = https://a/$repo\n");
        t.file("etc/locale.gen", "#en_US.UTF-8 UTF-8  \n#tr_TR.UTF-8 UTF-8  \n");
        assert!(t.pc.look().silent && !t.pc.look().packages() && t.mend());
        assert_eq!(t.read(LANGUAGES), "en_US.UTF-8 UTF-8\ntr_TR.UTF-8 UTF-8\n");
        t.file("etc/locale.gen", "#tr_TR.UTF-8 UTF-8  \n");
        t.file("var/lib/pacman/local/glibc-locales-2.42-1/files", "");
        assert!(!t.pc.look().any());
    }

    #[test]
    fn the_build_is_the_processors_and_the_one_it_had() {
        let intel = ZEN4.replace("AuthenticAMD", "GenuineIntel");
        let had = |all: &[&str]| all.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!((build(ZEN4, &[]), build(&intel, &[])), ("znver4", "v4"));
        assert_eq!((build(ZEN4, &had(&["core", "cachyos-v3"])), build(&intel, &had(&["cachyos-extra-znver4"]))), ("v3", "v4"));
        assert_eq!((build(&intel.replace("avx512vl", ""), &[]), build("flags : fpu sse2\n", &had(&["cachyos-v3"])), build("", &[])), ("v3", "", ""));
        assert!(rebuilt(BRINGS, "").contains("ParallelDownloads = 5\n\n#[core-testing]\n#Include = /etc/pacman.d/mirrorlist\n\n[cachyos]\nInclude = /etc/pacman.d/cachyos-mirrorlist\n\n[core]\n"));
    }

    #[test]
    fn what_pacman_and_its_records_say_is_read() {
        let dump = "[options]\nRootDir = /\nServer = yok\n[core]\nUsage = All\nServer = https://a/\nServer = https://b/\nCacheServer = https://c/\n[extra]\nUsage = All\n";
        assert_eq!(repos_in(dump), [("core".into(), 2), ("extra".into(), 0)]);
        assert_eq!(lists_in("Include = /etc/pacman.d/a\n#Include = /etc/b\nInclude=/etc/pacman.d/a\nInclude = /etc/c/*.conf\nServer = https://x\n"), ["/etc/pacman.d/a"]);
        assert_eq!(brought("%FILES%\netc/\netc/x\n\n%BACKUP%\netc/x\t0123\netc/iki kelime\tabcd\n\n%SON%\n"), [("etc/x", "0123"), ("etc/iki kelime", "abcd")]);
        assert_eq!(["pacman-7.1.0.r9.g54d9411-6", "qt6-base-6.10.1-2.1"].map(package_of), ["pacman", "qt6-base"]);
        assert_eq!(spoken("LANG=tr_TR.UTF-8\nLC_TIME='tr_TR.UTF-8'\nLC_NUMERIC=C\nX=en_US.UTF-8\nLC_MONETARY=en_US.UTF-8\n"), ["tr_TR.UTF-8", "en_US.UTF-8"]);
        assert_eq!(lines_for(&["tr_TR".into(), "xx_XX.UTF-8".into()], "#tr_TR.UTF-8 UTF-8  \n#tr_TR ISO-8859-9  \n"), "tr_TR ISO-8859-9\nxx_XX.UTF-8 UTF-8\n");
    }
}
