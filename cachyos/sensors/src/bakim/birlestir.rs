use std::io::Write;
use std::os::unix::fs::{MetadataExt, OpenOptionsExt, PermissionsExt, fchown};
use std::path::{Path, PathBuf};
use std::process::Command;

use super::isci::Work;
use super::{listed, some_of};
use crate::t;
use crate::jobs::which;

#[derive(Debug, PartialEq)]
pub(super) enum Kind {
    Ours,
    Leave,
    Languages,
    Merge,
}

pub(super) fn kind(path: &str) -> Kind {
    let name = path.rsplit('/').next().unwrap_or(path);
    let under = |dirs: &[&str]| dirs.iter().any(|d| path.starts_with(d));
    if under(&["/etc/pam.d/", "/etc/sudoers", "/etc/security/", "/etc/ssh/", "/etc/polkit-1/", "/etc/nsswitch.conf"]) {
        return Kind::Leave;
    }
    if path == "/etc/locale.gen" {
        return Kind::Languages;
    }
    let ours = ["passwd", "shadow", "group", "gshadow", "subuid", "subgid", "fstab", "crypttab", "hosts", "hostname", "resolv.conf", "locale.conf", "vconsole.conf", "mkinitcpio.conf", "limine.conf"].contains(&name)
        || (path.starts_with("/etc/pacman.d/") && name.contains("mirrorlist"))
        || under(&["/etc/default/limine", "/etc/default/grub", "/etc/mkinitcpio.d/", "/etc/mkinitcpio.conf.d/", "/etc/kernel/"]);
    if ours { Kind::Ours } else { Kind::Merge }
}

fn pairs(a: &[&str], b: &[&str]) -> Option<Vec<Option<usize>>> {
    const MOST: usize = 25_000_000;
    let head = a.iter().zip(b).take_while(|(x, y)| x == y).count();
    let (n, m) = (a.len() - head, b.len() - head);
    let tail = if n.checked_mul(m)? > MOST { a[head..].iter().rev().zip(b[head..].iter().rev()).take_while(|(x, y)| x == y).count() } else { 0 };
    let (n, m) = (n - tail, m - tail);
    if n * m > MOST {
        return None;
    }
    let mut most = vec![0u16; (n + 1) * (m + 1)];
    let at = |i: usize, j: usize| i * (m + 1) + j;
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            most[at(i, j)] = if a[head + i] == b[head + j] { most[at(i + 1, j + 1)] + 1 } else { most[at(i + 1, j)].max(most[at(i, j + 1)]) };
        }
    }
    let mut out: Vec<Option<usize>> = (0..head).map(Some).chain(std::iter::repeat_n(None, n)).chain((0..tail).map(|k| Some(b.len() - tail + k))).collect();
    let (mut i, mut j) = (0, 0);
    while i < n && j < m {
        if a[head + i] == b[head + j] {
            out[head + i] = Some(head + j);
            (i, j) = (i + 1, j + 1);
        } else if most[at(i + 1, j)] >= most[at(i, j + 1)] {
            i += 1;
        } else {
            j += 1;
        }
    }
    Some(out)
}

fn key(line: &str) -> Option<&str> {
    let l = line.trim();
    (!l.is_empty() && !l.starts_with(['#', ';', '['])).then(|| l.split(['=', ' ', '\t']).next().unwrap_or(l).trim())
}

pub fn merge(base: &str, ours: &str, new: &str) -> Option<(String, usize)> {
    let (b, o, n): (Vec<&str>, Vec<&str>, Vec<&str>) = (base.lines().collect(), ours.lines().collect(), new.lines().collect());
    let (to_o, to_n) = (pairs(&b, &o)?, pairs(&b, &n)?);
    let mut out: Vec<&str> = Vec::with_capacity(o.len() + n.len() / 4);
    let mut both = 0;
    let (mut i, mut j, mut k) = (0, 0, 0);
    loop {
        let next = (i..b.len()).find_map(|x| Some((x, to_o[x]?, to_n[x]?)));
        let (x, y, z) = next.unwrap_or((b.len(), o.len(), n.len()));
        let (was, mine, theirs) = (&b[i..x], &o[j..y], &n[k..z]);
        if mine == was {
            out.extend(theirs);
        } else if was.is_empty() && !theirs.is_empty() && theirs != mine {
            let set: Vec<&str> = mine.iter().filter_map(|l| key(l)).collect();
            let more: Vec<&str> = theirs.iter().copied().filter(|l| key(l).is_none_or(|k| !set.contains(&k)) && !mine.contains(l)).collect();
            both += usize::from(more.len() < theirs.len());
            out.extend(more);
            out.extend(mine);
        } else {
            out.extend(mine);
            both += usize::from(theirs != was && theirs != mine);
        }
        if next.is_none() {
            break;
        }
        out.push(b[x]);
        (i, j, k) = (x + 1, y + 1, z + 1);
    }
    let mut text = out.join("\n");
    if !text.is_empty() {
        text.push('\n');
    }
    Some((text, both))
}

