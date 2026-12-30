use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde_json::Value;

use crate::{ada, anahtar, kwin};

const NAME: &str = "adareva-tasima";

const TOGETHER: Duration = Duration::from_secs(10);

fn script(port: u16, key: &str) -> String {
    format!(
        r#"import QtQuick
import org.kde.kwin

Item {{
    id: kok
    property int olmadi: 0
    function soyle(tasinan) {{
        if (olmadi >= 10) {{
            return;
        }}
        const x = new XMLHttpRequest();
        x.open("POST", "http://127.0.0.1:{port}/api/ada/tasima");
        x.setRequestHeader("X-Adareva", "{key}");
        x.setRequestHeader("Content-Type", "application/json");
        x.onreadystatechange = () => {{
            if (kok && x.readyState === XMLHttpRequest.DONE) {{
                kok.olmadi = x.status === 200 ? 0 : kok.olmadi + 1;
            }}
        }};
        x.send(JSON.stringify({{tasinan: tasinan}}));
    }}
    // Betik kaldırılınca bağları pencerelerde kalır, kendisi boşalır.
    function dinle(w) {{
        w.interactiveMoveResizeStarted.connect(() => {{
            if (kok && w.move) {{
                kok.soyle(true);
            }}
        }});
        w.interactiveMoveResizeFinished.connect(() => {{
            if (kok) {{
                kok.soyle(false);
            }}
        }});
    }}
    Component.onCompleted: {{
        const hepsi = Workspace.windows;
        for (let i = 0; i < hepsi.length; i++) {{
            dinle(hepsi[i]);
        }}
        Workspace.windowAdded.connect(dinle);
    }}
}}
"#
    )
}

pub fn watch(fresh: bool) {
    static LAST: Mutex<Option<Instant>> = Mutex::new(None);
    let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
    if last.is_some_and(|l| !fresh || l.elapsed() < TOGETHER) {
        return;
    }
    *last = Some(Instant::now());
    drop(last);
    std::thread::spawn(|| kwin::load(NAME, &script(anahtar::doors()?.0, anahtar::ours())));
}

pub fn say(said: &Value) {
    if let Some(carried) = said["tasinan"].as_bool() {
        ada::post_carried(carried);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_script_is_whole() {
        let s = script(8642, "ab");
        assert_eq!(s.matches('{').count(), s.matches('}').count());
        assert!(s.contains("127.0.0.1:8642/api/ada/tasima") && s.contains(r#""X-Adareva", "ab""#) && !s.contains("{{"), "{s}");
    }
}
