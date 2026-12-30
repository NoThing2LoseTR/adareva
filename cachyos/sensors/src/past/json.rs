use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use super::chart::{Span, What};
use super::frame::{AppUse, Before, Frame, NONE};
use super::watch;
use crate::api::param;

fn measured(v: u8) -> Value {
    if v == NONE { Value::Null } else { json!(v) }
}

fn column(f: &Frame) -> Value {
    let mut all = vec![measured(f.cpu), measured(f.cpu_top), measured(f.mem), measured(f.gpu), measured(f.gpu_top), measured(f.cpu_temp), measured(f.gpu_temp), json!(f.disk), json!(f.down), json!(f.up), json!(f.wrote)];
    if let Some(a) = f.apps.first() {
        all.extend([json!(a.cpu), json!(a.mem)]);
    }
    Value::Array(all)
}

fn columns(all: &[Option<Frame>]) -> Value {
    all.iter().map(|c| c.as_ref().map_or(Value::Null, column)).collect()
}

fn pair(s: Span) -> Value {
    json!([s.from, s.to])
}

fn span(query: &str) -> Option<Span> {
    let of = |key: &str| param(query, key)?.parse::<i64>().ok();
    let (from, to) = (of("bas")?, of("son")?);
    (from < to && (0..1 << 36).contains(&from) && to - from <= 100 * 366 * super::chart::DAY).then_some(Span { from, to })
}

pub fn seen(query: &str) -> Value {
    let s = watch::see(span(query), param(query, "uygulama").filter(|a| !a.is_empty()));
    let why = |b: Before| match b {
        Before::Slept => "uyku",
        Before::Off => "kapali",
        Before::Going | Before::Unknown => "",
    };
    let what = |w: What| match w {
        What::Cpu => "islemci",
        What::Gpu => "ekran",
        What::Memory => "bellek",
        What::CpuHeat => "islemci-isi",
        What::GpuHeat => "ekran-isi",
    };
    json!({
        "acik": watch::is_on(), "aralik": pair(s.span), "ilk": s.first, "boyut": s.size, "hepsi": [s.all.0, s.all.1],
        "sutunlar": columns(&s.drawn.cols),
        "kendi": s.own.as_ref().map(|(name, cols)| json!({"ad": name, "sutunlar": columns(cols)})),
        "bosluklar": s.drawn.gaps.iter().map(|g| json!({"aralik": pair(g.span), "neden": why(g.why)})).collect::<Vec<_>>(),
        "anlar": s.drawn.moments.iter().zip(&s.names).map(|(m, app)| json!({"ne": what(m.what), "aralik": pair(m.span), "en": m.most, "ad": app})).collect::<Vec<_>>(),
        "alanlar": s.takers.iter().map(|t| json!({"ad": t.name, "simge": t.icon, "sure": t.took.seen, "islemci": t.took.cpu, "ekran": t.took.gpu, "bellek": t.took.mem, "disk": t.took.disk, "okunan": t.took.read(), "yazilan": t.took.wrote, "ayrisiz": t.took.untold})).collect::<Vec<_>>(),
    })
}

pub fn then(query: &str) -> Option<Value> {
    let t = watch::see_then(span(query)?);
    let app = |name: &str, icon: &str, a: &AppUse| json!({"ad": name, "simge": icon, "islemci": a.cpu, "bellek": a.mem, "ekran": measured(a.gpu), "disk": a.disk, "yazilan": a.wrote});
    Some(json!({"aralik": pair(t.span), "bellek": t.memory, "kare": t.frame.as_ref().map(column), "uygulamalar": t.apps.iter().map(|b| app(&b.name, &b.icon, &b.took)).collect::<Vec<_>>()}))
}

pub fn cleared() -> Value {
    json!({"tamam": watch::clear()})
}

static WINDOW: Mutex<(u64, Option<Instant>)> = Mutex::new((0, None));
const OPEN: Duration = Duration::from_secs(3);

pub fn window(ask: bool) -> Value {
    let mut w = WINDOW.lock().unwrap_or_else(|e| e.into_inner());
    if ask {
        w.0 += 1;
        return json!({"acik": w.1.is_some_and(|at| at.elapsed() < OPEN)});
    }
    w.1 = Some(Instant::now());
    json!({"one": w.0, "acik": watch::is_on(), "dil": crate::dil::code()})
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_question_without_sense_isnt_answered() {
        assert_eq!(span("bas=100&son=200"), Some(Span { from: 100, to: 200 }));
        for q in ["", "bas=100", "bas=200&son=100", "bas=-5&son=100", "bas=1&son=99999999999", "bas=x&son=9"] {
            assert_eq!(span(q), None, "{q}");
        }
        assert!(then("son=1").is_none());
    }

    #[test]
    fn only_a_window_that_is_there_comes_to_the_front() {
        assert_eq!(window(true)["acik"], false);
        let one = window(false)["one"].as_u64().unwrap();
        assert_eq!(window(true)["acik"], true);
        assert_eq!(window(false)["one"], one + 1);
    }
}