pub(super) fn said(text: &str) -> Vec<&str> {
    text.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with(['#', ';'])).collect()
}

pub fn languages(ours: &str, new: &str) -> String {
    let on: Vec<&str> = said(ours);
    let mut left = on.clone();
    let mut out: Vec<String> = new
        .lines()
        .map(|l| {
            let bare = l.trim_start_matches('#').trim();
            if on.contains(&bare) {
                left.retain(|o| *o != bare);
                bare.to_string()
            } else {
                l.to_string()
            }
        })
        .collect();
    out.extend(left.iter().map(|l| l.to_string()));
    out.join("\n") + "\n"
}

fn is_of(file: &str, package: &str) -> bool {
    file.strip_prefix(package).and_then(|r| r.strip_prefix('-')).and_then(|r| r.split_once(".pkg.tar")).is_some_and(|(v, rest)| v.split('-').count() == 3 && !rest.ends_with(".sig"))
}

fn old_default(w: &mut Work, path: &str, new: &str) -> Option<String> {
    let owner = w.run("pacman", &["-Qoq", path]).out.trim().to_string();
    if owner.is_empty() || owner.contains(char::is_whitespace) || which("bsdtar").is_none() {
        return None;
    }
    let mut files: Vec<(std::time::SystemTime, PathBuf)> = std::fs::read_dir("/var/cache/pacman/pkg")
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| is_of(&e.file_name().to_string_lossy(), &owner))
        .filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path())))
        .collect();
    files.sort();
    files.iter().rev().take(6).find_map(|(_, f)| {
        let out = Command::new("bsdtar").arg("-xOf").arg(f).arg(path.trim_start_matches('/')).output().ok()?;
        let text = String::from_utf8(out.stdout).ok()?;
        (out.status.success() && !text.is_empty() && text != new).then_some(text)
    })
}

fn holds(w: &mut Work, path: &str, file: &Path, ours: &Path) -> bool {
    let f = file.to_string_lossy().into_owned();
    if path == "/etc/pacman.conf" {
        let before = w.run("pacman-conf", &["--config", &ours.to_string_lossy(), "--repo-list"]);
        let after = w.run("pacman-conf", &["--config", &f, "--repo-list"]);
        return after.ok && after.out == before.out;
    }
    let shell = path.starts_with("/etc/default/") || path.contains("makepkg") || path.contains("limine") || path.ends_with(".sh") || path.starts_with("/etc/profile");
    !shell || w.run("bash", &["-n", &f]).ok
}

#[derive(Debug, PartialEq)]
enum Fate {
    Merged(usize),
    Kept(&'static str),
    Left(&'static str),
}

pub(super) fn replace(file: &Path, text: &str) -> std::io::Result<()> {
    let m = file.metadata()?;
    let tmp = file.with_extension("adareva-yeni");
    let _ = std::fs::remove_file(&tmp);
    let mut f = std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&tmp)?;
    let done = f
        .write_all(text.as_bytes())
        .and_then(|_| fchown(&f, Some(m.uid()), Some(m.gid())))
        .and_then(|_| f.set_permissions(std::fs::Permissions::from_mode(m.mode() & 0o7777)))
        .and_then(|_| f.sync_all())
        .and_then(|_| std::fs::rename(&tmp, file));
    if done.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    done
}

fn one(w: &mut Work, file: &Path, new_file: &Path) -> Fate {
    let path = file.to_string_lossy().into_owned();
    let how = kind(&path);
    if how == Kind::Leave {
        return Fate::Left(t!("oturum açmayı etkiler"));
    }
    if how == Kind::Ours {
        return Fate::Kept(t!("bu dosyada hep seninki geçerli"));
    }
    if file.is_symlink() || !file.is_file() {
        return Fate::Left(t!("olağan bir dosya değil"));
    }
    let (Ok(ours), Ok(new)) = (std::fs::read_to_string(file), std::fs::read_to_string(new_file)) else { return Fate::Left(t!("okunamadı")) };
    let (text, both) = if how == Kind::Languages {
        (languages(&ours, &new), 0)
    } else if said(&ours) == said(&new) {
        (new.clone(), 0)
    } else {
        let Some(base) = old_default(w, &path, &new) else { return Fate::Kept(t!("eski sürümü bulunamadı, karşılaştırılamadı")) };
        match merge(&base, &ours, &new) {
            Some(m) => m,
            None => return Fate::Kept(t!("çok büyük")),
        }
    };
    if text == ours {
        return Fate::Merged(both);
    }
    let trial = w.dir.join("deneme.conf");
    let _ = std::fs::remove_file(&trial);
    let written = std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&trial).and_then(|mut f| f.write_all(text.as_bytes()));
    let fine = written.is_ok() && holds(w, &path, &trial, file);
    let _ = std::fs::remove_file(&trial);
    if !fine {
        return Fate::Kept(t!("birleşmiş hâli denetimden geçmedi"));
    }
    if replace(file, &text).is_err() { Fate::Left(t!("yazılamadı")) } else { Fate::Merged(both) }
}

