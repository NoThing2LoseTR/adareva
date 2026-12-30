use std::collections::HashMap;

use super::calc::{AppRow, Moved, ProcId, adapter, match_score};
use crate::i18n::{tr, trf};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Kind {
    App,
    #[default]
    Background,
    Windows,
}

impl Kind {
    pub const ALL: [Kind; 3] = [Kind::App, Kind::Background, Kind::Windows];

    pub fn name(self) -> &'static str {
        tr(match self {
            Kind::App => k!("Open apps"),
            Kind::Background => k!("Running in the background"),
            Kind::Windows => k!("Windows' own"),
        })
    }
}

const CLOSED: [&str; 8] = ["system", "registry", "secure system", "lsaiso.exe", "ngciso.exe", "memcompression", "memory compression", "vmmem"];

pub fn kind_of(key: &str, path: Option<&str>, has_window: bool, windows: &str) -> Kind {
    if has_window {
        return Kind::App;
    }
    let own = path.map(str::to_lowercase).is_some_and(|p| p.strip_prefix(windows).is_some_and(|rest| rest.starts_with('\\')));
    if own || CLOSED.contains(&key) { Kind::Windows } else { Kind::Background }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Role {
    Main,
    Tabs,
    Extensions,
    Graphics,
    Helpers,
}

impl Role {
    pub fn name(self) -> &'static str {
        tr(match self {
            Role::Main => k!("The app itself"),
            Role::Tabs => k!("Pages"),
            Role::Extensions => k!("Extensions"),
            Role::Graphics => k!("Graphics helper"),
            Role::Helpers => k!("Helpers"),
        })
    }
}

