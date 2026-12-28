use std::collections::{HashMap, HashSet};

use super::windows_settings::{self, Allowed};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use windows::Win32::System::SystemInformation::GetTickCount64;

use super::listener::{Listener, has_package_identity};
use super::store::{DismissTracker, NotifItem, NotifStore, is_muted, muted_with};
use super::swipe::{Lift, Swipe};
use crate::clipboard::panel::relative_time;
use crate::config::Rgba;
use crate::events::AppEvent;
use crate::i18n::tr;
use crate::layout::RectF;
use crate::panels::{Ctx, Panel, PanelId, StripIndicator};
use crate::popups::PopupKind;
use crate::setup::identity::{self, Outcome};
use crate::ui::hit::{Action, HitRegion};
use crate::ui::kit;
use crate::ui::line_icon::LineIcon;
use crate::ui::painter::{Align, Painter, TextStyle};

const HEAD_H: f32 = 24.0;
const GROUP_H: f32 = 22.0;
const ITEM_H: f32 = 54.0;
const GAP: f32 = 6.0;
const WHEEL_STEP: f32 = 48.0;
const CLEAR_CONFIRM_MS: u64 = 3000;
const DND_PENDING_MS: u64 = 2500;
const DANGER: Rgba = Rgba(0xFF, 0x45, 0x3A, 0xFF);
const GLYPH_BELL: char = '\u{EA8F}';
const GLYPH_DOT: char = '\u{E91F}';
const GLYPH_PHONE: char = '\u{E8EA}';
const CODE_H: f32 = 58.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum NotifAction {
    Open(u32),
    Dismiss(u32),
    DismissAll,
    ToggleDnd,
    Mute(u32),
    SetUp,
    Allow,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Access {
    NoIdentity,
    SettingUp,
    Waiting,
    Denied,
    Allowed,
}

pub fn new_popups<'a>(known: &HashSet<u32>, items: &'a [NotifItem], muted: &[String], primed: bool, banner: &dyn Fn(&NotifItem) -> bool) -> Vec<&'a NotifItem> {
    if !primed {
        return Vec::new();
    }
    items.iter().filter(|i| !known.contains(&i.id) && !is_muted(&i.app, muted) && banner(i)).collect()
}

fn allow_popups(cfg_enabled: bool, suppressed: bool) -> bool {
    cfg_enabled && !suppressed
}

fn resolve_dnd_state(pending: &mut Option<(bool, u64)>, os_dnd: bool, now_ms: u64) -> bool {
    if let Some((target, at)) = *pending {
        if os_dnd == target || now_ms.saturating_sub(at) >= DND_PENDING_MS {
            *pending = None;
            return os_dnd;
        }
        return target;
    }
    os_dnd
}

const BADGE_MOST: usize = 9;

fn unread_after(unread: usize, fresh: usize, open: bool) -> usize {
    if open { 0 } else { unread + fresh }
}

