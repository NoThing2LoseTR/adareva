use crate::t;

const PAGE: &str = include_str!("panel.html");

pub const FONTS: &[(&str, &[u8])] = &[
    ("saira-latin-400.woff2", include_bytes!("fonts/saira-latin-400.woff2")),
    ("saira-latin-500.woff2", include_bytes!("fonts/saira-latin-500.woff2")),
    ("saira-latin-600.woff2", include_bytes!("fonts/saira-latin-600.woff2")),
    ("saira-latin-ext-400.woff2", include_bytes!("fonts/saira-latin-ext-400.woff2")),
    ("saira-latin-ext-500.woff2", include_bytes!("fonts/saira-latin-ext-500.woff2")),
    ("saira-latin-ext-600.woff2", include_bytes!("fonts/saira-latin-ext-600.woff2")),
    ("saira-condensed-latin-500.woff2", include_bytes!("fonts/saira-condensed-latin-500.woff2")),
    ("saira-condensed-latin-600.woff2", include_bytes!("fonts/saira-condensed-latin-600.woff2")),
    ("saira-condensed-latin-700.woff2", include_bytes!("fonts/saira-condensed-latin-700.woff2")),
    ("saira-condensed-latin-ext-500.woff2", include_bytes!("fonts/saira-condensed-latin-ext-500.woff2")),
    ("saira-condensed-latin-ext-600.woff2", include_bytes!("fonts/saira-condensed-latin-ext-600.woff2")),
    ("saira-condensed-latin-ext-700.woff2", include_bytes!("fonts/saira-condensed-latin-ext-700.woff2")),
    ("inter-latin-400.woff2", include_bytes!("fonts/inter-latin-400.woff2")),
    ("inter-latin-600.woff2", include_bytes!("fonts/inter-latin-600.woff2")),
    ("inter-latin-700.woff2", include_bytes!("fonts/inter-latin-700.woff2")),
    ("inter-latin-800.woff2", include_bytes!("fonts/inter-latin-800.woff2")),
    ("inter-latin-ext-400.woff2", include_bytes!("fonts/inter-latin-ext-400.woff2")),
    ("inter-latin-ext-600.woff2", include_bytes!("fonts/inter-latin-ext-600.woff2")),
    ("inter-latin-ext-700.woff2", include_bytes!("fonts/inter-latin-ext-700.woff2")),
    ("inter-latin-ext-800.woff2", include_bytes!("fonts/inter-latin-ext-800.woff2")),
];
pub const FONT_LICENCE: &str = include_str!("fonts/OFL.txt");

const LATIN: &str = "U+0000-00FF,U+0131,U+0152-0153,U+02BB-02BC,U+02C6,U+02DA,U+02DC,U+0304,U+0308,U+0329,U+2000-206F,U+20AC,U+2122,U+2191,U+2193,U+2212,U+2215,U+FEFF,U+FFFD";
const LATIN_EXT: &str = "U+0100-02BA,U+02BD-02C5,U+02C7-02CC,U+02CE-02D7,U+02DD-02FF,U+0304,U+0308,U+0329,U+1D00-1DBF,U+1E00-1E9F,U+1EF2-1EFF,U+2020,U+20A0-20AB,U+20AD-20C0,U+2113,U+2C60-2C7F,U+A720-A7FF";

fn font_faces() -> String {
    let mut css = String::new();
    for (name, _) in FONTS {
        let family = if name.starts_with("saira-condensed") {
            "Saira Condensed"
        } else if name.starts_with("inter") {
            "Inter"
        } else {
            "Saira"
        };
        let weight = &name[name.len() - 9..name.len() - 6];
        let range = if name.contains("-ext-") { LATIN_EXT } else { LATIN };
        css.push_str(&format!("@font-face{{font-family:'{family}';font-style:normal;font-weight:{weight};font-display:swap;src:url(/fonts/{name}) format('woff2');unicode-range:{range}}}\n"));
    }
    css
}

const SWAPS: &[(&str, &str)] = &[
    (
        "<link rel=\"preconnect\" href=\"https://fonts.googleapis.com\">\n<link rel=\"preconnect\" href=\"https://fonts.gstatic.com\" crossorigin>\n<link href=\"https://fonts.googleapis.com/css2?family=Inter:wght@400;600;700;800&family=Saira+Condensed:wght@500;600;700&family=Saira:wght@400;500;600&display=swap\" rel=\"stylesheet\">",
        "<link rel=\"manifest\" href=\"/manifest.webmanifest\" crossorigin=\"use-credentials\">\n<meta name=\"theme-color\" content=\"#03051a\">\n<meta name=\"mobile-web-app-capable\" content=\"yes\">\n<meta name=\"apple-mobile-web-app-capable\" content=\"yes\">\n<meta name=\"apple-mobile-web-app-status-bar-style\" content=\"black-translucent\">\n<meta name=\"apple-mobile-web-app-title\" content=\"Adareva\">\n<link rel=\"apple-touch-icon\" href=\"/icon.png\">\n<style>/*FONTS*/#cap{display:none!important}\n/*OLD*/</style>\n<script>/*NFG*/</script>",
    ),
    ("const SRC = Q.get('src');", "const SRC = Q.get('src') || '/sensors.json';"),
    (
        "</body>",
        "<script>/*PHONE*/</script>\n</body>",
    ),
];