pub fn role_of(command: &str) -> Option<Role> {
    let mut words = command.split_whitespace();
    if words.clone().any(|w| w == "-contentproc") {
        return Some(match words.next_back()? {
            "tab" => Role::Tabs,
            "gpu" => Role::Graphics,
            _ => Role::Helpers,
        });
    }
    let kind = words.clone().find_map(|w| w.trim_matches('"').strip_prefix("--type="))?;
    Some(match kind {
        "renderer" if words.any(|w| w == "--extension-process") => Role::Extensions,
        "renderer" => Role::Tabs,
        "gpu-process" => Role::Graphics,
        _ => Role::Helpers,
    })
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Use {
    pub cpu: f32,
    pub mem: u64,
    pub gpu: Option<f32>,
    pub disk: Option<u64>,
}

impl Use {
    pub fn of(row: &AppRow) -> Use {
        Use { cpu: row.cpu, mem: row.mem, gpu: row.gpu, disk: row.disk.map(Moved::all) }
    }

    pub fn sum(all: impl Iterator<Item = Use>) -> Use {
        let add = |a: Option<u64>, b: Option<u64>| if a.is_none() { b } else { Some(a? + b.unwrap_or(0)) };
        all.fold(Use::default(), |t, u| Use {
            cpu: (t.cpu + u.cpu).min(100.0),
            mem: t.mem + u.mem,
            gpu: if t.gpu.is_none() { u.gpu } else { t.gpu.map(|g| (g + u.gpu.unwrap_or(0.0)).min(100.0)) },
            disk: add(t.disk, u.disk),
        })
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Part {
    pub name: String,
    pub count: usize,
    pub uses: Use,
}

pub fn parts(procs: &[(ProcId, Option<Role>, Use)]) -> Vec<Part> {
    let mut out: Vec<Part> = if procs.iter().any(|(_, r, _)| r.is_some()) {
        let mut by: HashMap<Role, Vec<Use>> = HashMap::new();
        for (_, role, u) in procs {
            by.entry(role.unwrap_or(Role::Main)).or_default().push(*u);
        }
        by.into_iter().map(|(r, all)| Part { name: r.name().into(), count: all.len(), uses: Use::sum(all.into_iter()) }).collect()
    } else {
        procs.iter().map(|(id, _, u)| Part { name: trf("Process {}", &[&id.pid]), count: 1, uses: *u }).collect()
    };
    out.sort_by(|a, b| b.uses.mem.cmp(&a.uses.mem).then_with(|| a.name.cmp(&b.name)));
    out
}

type Engine<'a> = (Option<(u32, u32)>, &'a str);

pub fn engines_by_process(instances: &[(String, f64)], keep: impl Fn(Option<u32>) -> bool) -> HashMap<u32, Vec<(Engine<'_>, f64)>> {
    let mut out: HashMap<u32, Vec<(Engine, f64)>> = HashMap::new();
    for (name, v) in instances {
        let Some(pid) = name.strip_prefix("pid_").and_then(|r| r.split('_').next()?.parse().ok()) else { continue };
        let card = adapter(name);
        if !v.is_finite() || *v <= 0.0 || !keep(card.map(|(_, low)| low)) {
            continue;
        }
        let engine = name.split_once("_phys_").map_or(name.as_str(), |(_, tail)| tail);
        out.entry(pid).or_default().push(((card, engine), *v));
    }
    out
}

pub fn gpu_of(procs: &[ProcId], engines: &HashMap<u32, Vec<(Engine<'_>, f64)>>) -> f32 {
    let mut sum: HashMap<Engine, f64> = HashMap::new();
    for (engine, v) in procs.iter().filter_map(|p| engines.get(&p.pid)).flatten() {
        *sum.entry(*engine).or_default() += v;
    }
    sum.into_values().fold(0.0, f64::max).min(100.0) as f32
}

pub fn disk_of(procs: &[ProcId], before: &HashMap<ProcId, Moved>, now: &HashMap<ProcId, Moved>, secs: f64) -> Option<Moved> {
    let mut known = false;
    let mut moved = Moved::default();
    for id in procs {
        let Some(n) = now.get(id) else { continue };
        known = true;
        if let Some(b) = before.get(id) {
            moved.read += n.read.saturating_sub(b.read);
            moved.wrote += n.wrote.saturating_sub(b.wrote);
        }
    }
    let rate = |v: u64| (v as f64 / secs.max(0.001)) as u64;
    known.then(|| Moved { read: rate(moved.read), wrote: rate(moved.wrote) })
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Column {
    Name,
    #[default]
    Cpu,
    Memory,
    Gpu,
    Disk,
    Read,
    Written,
}

pub fn arrange(rows: &[AppRow], kind: Kind, typed: &str, by: Column, still: Option<&[String]>) -> Vec<usize> {
    let typed = typed.trim();
    let mut out: Vec<usize> = (0..rows.len())
        .filter(|i| rows[*i].kind == kind)
        .filter(|i| typed.is_empty() || match_score(&rows[*i].display, typed).or(match_score(&rows[*i].key, typed)).is_some())
        .collect();
    let name = |r: &AppRow| crate::i18n::fold(&r.display);
    out.sort_by(|a, b| {
        let (a, b) = (&rows[*a], &rows[*b]);
        let first = match by {
            Column::Name => std::cmp::Ordering::Equal,
            Column::Cpu => b.cpu.total_cmp(&a.cpu),
            Column::Memory => b.mem.cmp(&a.mem),
            Column::Gpu => b.gpu.unwrap_or(0.0).total_cmp(&a.gpu.unwrap_or(0.0)),
            Column::Disk | Column::Read | Column::Written => b.disk.map(Moved::all).cmp(&a.disk.map(Moved::all)),
        };
        let then = if by == Column::Name { std::cmp::Ordering::Equal } else { b.mem.cmp(&a.mem) };
        first.then(then).then_with(|| name(a).cmp(&name(b))).then_with(|| a.key.cmp(&b.key))
    });
    if let Some(still) = still {
        let place: HashMap<&str, usize> = still.iter().enumerate().map(|(i, k)| (k.as_str(), i)).collect();
        out.sort_by_key(|i| place.get(rows[*i].key.as_str()).copied().unwrap_or(usize::MAX));
    }
    out
}

pub fn heat(part: f32) -> f32 {
    if part.is_nan() || part < 0.01 { 0.0 } else { (0.16 + 0.84 * part.min(1.0).sqrt()).min(1.0) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id(pid: u32) -> ProcId {
        ProcId { pid, create_time: 1 }
    }

    fn row(key: &str, kind: Kind, cpu: f32, mem: u64) -> AppRow {
        AppRow { key: key.into(), display: key.into(), kind, cpu, mem, ..AppRow::default() }
    }

    #[test]
    fn an_app_has_a_window_and_windows_own_lies_in_its_folder() {
        let kind = |key, path, window| kind_of(key, path, window, "c:\\windows");
        assert_eq!(kind("game.exe", Some("D:\\Games\\game.exe"), true), Kind::App);
        assert_eq!(kind("sync.exe", Some("C:\\Program Files\\sync.exe"), false), Kind::Background);
        assert_eq!(kind("svchost.exe", Some("C:\\Windows\\System32\\svchost.exe"), false), Kind::Windows);
        assert_eq!(kind("explorer.exe", Some("C:\\WINDOWS\\explorer.exe"), true), Kind::App, "a folder is open");
        assert_eq!(kind("tool.exe", Some("C:\\WindowsTools\\tool.exe"), false), Kind::Background, "another folder that begins alike");
        assert_eq!(kind("guard.exe", None, false), Kind::Background);
        assert_eq!(kind("registry", None, false), Kind::Windows);
    }

    #[test]
    fn a_browsers_processes_say_what_they_are_for() {
        let c = |rest: &str| role_of(&format!("\"C:\\Program Files\\B\\b.exe\" {rest}"));
        assert_eq!(c("--type=renderer --lang=tr"), Some(Role::Tabs));
        assert_eq!(c("--type=renderer --extension-process --lang=tr"), Some(Role::Extensions));
        assert_eq!(c("--type=gpu-process"), Some(Role::Graphics));
        assert_eq!(c("--type=utility --utility-sub-type=audio.mojom.AudioService"), Some(Role::Helpers));
        assert_eq!(c("-contentproc -childID 4 -isForBrowser {x} 8120 tab"), Some(Role::Tabs));
        assert_eq!(c("-contentproc -parentBuildID 2 8120 gpu"), Some(Role::Graphics));
        assert_eq!(c("-contentproc -parentBuildID 2 8120 socket"), Some(Role::Helpers));
        assert_eq!((c(""), c("https://example.org/?--type")), (None, None));
    }

    #[test]
    fn an_apps_processes_stand_together_by_what_they_are_for() {
        let u = |cpu, mem| Use { cpu, mem, gpu: Some(1.0), disk: Some(10) };
        let all = [(id(1), None, u(1.0, 50)), (id(2), Some(Role::Tabs), u(2.0, 100)), (id(3), Some(Role::Tabs), u(3.0, 100)), (id(4), Some(Role::Graphics), u(0.5, 70))];
        let got: Vec<(String, usize, u64)> = parts(&all).into_iter().map(|p| (p.name, p.count, p.uses.mem)).collect();
        assert_eq!(got, [("Pages".into(), 2, 200), ("Graphics helper".into(), 1, 70), ("The app itself".into(), 1, 50)]);
        let plain = parts(&[(id(7), None, u(0.0, 1)), (id(8), None, u(0.0, 2))]);
        assert_eq!(plain.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(), ["Process 8", "Process 7"]);
    }

    #[test]
    fn an_app_takes_what_its_busiest_engine_gives_it() {
        let inst = [
            ("pid_10_luid_0x0_0x1_phys_0_eng_0_engtype_3D".to_string(), 20.0),
            ("pid_11_luid_0x0_0x1_phys_0_eng_0_engtype_3D".to_string(), 15.0),
            ("pid_11_luid_0x0_0x1_phys_0_eng_5_engtype_VideoDecode".to_string(), 30.0),
            ("pid_12_luid_0x0_0x9_phys_0_eng_0_engtype_Compute".to_string(), 90.0),
            ("pid_10_luid_0x0_0x1_phys_0_eng_1_engtype_Copy".to_string(), f64::NAN),
        ];
        let by = engines_by_process(&inst, |low| low != Some(0x9));
        assert_eq!(gpu_of(&[id(10), id(11)], &by), 35.0, "3D of both together");
        assert_eq!(gpu_of(&[id(11)], &by), 30.0);
        assert_eq!(gpu_of(&[id(12)], &by), 0.0, "the NPU isn't the graphics card");
        assert_eq!(gpu_of(&[id(1)], &by), 0.0, "pid 1 isn't pid 10");
    }

    #[test]
    fn a_rate_needs_a_reading_before() {
        let m = |read, wrote| Moved { read, wrote };
        let before = HashMap::from([(id(1), m(1000, 0)), (id(2), m(400, 100))]);
        let now = HashMap::from([(id(1), m(2600, 300)), (id(2), m(400, 200)), (id(3), m(9000, 0))]);
        assert_eq!(disk_of(&[id(1), id(2)], &before, &now, 2.0), Some(Moved { read: 800, wrote: 200 }));
        assert_eq!(disk_of(&[id(3)], &before, &now, 2.0), Some(Moved::default()), "it has only just begun");
        assert_eq!(disk_of(&[id(9)], &before, &now, 2.0), None, "Windows doesn't say");
    }

    #[test]
    fn a_groups_sum_leaves_out_what_nobody_knows() {
        let u = |gpu, disk| Use { cpu: 60.0, mem: 5, gpu, disk };
        assert_eq!(Use::sum([u(None, None), u(Some(2.0), Some(7))].into_iter()), Use { cpu: 100.0, mem: 10, gpu: Some(2.0), disk: Some(7) });
        assert_eq!(Use::sum([u(Some(2.0), Some(7)), u(None, None)].into_iter()), Use { cpu: 100.0, mem: 10, gpu: Some(2.0), disk: Some(7) });
        assert_eq!(Use::sum(std::iter::empty()), Use::default());
    }

    #[test]
    fn rows_stand_still_while_the_pointer_is_over_them() {
        let mut rows = vec![row("a", Kind::App, 5.0, 1), row("b", Kind::App, 9.0, 1), row("w", Kind::Windows, 99.0, 1)];
        let keys = |rows: &[AppRow], order: &[usize]| order.iter().map(|i| rows[*i].key.clone()).collect::<Vec<_>>();
        let order = arrange(&rows, Kind::App, "", Column::Cpu, None);
        assert_eq!(keys(&rows, &order), ["b", "a"]);
        let still = keys(&rows, &order);
        (rows[0].cpu, rows[1].cpu) = (80.0, 0.0);
        rows.insert(0, row("new", Kind::App, 50.0, 1));
        assert_eq!(keys(&rows, &arrange(&rows, Kind::App, "", Column::Cpu, Some(&still))), ["b", "a", "new"]);
        assert_eq!(keys(&rows, &arrange(&rows, Kind::App, "", Column::Cpu, None)), ["a", "new", "b"]);
    }

    #[test]
    fn a_search_finds_by_name_or_file_and_names_sort_as_people_read_them() {
        let mut rows = vec![row("zen.exe", Kind::App, 0.0, 9), row("code.exe", Kind::App, 0.0, 1), row("b.exe", Kind::App, 0.0, 5)];
        (rows[0].display, rows[1].display, rows[2].display) = ("çizim".into(), "Ada".into(), "Bul".into());
        let names = |typed: &str| arrange(&rows, Kind::App, typed, Column::Name, None).iter().map(|i| rows[*i].display.clone()).collect::<Vec<_>>();
        assert_eq!(names(""), ["Ada", "Bul", "çizim"]);
        assert_eq!(names("zen"), ["çizim"]);
        assert_eq!(names("  ").len(), 3);
    }

    #[test]
    fn a_cell_is_tinted_from_a_hundredth_on() {
        assert_eq!((heat(0.0), heat(0.009), heat(f32::NAN)), (0.0, 0.0, 0.0));
        assert!(heat(0.01) > 0.2 && heat(0.2) < heat(0.6) && heat(7.0) == 1.0);
    }
}