fn unread_badge(n: usize) -> Option<String> {
    match n {
        0 => None,
        n if n > BADGE_MOST => Some(format!("{BADGE_MOST}+")),
        n => Some(n.to_string()),
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Card {
    id: u32,
    whole: RectF,
    seen: RectF,
}

fn card_at(cards: &[Card], x: f32, y: f32) -> Option<Card> {
    cards.iter().copied().find(|c| c.seen.contains(x, y) && !card_buttons(c.whole).iter().any(|b| b.contains(x, y)))
}

fn card_buttons(r: RectF) -> [RectF; 2] {
    let at = |from_right: f32| RectF { x: r.x + r.w - from_right, y: r.y + 4.0, w: 26.0, h: 26.0 };
    [at(58.0), at(30.0)]
}

pub fn list_height(groups: &[(String, Vec<&NotifItem>)]) -> f32 {
    groups.iter().map(|(_, v)| GROUP_H + v.len() as f32 * (ITEM_H + GAP)).sum()
}

const APP_ICON: f32 = 28.0;

pub struct NotifPanel {
    store: NotifStore,
    access: Access,
    listener: Option<Listener>,
    primed: bool,
    unread: usize,
    is_open: bool,
    scroll: f32,
    clear_armed: Option<u64>,
    popups: Vec<PopupKind>,
    swipe: Option<Swipe>,
    cards: Vec<Card>,
    dismissed: DismissTracker,
    dnd: bool,
    dnd_pending: Option<(bool, u64)>,
    code: Option<Code>,
}

struct Code {
    digits: String,
    device: String,
    until: Instant,
}

impl Code {
    fn left(&self, now: Instant) -> Option<String> {
        let s = self.until.saturating_duration_since(now).as_secs();
        (self.until > now).then(|| format!("{}:{:02}", s / 60, s % 60))
    }
}

impl NotifPanel {
    pub fn new(ctx_tx: &crate::events::EventSender) -> Self {
        let identity = has_package_identity();
        if identity {
            crate::ui::app_icons::start(ctx_tx.clone());
        }
        NotifPanel {
            store: NotifStore::default(),
            access: if identity { Access::Waiting } else { Access::NoIdentity },
            listener: identity.then(|| Listener::start(ctx_tx.clone())),
            primed: false,
            unread: 0,
            is_open: false,
            scroll: 0.0,
            clear_armed: None,
            popups: Vec::new(),
            swipe: None,
            cards: Vec::new(),
            dismissed: DismissTracker::default(),
            dnd: windows_settings::do_not_disturb(),
            dnd_pending: None,
            code: None,
        }
    }

    fn draw_code(p: &mut Painter, r: RectF, code: &Code, left: &str) {
        let theme = p.theme.clone();
        kit::card(p, r);
        let pic = RectF { x: r.x + 12.0, y: r.y + (r.h - APP_ICON) / 2.0, w: APP_ICON, h: APP_ICON };
        p.icon(GLYPH_PHONE, pic, 20.0, theme.accent);
        let big = TextStyle { size: 24.0, weight: 700, color: theme.accent, align: Align::Right, ..TextStyle::default() };
        let w = p.text_width(&code.digits, &big).ceil() + 2.0;
        p.text(&code.digits, RectF { x: r.x + r.w - 16.0 - w, w, ..r }, &big);
        let (x, end) = (pic.x + pic.w + 10.0, r.x + r.w - 30.0 - w);
        let title = TextStyle { size: 12.5, weight: 700, color: theme.text, ..TextStyle::default() };
        p.text(tr("Code for the sensor screen"), RectF { x, y: r.y + 10.0, w: end - x, h: 18.0 }, &title);
        let sub = TextStyle { size: 12.0, color: theme.subtext, ..TextStyle::default() };
        p.text(&format!("{} \u{00B7} {left}", code.device), RectF { x, y: r.y + 30.0, w: end - x, h: 18.0 }, &sub);
    }

    fn refresh_dnd(&mut self) {
        let os_dnd = windows_settings::do_not_disturb();
        self.dnd = resolve_dnd_state(&mut self.dnd_pending, os_dnd, tick_ms());
    }

    fn take_list(&mut self, items: &[NotifItem], ctx: &Ctx) {
        let now_ms = tick_ms();
        let os_dnd = windows_settings::do_not_disturb();
        let user_quiet = windows_settings::user_notification_state_quiet();
        let suppressed = windows_settings::popups_suppressed(os_dnd, user_quiet);
        self.dnd = resolve_dnd_state(&mut self.dnd_pending, os_dnd, now_ms);

        let mut looked: HashMap<String, Allowed> = HashMap::new();
        let mut allowed = |i: &NotifItem| *looked.entry(i.aumid.clone()).or_insert_with(|| windows_settings::for_app(&i.aumid));
        self.apply_snapshot(
            items,
            now_ms,
            &ctx.cfg.notifications.muted_apps,
            ctx.cfg.notifications.without_banners,
            ctx.cfg.popups.notifications,
            suppressed,
            &mut allowed,
        );
    }

    fn apply_snapshot(
        &mut self,
        items: &[NotifItem],
        now_ms: u64,
        muted: &[String],
        without_banners: bool,
        popups_enabled: bool,
        suppressed: bool,
        policy: &mut dyn FnMut(&NotifItem) -> Allowed,
    ) {
        let live = self.dismissed.filter(items, now_ms);
        let mut kept = Vec::with_capacity(live.len());
        let mut banners = HashSet::new();
        for item in live {
            let allow = policy(&item);
            if allow == Allowed::Nothing {
                continue;
            }
            if windows_settings::pops(allow, without_banners) {
                banners.insert(item.id);
            }
            kept.push(item);
        }
        let mut known: HashSet<u32> = self.store.items.iter().map(|i| i.id).collect();
        for i in &kept {
            if self.dismissed.was_dismissed(i.id) {
                known.insert(i.id);
            }
        }
        let fresh = new_popups(&known, &kept, muted, self.primed, &|i| banners.contains(&i.id));
        if allow_popups(popups_enabled, suppressed) {
            self.popups.extend(fresh.iter().map(|i| PopupKind::Notification {
                app: i.app.clone(),
                title: i.title.clone(),
                body: i.body.clone(),
                aumid: i.aumid.clone(),
            }));
        }
        self.unread = unread_after(self.unread, fresh.len(), self.is_open);
        let ids: HashSet<u32> = kept.iter().map(|i| i.id).collect();
        self.store.sync(&ids);
        for i in kept {
            self.store.upsert(i);
        }
        self.primed = true;
    }

    fn open(&mut self, id: u32) {
        if let Some(i) = self.store.items.iter().find(|i| i.id == id) {
            if !i.aumid.is_empty() {
                crate::search::running::go_to(&i.aumid, &i.app);
            }
        }
        self.dismiss(id);
    }

    fn dismiss(&mut self, id: u32) {
        self.store.remove(id);
        self.dismissed.mark(id, tick_ms());
        if let Some(l) = &self.listener {
            l.dismiss(id);
        }
    }

    fn draw_button(p: &mut Painter, area: RectF, label: &str, does: NotifAction, hits: &mut Vec<HitRegion>) {
        let ink = Rgba(0x10, 0x10, 0x12, 0xFF);
        let st = TextStyle { size: 12.5, weight: 700, color: ink, align: Align::Center, ..TextStyle::default() };
        let bw = (p.text_width(label, &st).ceil() + 28.0).max(92.0);
        let b = RectF { x: area.x + (area.w - bw) / 2.0, y: area.y + area.h / 2.0 + 24.0, w: bw, h: 30.0 };
        p.round_rect(b, kit::BUTTON_R, p.theme.accent);
        p.text(label, b, &st);
        hits.push(HitRegion { rect: b, action: Action::Notif(does), drag: false });
    }

    fn draw_message(&self, p: &mut Painter, r: RectF, title: &str, sub: &str) {
        let theme = p.theme.clone();
        let mid = r.y + r.h / 2.0;
        p.line_icon(LineIcon::Bell, RectF { y: mid - 48.0, h: 32.0, ..r }, 28.0, theme.subtext);
        let t = TextStyle { size: 14.0, weight: 700, color: theme.text, align: Align::Center, ..TextStyle::default() };
        p.text(title, RectF { y: mid - 10.0, h: 20.0, ..r }, &t);
        let s = TextStyle { size: 12.0, color: theme.subtext, align: Align::Center, ..TextStyle::default() };
        p.text(sub, RectF { y: mid + 12.0, h: 18.0, ..r }, &s);
    }

    fn draw_head(&self, p: &mut Painter, r: RectF, count: usize, hits: &mut Vec<HitRegion>) {
        let title = if count == 0 { tr("Notifications").to_string() } else { format!("{} \u{00B7} {count}", tr("Notifications")) };
        kit::icon_caption(p, RectF { w: r.w * 0.6, ..r }, LineIcon::Bell, &title);
        let mut right = r.x + r.w;
        if count > 0 {
            let armed = self.clear_armed.is_some_and(|t| tick_ms().saturating_sub(t) <= CLEAR_CONFIRM_MS);
            let label = if armed { tr("Clear all?") } else { tr("Clear all") };
            let w = kit::button_w(p, !armed, label);
            let b = RectF { x: right - w, w, ..r };
            if armed {
                kit::sure(p, b, label, DANGER);
            } else {
                kit::button(p, b, Some(LineIcon::Trash), label);
            }
            hits.push(HitRegion { rect: b, action: Action::Notif(NotifAction::DismissAll), drag: false });
            right = b.x - 6.0;
        }
        let b = RectF { x: right - r.h - 4.0, w: r.h + 4.0, ..r };
        let color = if self.dnd { p.theme.accent } else { p.theme.text };
        kit::icon_button(p, b, if self.dnd { LineIcon::BellOff } else { LineIcon::Bell }, 16.0, color);
        hits.push(HitRegion { rect: b, action: Action::Notif(NotifAction::ToggleDnd), drag: false });
    }

    fn draw_item(&self, p: &mut Painter, r: RectF, it: &NotifItem, now: i64, hits: &mut Vec<HitRegion>) {
        let theme = p.theme.clone();
        let r = match self.swipe.filter(|s| s.id() == it.id) {
            Some(s) => RectF { x: r.x + s.offset(), ..r },
            None => r,
        };
        kit::card(p, r);
        hits.push(HitRegion { rect: r, action: Action::Notif(NotifAction::Open(it.id)), drag: false });
        let pic = RectF { x: r.x + 12.0, y: r.y + (r.h - APP_ICON) / 2.0, w: APP_ICON, h: APP_ICON };
        match crate::ui::app_icons::get(&it.aumid) {
            Some(bmp) => p.scaled_image(&bmp, pic),
            None => p.line_icon(LineIcon::Bell, pic, 20.0, theme.subtext),
        }
        let x = pic.x + pic.w + 10.0;
        let w = r.x + r.w - 94.0 - x;
        let title = TextStyle { size: 12.5, weight: 700, color: theme.text, ..TextStyle::default() };
        p.text(&it.title, RectF { x, y: r.y + 8.0, w, h: 18.0 }, &title);
        let body = TextStyle { size: 12.0, color: theme.subtext, ..TextStyle::default() };
        let line = it.body.lines().next().unwrap_or("");
        p.text(line, RectF { x, y: r.y + 28.0, w, h: 18.0 }, &body);
        let age = TextStyle { size: 11.0, color: theme.subtext, align: Align::Right, ..TextStyle::default() };
        p.text(&relative_time(now, it.at_ms), RectF { x: r.x + r.w - 94.0, y: r.y + 8.0, w: 30.0, h: 18.0 }, &age);
        let [mute, close] = card_buttons(r);
        kit::icon_button(p, mute, LineIcon::BellOff, 15.0, theme.subtext);
        hits.push(HitRegion { rect: mute, action: Action::Notif(NotifAction::Mute(it.id)), drag: false });
        kit::icon_button(p, close, LineIcon::Close, 15.0, theme.subtext);
        hits.push(HitRegion { rect: close, action: Action::Notif(NotifAction::Dismiss(it.id)), drag: false });
    }
}

impl Panel for NotifPanel {
    fn id(&self) -> PanelId {
        PanelId::Notifications
    }

    fn on_open(&mut self, _ctx: &mut Ctx) {
        self.is_open = true;
        self.unread = 0;
        self.refresh_dnd();
    }

    fn on_close(&mut self, _ctx: &mut Ctx) {
        self.is_open = false;
        self.clear_armed = None;
        self.swipe = None;
    }

    fn draw(&mut self, p: &mut Painter, area: RectF, hits: &mut Vec<HitRegion>) {
        self.cards.clear();
        let mut area = area;
        if let Some(left) = self.code.as_ref().and_then(|c| c.left(Instant::now())) {
            if let Some(code) = &self.code {
                Self::draw_code(p, RectF { h: CODE_H, ..area }, code, &left);
            }
            area = RectF { y: area.y + CODE_H + GAP, h: area.h - CODE_H - GAP, ..area };
        } else {
            self.code = None;
        }
        match self.access {
            Access::NoIdentity => {
                self.draw_message(p, RectF { h: area.h - 40.0, ..area }, tr("Notifications need your permission"), tr("Windows asks once; Adareva then restarts"));
                return Self::draw_button(p, area, tr("Set up"), NotifAction::SetUp, hits);
            }
            Access::SettingUp => {
                return self.draw_message(p, area, tr("Setting up"), tr("Say Yes when Windows asks"));
            }
            Access::Denied => {
                self.draw_message(p, RectF { h: area.h - 40.0, ..area }, tr("Notification access is off"), tr("Allow it in Windows Settings › Privacy & security › Notifications"));
                return Self::draw_button(p, area, tr("Open"), NotifAction::Allow, hits);
            }
            Access::Waiting | Access::Allowed => {}
        }
        self.refresh_dnd();
        let groups = self.store.grouped();
        self.draw_head(p, RectF { h: HEAD_H, ..area }, self.store.items.len(), hits);
        let list = RectF { y: area.y + HEAD_H + 8.0, h: area.h - HEAD_H - 8.0, ..area };
        if groups.is_empty() {
            return self.draw_message(p, list, tr("You're all caught up"), tr("New notifications from your apps show up here"));
        }
        self.scroll = self.scroll.clamp(0.0, (list_height(&groups) - list.h).max(0.0));
        crate::ui::scroll::report(list, self.scroll, list_height(&groups), false, WHEEL_STEP);
        let now = now_unix_ms();
        let theme = p.theme.clone();
        p.push_clip(list);
        let mut y = list.y - self.scroll;
        for (app, items) in &groups {
            let st = TextStyle { size: 11.5, weight: 600, color: theme.subtext, ..TextStyle::default() };
            p.text(app, RectF { x: list.x + 4.0, y, w: list.w - 8.0, h: GROUP_H }, &st);
            y += GROUP_H;
            for it in items {
                let r = RectF { x: list.x, y, w: list.w, h: ITEM_H };
                if r.y + r.h >= list.y && r.y <= list.y + list.h {
                    self.draw_item(p, r, it, now, hits);
                    let seen = RectF { y: r.y.max(list.y), h: (r.y + r.h).min(list.y + list.h) - r.y.max(list.y), ..r };
                    self.cards.push(Card { id: it.id, whole: r, seen });
                }
                y += ITEM_H + GAP;
            }
        }
        p.pop_clip();
        clip_list_hits(hits, list);
    }

    fn on_action(&mut self, a: &Action, ctx: &mut Ctx) -> bool {
        let Action::Notif(a) = a else { return false };
        match *a {
            NotifAction::Open(id) => self.open(id),
            NotifAction::Dismiss(id) => self.dismiss(id),
            NotifAction::Mute(id) => {
                let Some(app) = self.store.items.iter().find(|i| i.id == id).map(|i| i.app.clone()) else { return false };
                let list = muted_with(&ctx.cfg.notifications.muted_apps, &app);
                if let Err(e) = crate::settings::edit::save_key("notifications", "muted_apps", &crate::settings::edit::toml_array(&list)) {
                    crate::log::debug(&format!("mute failed: {e}"));
                }
            }
            NotifAction::Allow => crate::controls::system::open("ms-settings:privacy-notifications"),
            NotifAction::SetUp => {
                self.access = Access::SettingUp;
                let tx = ctx.tx.clone();
                crate::net::spawn("identity", move || {
                    let exe = std::env::current_exe().unwrap_or_default();
                    tx.send(AppEvent::Identity(identity::set_up(&exe)));
                });
            }
            NotifAction::ToggleDnd => {
                let target = !self.dnd;
                self.dnd = target;
                self.dnd_pending = Some((target, tick_ms()));
                if let Some(l) = &self.listener {
                    l.set_dnd(target);
                } else {
                    crate::net::spawn("dnd-toggle", move || {
                        if let Err(e) = windows_settings::set_do_not_disturb(target) {
                            crate::log::debug(&format!("dnd toggle failed: {e}"));
                        }
                    });
                }
            }
            NotifAction::DismissAll => {
                let armed = self.clear_armed.is_some_and(|t| tick_ms().saturating_sub(t) <= CLEAR_CONFIRM_MS);
                if !armed {
                    self.clear_armed = Some(tick_ms());
                    return true;
                }
                self.clear_armed = None;
                let ids = self.store.clear();
                self.dismissed.mark_all(ids.iter().copied(), tick_ms());
                self.unread = 0;
                if let Some(l) = &self.listener {
                    l.dismiss_all(ids);
                }
            }
        }
        true
    }

    fn on_event(&mut self, e: &AppEvent, ctx: &mut Ctx) -> bool {
        match e {
            AppEvent::NotificationAccess(ok) => {
                self.access = if *ok { Access::Allowed } else { Access::Denied };
                self.refresh_dnd();
                true
            }
            AppEvent::Identity(how) if *how != Outcome::Done => {
                self.access = Access::NoIdentity;
                true
            }
            AppEvent::SensorsCode(digits, device) => {
                self.code = digits.as_ref().map(|d| Code { digits: d.clone(), device: device.clone(), until: Instant::now() + crate::sensors::guests::GOOD_FOR });
                true
            }
            AppEvent::Notifications(items) if ctx.cfg.notifications.enabled => {
                self.access = Access::Allowed;
                self.take_list(items, ctx);
                true
            }
            _ => false,
        }
    }

    fn smooth_wheel(&self) -> bool {
        true
    }

    fn set_scroll(&mut self, v: f32) {
        self.scroll = v;
    }

    fn on_wheel(&mut self, delta: i32) -> bool {
        self.scroll -= delta as f32 / 120.0 * WHEEL_STEP;
        true
    }

    fn on_visibility(&mut self, visible: bool) {
        if let Some(l) = &self.listener {
            l.set_active(visible);
        }
    }

    fn take_popups(&mut self) -> Vec<PopupKind> {
        std::mem::take(&mut self.popups)
    }

    fn on_press(&mut self, x: f32, y: f32, _ctx: &mut Ctx) -> bool {
        self.swipe = card_at(&self.cards, x, y).map(|c| Swipe::start(c.id, x, y, c.whole.w, self.scroll));
        self.swipe.is_some()
    }

    fn on_press_move(&mut self, x: f32, y: f32) {
        if let Some(s) = &mut self.swipe {
            s.move_to(x, y);
            if let Some(to) = s.scroll() {
                self.scroll = to;
            }
        }
    }

    fn on_press_end(&mut self, let_go: bool, _ctx: &mut Ctx) -> bool {
        let Some(s) = self.swipe.take() else { return false };
        if let_go {
            match s.end() {
                Lift::Tap(id) => self.open(id),
                Lift::Dismiss(id) => self.dismiss(id),
                Lift::Back => {}
            }
        }
        true
    }

    fn tick_ms(&self) -> Option<u32> {
        self.code.is_some().then_some(1000)
    }

    fn strip_indicator(&self) -> Option<StripIndicator> {
        let code = self.code.as_ref().is_some_and(|c| c.until > Instant::now());
        unread_badge(self.unread + usize::from(code)).map(|n| StripIndicator { glyph: GLYPH_DOT, color: DANGER, badge: Some(n) })
    }
}

fn now_unix_ms() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64)
}

