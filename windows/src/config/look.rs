use super::{Config, IslandCfg};
use crate::settings::edit::{save_keys, toml_string};

pub const LOOK_VERSION: u32 = 1;

pub const ADAREVA_THEME: &str = "adareva";

fn changes(cfg: &Config) -> Vec<(&'static str, &'static str, String)> {
    if cfg.look_version >= LOOK_VERSION {
        return Vec::new();
    }
    let new = IslandCfg::default();
    let mut out = vec![("", "look_version", LOOK_VERSION.to_string()), ("", "theme", toml_string(ADAREVA_THEME))];
    if cfg.island.radius_expanded != new.radius_expanded {
        out.push(("island", "radius_expanded", new.radius_expanded.to_string()));
    }
    if cfg.island.expanded_h < new.expanded_h {
        out.push(("island", "expanded_h", new.expanded_h.to_string()));
    }
    if cfg.island.expanded_w < new.expanded_w {
        out.push(("island", "expanded_w", new.expanded_w.to_string()));
    }
    if cfg.island.opacity.is_some() {
        out.push(("island", "opacity", "100".into()));
    }
    out
}

pub fn adopt() {
    let text = std::fs::read_to_string(super::config_path()).unwrap_or_default();
    let Ok(cfg) = super::parse(&text) else { return };
    for (table, key, value) in changes(&cfg) {
        if let Err(e) = save_keys(table, &[(key, &value)]) {
            crate::log::debug(&format!("the new look wasn't saved: {e:?}"));
            return;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::parse;
    use crate::settings::edit::set_value;

    fn given(text: &str) -> String {
        changes(&parse(text).unwrap()).iter().fold(text.to_string(), |t, (table, key, v)| set_value(&t, table, key, v))
    }

    #[test]
    fn an_older_config_gets_the_look_once_and_keeps_the_rest() {
        let old = "theme = \"ocean\"\n[island]\nradius_expanded = 28.0\nexpanded_w = 560.0\nopacity = 60\ncollapse_delay_ms = 500\n";
        let new = given(old);
        let c = parse(&new).unwrap();
        assert_eq!((c.theme.as_str(), c.look_version), (ADAREVA_THEME, LOOK_VERSION));
        assert_eq!((c.island.radius_expanded, c.island.opacity), (IslandCfg::default().radius_expanded, Some(100.0)));
        assert_eq!(c.island.expanded_w, IslandCfg::default().expanded_w, "560 before");
        assert_eq!(c.island.collapse_delay_ms, 500, "the rest stays");
        assert!(c.active_theme().tint == parse("").unwrap().active_theme().tint);
        let picked = set_value(&new, "", "theme", "\"ocean\"");
        assert_eq!(given(&picked), picked);
        assert_eq!(parse(&given("")).unwrap().theme, ADAREVA_THEME);
    }
}
