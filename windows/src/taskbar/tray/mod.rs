pub mod click;
pub mod held;
pub mod host;
pub mod parse;
pub mod settings;
pub mod store;

pub fn wide_handle(v: u32) -> isize {
    v as i32 as isize
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Sign {
    Replaced,
    Privacy,
}

const FAMILY: u128 = 0x9c5b_7db6_1ce4_c182_4229_23e3;
const MIC: u32 = 0x7820_ae82;
const LOCATION: u32 = 0x7820_ae77;

pub const MIC_SETTINGS: &str = "ms-settings:sound-defaultinputproperties";

pub fn is_mic_sign(id: parse::TrayId) -> bool {
    matches!(id, parse::TrayId::Guid(g) if g >> 32 == FAMILY && g as u32 == MIC)
}

pub fn sign_page(id: parse::TrayId) -> Option<&'static str> {
    (windows_sign(id) == Some(Sign::Privacy)).then(|| if is_mic_sign(id) { MIC_SETTINGS } else { "ms-settings:privacy-location" })
}

pub fn windows_sign(id: parse::TrayId) -> Option<Sign> {
    let parse::TrayId::Guid(g) = id else { return None };
    if g >> 32 != FAMILY {
        return None;
    }
    match g as u32 {
        0x7820_ae73 | 0x7820_ae74 | 0x7820_ae75 | 0x7820_ae83 => Some(Sign::Replaced),
        LOCATION | MIC => Some(Sign::Privacy),
        _ => None,
    }
}

pub fn order_key<I>(icon: &store::TrayIcon<I>) -> String {
    match icon.id {
        parse::TrayId::Guid(g) => format!("{{{g:032x}}}"),
        parse::TrayId::Window(..) => format!("{}|{}", icon.exe.to_lowercase(), icon.uid),
    }
}

pub fn in_order<I>(icons: Vec<store::TrayIcon<I>>, order: &[String]) -> Vec<store::TrayIcon<I>> {
    let mut keyed: Vec<(usize, store::TrayIcon<I>)> = icons.into_iter().map(|i| (order.iter().position(|k| *k == order_key(&i)).unwrap_or(usize::MAX), i)).collect();
    keyed.sort_by_key(|(at, _)| *at);
    keyed.into_iter().map(|(_, i)| i).collect()
}

pub fn split_icons<I: Clone>(icons: &[store::TrayIcon<I>], promoted: impl Fn(&store::TrayIcon<I>) -> bool) -> (Vec<store::TrayIcon<I>>, Vec<store::TrayIcon<I>>) {
    let visible = icons.iter().filter(|t| !t.hidden && windows_sign(t.id) != Some(Sign::Replaced));
    let (shown, more): (Vec<_>, Vec<_>) = visible.cloned().partition(|t| windows_sign(t.id) == Some(Sign::Privacy) || promoted(t));
    (shown, more)
}

#[cfg(test)]
mod tests {
    use super::parse::TrayId;
    use super::store::TrayIcon;
    use super::*;

    fn icon(uid: u32, hidden: bool) -> TrayIcon<u8> {
        TrayIcon { id: TrayId::Window(1, uid), hwnd: 1, uid, callback: 0, icon: None, tip: String::new(), hidden, version: 0, exe: String::new() }
    }

    #[test]
    fn an_icon_is_known_by_its_guid_or_its_program_and_number() {
        let by_app = TrayIcon { exe: "C:\\Apps\\Chat.EXE".into(), ..icon(7, false) };
        assert_eq!(order_key(&by_app), "c:\\apps\\chat.exe|7");
        assert_eq!(order_key(&TrayIcon { id: TrayId::Window(99, 7), ..by_app.clone() }), order_key(&by_app));
        let by_guid = TrayIcon { id: TrayId::Guid(0xAB), ..by_app };
        assert_eq!(order_key(&by_guid), "{000000000000000000000000000000ab}");
    }

    #[test]
    fn icons_keep_the_order_they_were_dragged_into_and_new_ones_come_last() {
        let named = |uid: u32| TrayIcon { exe: format!("{uid}.exe"), ..icon(uid, false) };
        let icons = vec![named(1), named(2), named(3), named(4)];
        let order = ["3.exe|3".to_string(), "gone.exe|9".into(), "1.exe|1".into()];
        let uids: Vec<u32> = in_order(icons, &order).iter().map(|i| i.uid).collect();
        assert_eq!(uids, [3, 1, 2, 4]);
    }

    #[test]
    fn mic_in_use_stays_in_sight_and_signs_the_notch_has_go() {
        let sign = |n: &str| TrayIcon { id: TrayId::Guid(settings::guid_from_text(&format!("{{7820ae{n}-23e3-4229-82c1-e41cb67d5b9c}}")).unwrap()), ..icon(1, false) };
        let split = |t: TrayIcon<u8>| {
            let (shown, more) = split_icons(&[t], |_| false);
            (shown.len(), more.len())
        };
        assert_eq!((split(sign("82")), split(sign("77"))), ((1, 0), (1, 0)));
        assert_eq!((split(sign("73")), split(sign("74")), split(sign("75"))), ((0, 0), (0, 0), (0, 0)));
        assert_eq!(sign_page(sign("82").id), Some(MIC_SETTINGS));
        assert_eq!(sign_page(sign("77").id), Some("ms-settings:privacy-location"));
        assert_eq!((sign_page(sign("78").id), sign_page(icon(1, false).id)), (None, None));
        assert!(is_mic_sign(sign("82").id) && !is_mic_sign(sign("77").id));
        assert_eq!((split(sign("78")), split(sign("76"))), ((0, 1), (0, 1)));
    }

    #[test]
    fn hidden_icons_show_nowhere_and_promoted_ones_sit_on_the_bar() {
        let all = [icon(1, false), icon(2, true), icon(3, false), icon(4, false)];
        let (shown, more) = split_icons(&all, |t| t.uid == 1 || t.uid == 4 || t.uid == 2);
        assert_eq!(shown.iter().map(|t| t.uid).collect::<Vec<_>>(), vec![1, 4]);
        assert_eq!(more.iter().map(|t| t.uid).collect::<Vec<_>>(), vec![3]);
    }
}