fn tick_ms() -> u64 {
    unsafe { GetTickCount64() }
}

fn clip_list_hits(hits: &mut Vec<HitRegion>, list: RectF) {
    let top = list.y;
    let bot = list.y + list.h;
    hits.retain_mut(|h| {
        if !matches!(h.action, Action::Notif(NotifAction::Open(_) | NotifAction::Dismiss(_) | NotifAction::Mute(_))) {
            return true;
        }
        let y0 = h.rect.y.max(top);
        let y1 = (h.rect.y + h.rect.h).min(bot);
        if y1 <= y0 {
            return false;
        }
        h.rect.y = y0;
        h.rect.h = y1 - y0;
        true
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;
    use crate::notifications::store::DISMISS_TOMBSTONE_MS;

    fn n(id: u32, app: &str) -> NotifItem {
        NotifItem { id, aumid: String::new(), app: app.into(), title: "t".into(), body: String::new(), at_ms: id as i64 }
    }

    fn panel_for_test() -> NotifPanel {
        NotifPanel {
            store: NotifStore::default(),
            access: Access::Allowed,
            listener: None,
            primed: true,
            unread: 0,
            is_open: false,
            scroll: 0.0,
            clear_armed: None,
            popups: Vec::new(),
            swipe: None,
            cards: Vec::new(),
            dismissed: DismissTracker::default(),
            dnd: false,
            dnd_pending: None,
            code: None,
        }
    }

    #[test]
    fn a_press_on_a_half_hidden_cards_buttons_is_not_a_swipe() {
        let whole = RectF { x: 0.0, y: 80.0, w: 400.0, h: 60.0 };
        let seen = RectF { y: 100.0, h: 40.0, ..whole };
        let cards = [Card { id: 7, whole, seen }];
        let [mute, close] = card_buttons(whole);
        assert!(close.y + close.h > seen.y, "the close button still shows");
        assert_eq!(card_at(&cards, close.x + 5.0, seen.y + 2.0), None);
        assert_eq!(card_at(&cards, mute.x + 5.0, seen.y + 2.0), None);
        assert_eq!(card_at(&cards, 50.0, 120.0).map(|c| c.id), Some(7));
        assert_eq!(card_at(&cards, 50.0, 85.0), None, "hidden under the header");
    }

    #[test]
    fn scrolled_cards_are_clipped_to_the_list_so_clear_all_keeps_clicks() {
        use crate::ui::hit::hit_test;
        let clear = RectF { x: 300.0, y: 10.0, w: 80.0, h: 24.0 };
        let list = RectF { x: 0.0, y: 40.0, w: 400.0, h: 120.0 };
        let mut hits = vec![
            HitRegion { rect: clear, action: Action::Notif(NotifAction::DismissAll), drag: false },
            HitRegion { rect: RectF { x: 0.0, y: 10.0, w: 400.0, h: 60.0 }, action: Action::Notif(NotifAction::Open(1)), drag: false },
            HitRegion { rect: RectF { x: 320.0, y: 14.0, w: 24.0, h: 24.0 }, action: Action::Notif(NotifAction::Mute(1)), drag: false },
            HitRegion { rect: RectF { x: 350.0, y: 14.0, w: 24.0, h: 24.0 }, action: Action::Notif(NotifAction::Dismiss(1)), drag: false },
            HitRegion { rect: RectF { x: 0.0, y: 0.0, w: 400.0, h: 30.0 }, action: Action::Notif(NotifAction::Open(2)), drag: false },
            HitRegion { rect: RectF { x: 0.0, y: 170.0, w: 400.0, h: 40.0 }, action: Action::Notif(NotifAction::Open(3)), drag: false },
            HitRegion { rect: RectF { x: 0.0, y: 140.0, w: 400.0, h: 50.0 }, action: Action::Notif(NotifAction::Open(4)), drag: false },
        ];
        clip_list_hits(&mut hits, list);
        assert_eq!(hit_test(&hits, 340.0, 20.0).map(|h| &h.action), Some(&Action::Notif(NotifAction::DismissAll)));
        assert_eq!(hit_test(&hits, 50.0, 50.0).map(|h| &h.action), Some(&Action::Notif(NotifAction::Open(1))));
        assert!(!hits.iter().any(|h| matches!(h.action, Action::Notif(NotifAction::Mute(1) | NotifAction::Dismiss(1)))));
        assert!(!hits.iter().any(|h| matches!(h.action, Action::Notif(NotifAction::Open(2 | 3)))));
        let bottom = hits.iter().find(|h| h.action == Action::Notif(NotifAction::Open(4))).unwrap();
        assert_eq!(bottom.rect.y, 140.0);
        assert_eq!(bottom.rect.h, 20.0);
    }

    #[test]
    fn new_notifications_add_up_until_the_tab_is_opened() {
        assert_eq!(unread_after(0, 2, false), 2);
        assert_eq!(unread_after(2, 1, false), 3);
        assert_eq!(unread_after(3, 4, true), 0, "seen while the tab is open");
    }

    #[test]
    fn the_unread_badge_is_a_small_number() {
        assert_eq!(unread_badge(0), None);
        assert_eq!(unread_badge(3).as_deref(), Some("3"));
        assert_eq!(unread_badge(9).as_deref(), Some("9"));
        assert_eq!(unread_badge(12).as_deref(), Some("9+"));
    }

    #[test]
    fn nothing_pops_up_for_the_first_list() {
        let items = [n(1, "Mail")];
        assert!(new_popups(&HashSet::new(), &items, &[], false, &|_| true).is_empty());
    }

    #[test]
    fn only_new_unmuted_items_pop_up() {
        let items = [n(1, "Mail"), n(2, "Mail"), n(3, "Spam")];
        let got = new_popups(&HashSet::from([1]), &items, &["spam".to_string()], true, &|_| true);
        assert_eq!(got.iter().map(|i| i.id).collect::<Vec<_>>(), [2]);
    }

    #[test]
    fn apps_without_banners_in_windows_do_not_pop_up() {
        let items = [n(1, "Mail"), n(2, "Chat")];
        let got = new_popups(&HashSet::new(), &items, &[], true, &|i: &NotifItem| i.app != "Chat");
        assert_eq!(got.iter().map(|i| i.id).collect::<Vec<_>>(), [1]);
    }

    #[test]
    fn list_height_counts_headers_and_rows() {
        let (a, b) = (n(1, "A"), n(2, "A"));
        let g = vec![("A".to_string(), vec![&a, &b])];
        assert_eq!(list_height(&g), GROUP_H + 2.0 * (ITEM_H + GAP));
    }

    #[test]
    fn the_code_for_a_device_stands_there_until_it_runs_out() {
        let now = Instant::now();
        let code = Code { digits: "482 913".into(), device: "iPhone".into(), until: now + Duration::from_secs(247) };
        assert_eq!(code.left(now).as_deref(), Some("4:07"));
        assert_eq!(code.left(now + Duration::from_secs(242)).as_deref(), Some("0:05"));
        assert_eq!(code.left(now + Duration::from_secs(247)), None);
    }

    #[test]
    fn clear_all_tombstone_blocks_stale_resurrection_but_allows_new_notification() {
        let mut panel = panel_for_test();
        panel.apply_snapshot(&[n(1, "Mail"), n(2, "Chat")], 1_000, &[], false, true, false, &mut |_| Allowed::Banner);
        panel.popups.clear();

        let ids = panel.store.clear();
        panel.dismissed.mark_all(ids, 2_000);
        panel.unread = 0;

        panel.apply_snapshot(&[n(1, "Mail"), n(2, "Chat")], 2_050, &[], false, true, false, &mut |_| Allowed::Banner);
        assert!(panel.store.items.is_empty());
        assert!(panel.popups.is_empty());

        panel.apply_snapshot(&[n(2, "Chat"), n(3, "Slack")], 2_200, &[], false, true, false, &mut |_| Allowed::Banner);
        assert_eq!(panel.store.items.iter().map(|i| i.id).collect::<Vec<_>>(), [3]);
        assert_eq!(panel.popups.len(), 1);
        panel.popups.clear();

        panel.apply_snapshot(
            &[n(2, "Chat"), n(3, "Slack")],
            2_000 + DISMISS_TOMBSTONE_MS + 10,
            &[],
            false,
            true,
            false,
            &mut |_| Allowed::Banner,
        );
        assert!(panel.popups.is_empty(), "previously dismissed item must never fire a duplicate popup");
    }

    #[test]
    fn dnd_suppresses_popups_while_keeping_notifications_in_list() {
        let mut panel = panel_for_test();
        let items = [n(1, "Mail"), n(2, "Chat")];
        panel.apply_snapshot(&items, 1_000, &[], false, true, true, &mut |_| Allowed::Banner);
        assert!(panel.popups.is_empty(), "DND must suppress popup banners");
        assert_eq!(panel.store.items.len(), 2, "items still appear quietly in the list");
        assert_eq!(panel.unread, 2);

        let more = [n(1, "Mail"), n(2, "Chat"), n(3, "Slack")];
        panel.apply_snapshot(&more, 1_100, &[], false, true, false, &mut |_| Allowed::Banner);
        assert_eq!(panel.popups.len(), 1);
    }

    #[test]
    fn dnd_optimistic_toggle_holds_until_os_catches_up_or_times_out() {
        let mut pending = Some((true, 1_000));
        assert!(resolve_dnd_state(&mut pending, false, 1_200));
        assert!(pending.is_some());
        assert!(resolve_dnd_state(&mut pending, true, 1_300));
        assert!(pending.is_none());

        let mut pending = Some((true, 1_000));
        assert!(!resolve_dnd_state(&mut pending, false, 1_000 + DND_PENDING_MS));
        assert!(pending.is_none());
    }

    #[test]
    #[ignore = "a picture for the README"]
    fn picture_notifications() {
        crate::ui::painter::shot::speak();
        use crate::i18n::samples::made_up;
        let (tx, _rx) = crate::events::EventSender::new(Default::default());
        let mut panel = NotifPanel::new(&tx);
        panel.access = Access::Allowed;
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as i64;
        let item = |id, app: &'static str, title: &'static str, body: &'static str| NotifItem { title: made_up(title).into(), body: made_up(body).into(), at_ms: now - id as i64 * 240_000, ..n(id, made_up(app)) };
        panel.store.items = vec![
            item(1, "Mail", "Your tickets for Saturday", "Two seats, row F. Doors open at 19:30."),
            item(2, "Mail", "Book club", "Shall we take the one about the lighthouse next?"),
            item(3, "Calendar", "Dentist", "Tomorrow at 10:15"),
        ];
        crate::ui::painter::shot::tab(PanelId::Notifications, |p, area, hits| panel.draw(p, area, hits));
        panel.code = Some(Code { digits: "482 913".into(), device: "iPhone \u{00B7} Safari".into(), until: Instant::now() + Duration::from_secs(268) });
        crate::ui::painter::shot::tab_as("tab-notifications-code", PanelId::Notifications, |p, area, hits| panel.draw(p, area, hits));
    }
}