const OLD_BROWSERS: &str = ".aura,.val,.spark{top:0;right:0;bottom:0;left:0}
.nfg header>:not(:last-child){margin-right:10px}
.nfg .chips>:not(:last-child){margin-right:6px}
.nfg .chip>b{margin-left:6px}.nfg .chip>.dot,.nfg .chip>.ldot{margin-right:6px}
.nfg .pan h2>small,.nfg .blk h2>small{margin-left:10px}
.nfg .led::before{margin-right:6px}
.nfg .lg>i{margin-right:6px}.nfg .lg>i+i{margin-left:16px}
.nfg .mini>b{margin-top:3px}
.nfg .card>:not(:last-child){margin-bottom:7px}
.nfg .vleds>:not(:last-child){margin-bottom:4px}
.nfg .pw>:not(:last-child){margin-bottom:2px}
.nfg .tc>:not(:last-child),.nfg .fan>:not(:last-child){margin-bottom:3px}
.nfg .pw .r2 .stack{margin-left:14px}
.nfg .tc>h3:not(:last-child){margin-bottom:4px}
.nfg .fan .fr>*+*{margin-left:5px}";

const FLEX_GAP_CHECK: &str = "
(function () {
  var d = document.createElement('div');
  d.style.cssText = 'display:flex;flex-direction:column;row-gap:1px;position:absolute;visibility:hidden';
  d.appendChild(document.createElement('div'));
  d.appendChild(document.createElement('div'));
  document.documentElement.appendChild(d);
  var gap = d.scrollHeight === 1;
  d.parentNode.removeChild(d);
  if (!gap) document.documentElement.className += ' nfg';
})();
";

const HEADING: &str = "<h1>Bilgisayar</h1>";

const ON_A_PHONE: &str = include_str!("phone.js");

pub const ICON: &[u8] = include_bytes!("icon.png");

fn pc_name() -> String {
    let name = std::fs::read_to_string("/proc/sys/kernel/hostname").unwrap_or_default();
    match name.trim() {
        "" | "(none)" => "PC".into(),
        n => n.into(),
    }
}

const IN_TURKISH: &str = "<html lang=\"tr\">";

pub fn page() -> String {
    let mut p = PAGE.to_string();
    if !crate::dil::turkish() {
        p = p.replacen(IN_TURKISH, "<html lang=\"en\">", 1);
    }
    for (from, to) in SWAPS {
        p = p.replacen(from, to, 1);
    }
    p = p.replacen(HEADING, &format!("<h1>{}</h1>", crate::escape(&pc_name())), 1).replace(WHEA, &format!("{} <b", t!("Hata")));
    p.replacen("/*FONTS*/", &font_faces(), 1).replacen("/*OLD*/", OLD_BROWSERS, 1).replacen("/*NFG*/", FLEX_GAP_CHECK, 1).replacen("/*PHONE*/", &ON_A_PHONE.replacen("ADAREVA_VERSION", env!("ADAREVA_VERSION"), 1), 1)
}

const WHEA: &str = "WHEA <b";

pub fn manifest() -> String {
    serde_json::json!({
        "name": "Adareva",
        "short_name": "Adareva",
        "start_url": "/",
        "display": "fullscreen",
        "orientation": "any",
        "background_color": "#05060c",
        "theme_color": "#05060c",
        "icons": [{"src": "/icon.png", "sizes": "180x180", "type": "image/png"}],
    })
    .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_heading_is_this_pcs_own_name() {
        assert_eq!(PAGE.matches(HEADING).count(), 1, "the panel changed: {HEADING}");
        assert_eq!(PAGE.matches(IN_TURKISH).count(), 1, "the panel changed: {IN_TURKISH}");
        assert!(PAGE.contains(WHEA), "the panel changed: {WHEA}");
        for (from, _) in SWAPS {
            assert_eq!(PAGE.matches(from).count(), 1, "the panel changed: {from}");
        }
        assert!(page().contains(&format!("<h1>{}</h1>", crate::escape(&pc_name()))));
    }
}