pub fn to_merge(dir: &Path) -> Vec<PathBuf> {
    waiting(dir).into_iter().filter(|p| kind(&p.with_extension("").to_string_lossy()) != Kind::Leave).collect()
}

fn waiting(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut open = vec![dir.to_path_buf()];
    while let Some(d) = open.pop() {
        for e in std::fs::read_dir(&d).into_iter().flatten().flatten() {
            let (path, Ok(kind)) = (e.path(), e.file_type()) else { continue };
            if kind.is_dir() {
                open.push(path);
            } else if path.extension().is_some_and(|x| x == "pacnew") {
                out.push(path);
            }
        }
    }
    out.sort();
    out
}

pub(super) const KEPT: &str = "/var/lib/adareva-bakim/ayar-yedek";

pub fn run(w: &mut Work) -> bool {
    let all = waiting(Path::new("/etc"));
    if all.is_empty() {
        w.did(t!("Birleştirilmeyi bekleyen ayar dosyası yok."));
        return true;
    }
    let kept = Path::new(KEPT).join(w.dir.file_name().unwrap_or_default());
    if std::fs::create_dir_all(&kept).and_then(|_| std::fs::set_permissions(KEPT, std::fs::Permissions::from_mode(0o700))).is_err() {
        w.warn(t!("Ayar dosyaları birleştirilmedi: eskilerini saklayacak yer açılamadı."));
        return false;
    }
    let (mut merged, mut same, mut left) = (Vec::new(), Vec::new(), Vec::new());
    for new_file in &all {
        let file = new_file.with_extension("");
        let name = file.to_string_lossy().into_owned();
        w.say(&name);
        let keep = |p: &Path| -> std::io::Result<()> {
            let to = kept.join(p.strip_prefix("/").unwrap_or(p));
            std::fs::create_dir_all(to.parent().unwrap_or(&kept))?;
            std::fs::copy(p, to).map(|_| ())
        };
        if keep(new_file).is_err() || (file.is_file() && keep(&file).is_err()) {
            left.push(name);
            continue;
        }
        let fate = one(w, &file, new_file);
        w.report(
            "ayar-dosyalari.txt",
            &match &fate {
                Fate::Merged(0) => t!("{}: yenilikler senin ayarlarınla birleşti", name),
                Fate::Merged(n) => t!("{}: birleşti; {} yerde ikisi de değişmişti, seninki kaldı", name, n),
                Fate::Kept(why) => t!("{}: seninki aynen kaldı ({})", name, why),
                Fate::Left(why) => t!("{}: dokunulmadı ({})", name, why),
            },
        );
        match fate {
            Fate::Left(_) => left.push(name),
            done if std::fs::remove_file(new_file).is_ok() => if matches!(done, Fate::Merged(_)) { merged.push(name) } else { same.push(name) },
            _ => left.push(name),
        }
    }
    let mut words = Vec::new();
    if !merged.is_empty() {
        words.push(t!("{} dosyada yenilikler senin ayarlarınla birleşti", merged.len()));
    }
    if !same.is_empty() {
        words.push(t!("{} dosyada seninki aynen kaldı", same.len()));
    }
    if !words.is_empty() {
        w.did(t!("Ayar dosyaları toparlandı: {}. Eski hâlleri {} klasöründe; hangisinde ne olduğu raporda.", listed(&words), kept.display()));
    }
    if !left.is_empty() {
        w.did(t!("Şu ayar dosyalarına dokunulmadı, seninkiler geçerli; bir şey yapman gerekmez: {}.", some_of(&left, 4, t!("dosya"))));
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    const BASE: &str = "# pacman\n[options]\nHoldPkg = pacman\n#Color\nParallelDownloads = 5\n\n[core]\nInclude = /etc/pacman.d/mirrorlist\n";

    #[test]
    fn what_is_new_goes_into_the_users_own() {
        let ours = BASE.replace("#Color", "Color").replace("[core]", "[cachyos-v3]\nInclude = /etc/pacman.d/cachyos-v3-mirrorlist\n\n[core]");
        let new = BASE.replace("ParallelDownloads = 5\n", "ParallelDownloads = 5\nDownloadUser = alpm\n").replace("# pacman\n", "# pacman 7\n");
        let (text, both) = merge(BASE, &ours, &new).unwrap();
        assert_eq!(both, 0);
        assert!(text.starts_with("# pacman 7\n[options]\n") && text.contains("\nColor\nParallelDownloads = 5\nDownloadUser = alpm\n"), "{text}");
        assert!(text.contains("[cachyos-v3]\nInclude = /etc/pacman.d/cachyos-v3-mirrorlist\n\n[core]"));
    }

    #[test]
    fn where_both_changed_a_line_the_users_stays() {
        let ours = BASE.replace("ParallelDownloads = 5", "ParallelDownloads = 10");
        let new = BASE.replace("ParallelDownloads = 5", "ParallelDownloads = 8");
        assert_eq!(merge(BASE, &ours, &new).unwrap(), (ours.clone(), 1));
        assert_eq!(merge(BASE, &ours, &ours).unwrap(), (ours.clone(), 0));
        assert_eq!(merge(BASE, BASE, &new).unwrap(), (new.clone(), 0));
        assert_eq!(merge(BASE, &ours, BASE).unwrap(), (ours, 0));
        assert_eq!(merge("", "", "").unwrap(), (String::new(), 0));
        assert_eq!(merge("a\nb\nc\n", "", "a\nb\nc\nd\n").unwrap().0, "");
        assert_eq!(merge("a\n", "a\nx\n", "y\na\n").unwrap(), ("y\na\nx\n".into(), 0));
        assert_eq!(merge("a\nz\n", "a\nA=1\nz\n", "a\nB=2\nz\n").unwrap(), ("a\nB=2\nA=1\nz\n".into(), 0));
        assert_eq!(merge("a\nz\n", "a\nA=1\nz\n", "a\nA=3\nB=2\nz\n").unwrap(), ("a\nB=2\nA=1\nz\n".into(), 1));
    }

    #[test]
    fn languages_that_were_on_stay_on() {
        let ours = "# liste\ntr_TR.UTF-8 UTF-8\n#de_DE.UTF-8 UTF-8  \nen_US.UTF-8 UTF-8\neski.UTF-8 UTF-8\n";
        let new = "# yeni liste\n#de_DE.UTF-8 UTF-8  \n#en_US.UTF-8 UTF-8  \n#tr_TR.UTF-8 UTF-8  \n#yy_YY.UTF-8 UTF-8  \n";
        assert_eq!(languages(ours, new), "# yeni liste\n#de_DE.UTF-8 UTF-8  \nen_US.UTF-8 UTF-8\ntr_TR.UTF-8 UTF-8\n#yy_YY.UTF-8 UTF-8  \neski.UTF-8 UTF-8\n");
    }

    #[test]
    fn what_one_signs_in_and_starts_by_isnt_touched() {
        for p in ["/etc/pam.d/system-auth", "/etc/sudoers", "/etc/ssh/sshd_config", "/etc/nsswitch.conf"] {
            assert_eq!(kind(p), Kind::Leave, "{p}");
        }
        for p in ["/etc/passwd", "/etc/shadow", "/etc/fstab", "/etc/mkinitcpio.conf", "/etc/default/limine", "/etc/pacman.d/mirrorlist", "/etc/pacman.d/cachyos-v4-mirrorlist"] {
            assert_eq!(kind(p), Kind::Ours, "{p}");
        }
        assert_eq!((kind("/etc/locale.gen"), kind("/etc/pacman.conf"), kind("/etc/limine-snapper-sync.conf")), (Kind::Languages, Kind::Merge, Kind::Merge));
    }

    #[test]
    fn a_package_is_told_from_others_that_begin_alike() {
        assert!(is_of("pacman-7.1.0-2-x86_64.pkg.tar.zst", "pacman"));
        assert!(!is_of("pacman-contrib-1.12-1-x86_64.pkg.tar.zst", "pacman"));
        assert!(!is_of("pacman-7.1.0-2-x86_64.pkg.tar.zst.sig", "pacman"));
        assert!(is_of("glibc-2.42+r3-1.1-x86_64_v3.pkg.tar.zst", "glibc"));
        assert_eq!(said("# a\n\nA=1\n ; b\n"), ["A=1"]);
    }
}
