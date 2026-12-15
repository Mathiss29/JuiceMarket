//! The shop as an app on the title's phone (phone-mod\PHONEAPP.md): Y opens
//! it ON the phone's screen (`larp_gpu::phonescreen` puts the page into the
//! texture the phone's screen is drawn from). Pages: the shop's groups
//! (vehicles by class, garages, homes, businesses, the empire) and the price
//! setting; a group's items with their prices (a sort row on top); an item
//! with its photo, a line about it, its live state (owned, takings, bars)
//! and its buttons (the empire's operations have one per action). A selects
//! or buys, B goes back (B on the first page closes the app), up and down
//! move (held: faster), left/right and the shoulders jump a page. The
//! purchase itself is the shop's (`shop::ask`), as the panel asks it; its
//! status line comes up as a notice.
//!
//! `LARP_SHOP_PHONE=0` keeps the old panel (menu.rs) instead; the panel is
//! also what Y opens while the phone's screen has not been found, and the
//! app's "Text list" row opens it.

#[path = "lotpage.rs"]
mod lotpage;

use std::time::{Duration, Instant};

use larp_gpu::phonescreen::{self as screen, Layout, Page, Row, RowKind};
use juicemarket_logic::{Dir, Screen, chips, grid_move, hints};

use super::menu::{BACK, CONFIRM, DOWN, LEFT, NEXT_PAGE, PREV_PAGE, RIGHT, UP};
use super::shop::{self, Detail};

/// A direction held repeats after this, then this often; after
/// [`FAST_AFTER`] of holding, [`REPEAT_FAST`].
const REPEAT_AFTER: Duration = Duration::from_millis(480);
const REPEAT_EVERY: Duration = Duration::from_millis(155);
const FAST_AFTER: Duration = Duration::from_millis(1500);
const REPEAT_FAST: Duration = Duration::from_millis(85);
/// Rows a page jump moves.
const PAGE_ROWS: usize = 8;
/// How long a notice stays.
const NOTICE_FOR: Duration = Duration::from_secs(7);

/// The home page's tabs and the groups each holds, in the owner's order
/// (2026-12-12: "vics, houses, business, drugs, then a tab for my new idea
/// bribes"; the bodyguards fit none of them, a sixth tab). A group in none of
/// them goes on the first. LB/RB or left/right on the home page change tab.
/// Criminal Empire (apps/larp/src/ce_phone.rs) has the seventh tile.
const TABS: [(&str, &[&str]); 7] = [
    ("Véhicules", &["Voitures", "Motos et vélos", "Camions, vans et utilitaires", "Bateaux", "Hélicoptères", "Avions", "Transport privé", "Autres"]),
    ("Maisons", &["Garages", "Maisons"]),
    ("Entreprises", &["Entreprises"]),
    ("Drogue", &["Empire"]),
    ("Pots-de-vin", &["Pots-de-vin"]),
    ("Gardes", &["Gardes du corps"]),
    ("Criminal Empire", &["Criminal Empire"]),
];

/// Each home tile's icon (Segoe UI Symbol), in TABS' order.
const TAB_ICONS: [char; 7] = ['\u{1F697}', '\u{1F3E0}', '\u{1F3EA}', '\u{1F33F}', '\u{1F6E1}', '\u{1F465}', '\u{1F4BC}'];
/// The home grid's columns.
const GRID_COLS: usize = 2;
/// The rows under the home grid: the price switch and the full list.
const HOME_EXTRAS: usize = 2;

/// The tab that holds group `name`.
fn tab_of(name: &str) -> usize {
    TABS.iter().position(|t| t.1.contains(&name)).unwrap_or(0)
}

/// The groups (indices into [`groups`]) on tab `tab`.
fn on_tab(groups: &[Group], tab: usize) -> Vec<usize> {
    (0..groups.len()).filter(|&i| tab_of(&groups[i].name) == tab).collect()
}

#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
enum Level {
    #[default]
    Home,
    List,
    Item,
}

#[derive(Default)]
struct App {
    lot: lotpage::Browser,
    open: bool,
    level: Level,
    /// The home page's tab.
    tab: usize,
    /// The cursor on each level; the group open; the item open.
    home_at: usize,
    /// On a group's list: 0 the sort row, then the items.
    list_at: usize,
    item_at: usize,
    group: usize,
    item: u32,
    /// The pages a button opened from (a home's Customize page: its home).
    came_from: Vec<(u32, usize)>,
    /// The lists sorted by price (else by name).
    by_price: bool,
    held: u32,
    repeat: Option<(u32, Instant, Instant)>,
    notice: Option<(String, Instant)>,
    /// The number of the shop's status line last shown.
    status_seen: u64,
    /// The app's icon shows on the phone's home screen (the app closed),
    /// and whether it is the chosen one (RIGHT from the last app, read from
    /// the screen: `larp_gpu::phonescreen::home_cursor`).
    icon: bool,
    selected: bool,
}

static APP: std::sync::Mutex<Option<App>> = std::sync::Mutex::new(None);
/// The row the cursor is on (for tests that move to a row by its name).
static AT: std::sync::Mutex<String> = std::sync::Mutex::new(String::new());

/// Whether the app is open, its level, and the row the cursor is on.
pub(super) fn state() -> (bool, String, String) {
    let (open, level) = with(|a| (a.open, format!("{:?}", a.level)));
    (open, level, AT.lock().unwrap_or_else(|e| e.into_inner()).clone())
}

fn with<R>(f: impl FnOnce(&mut App) -> R) -> R {
    let mut guard = APP.lock().unwrap_or_else(|e| e.into_inner());
    f(guard.get_or_insert_with(App::default))
}

/// Whether the phone app is wanted (`LARP_SHOP_PHONE` not 0).
pub(super) fn enabled() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var("LARP_SHOP_PHONE").as_deref() != Ok("0"))
}

/// Whether Y can open the app now: wanted, and the phone's screen found.
pub(super) fn usable() -> bool {
    enabled() && screen::found()
}

pub(super) fn is_open() -> bool {
    with(|a| a.open)
}

/// A group of the shop: its name, symbol and listed entries (key, name).
struct Group {
    name: String,
    icon: char,
    items: Vec<(u32, String)>,
}

/// The listed entries in their groups, in the order of the details given;
/// an entry that is another's action is not listed (its button is on that
/// entry's page).
fn groups(by_price: bool) -> Vec<Group> {
    let details = shop::details();
    let mut groups: Vec<Group> = Vec::new();
    for e in shop::listed() {
        let d = details.iter().find(|d| d.key == e.key);
        if d.is_some_and(|d| d.parent.is_some()) {
            continue;
        }
        let (name, icon) = d.map_or(("Autres".to_owned(), '\u{1F6CD}'), |d: &Detail| (d.group.clone(), d.icon));
        let at = match groups.iter().position(|g| g.name == name) {
            Some(at) => at,
            None => {
                groups.push(Group { name, icon, items: Vec::new() });
                groups.len() - 1
            }
        };
        groups[at].items.push((e.key, d.and_then(|d| d.name.clone()).unwrap_or_else(|| shop::shown(e))));
    }
    let order = |g: &Group| details.iter().position(|d| d.group == g.name).unwrap_or(usize::MAX);
    groups.sort_by_key(order);
    for g in &mut groups {
        // The empire, the bodyguards and Criminal Empire keep their own
        // order (the summary first, the bodyguards' tiers by price, Rapport,
        // Affaires, Caisse).
        if g.name == "Empire" || g.name == "Gardes du corps" || g.name == "Criminal Empire" {
            continue;
        }
        if by_price {
            g.items.sort_by_key(|i| (shop::price(i.0).unwrap_or(u64::MAX), i.1.to_lowercase()));
        } else {
            g.items.sort_by(|a, b| a.1.to_lowercase().cmp(&b.1.to_lowercase()));
        }
    }
    groups
}

/// The buttons of entry `key`'s page: its own, then its actions'.
fn buttons(key: u32) -> Vec<u32> {
    let mut v = vec![key];
    v.extend(shop::details().iter().filter(|d| d.parent == Some(key)).map(|d| d.key));
    v
}

fn money(v: u64) -> String {
    // JuiceMarket: the same French format as the rest of the mod.
    juicemarket_logic::money(i64::try_from(v).unwrap_or(i64::MAX))
}

fn price_text(key: u32) -> String {
    if let Some(p) = shop::live(key).price {
        return p;
    }
    match shop::price(key) {
        _ if shop::free() => "Gratuit".into(),
        Some(0) => "Gratuit".into(),
        Some(p) => money(p),
        None => "Prix au paiement".into(),
    }
}

/// One action of an item's page: a button (`enabled`) with its label and
/// price, or a line of state (label, value) for what cannot be done now
/// (owned, bought, full): no dead buttons.
struct Action {
    key: u32,
    label: String,
    value: Option<String>,
    enabled: bool,
    /// A second line (a pack's line of text on its Customize page).
    detail: Option<String>,
}

/// Whether row `key` has actions of its own: its button opens its page (a
/// home's Customize) instead of asking.
fn opens(key: u32) -> bool {
    shop::details().iter().any(|d| d.parent == Some(key))
}

/// The title of a page that is no group's item (a page a button opened):
/// "<its parent's name>: <its name>".
fn title_of(key: u32) -> String {
    let details = shop::details();
    let Some(d) = details.iter().find(|d| d.key == key) else { return format!("item {key:#x}") };
    let own = d.name.clone().unwrap_or_default();
    let parent = d.parent.and_then(|p| details.iter().find(|x| x.key == p)).and_then(|x| x.name.clone());
    match parent {
        Some(p) => format!("{own}: {p}"),
        None => own,
    }
}

/// The actions of item `item`'s page: its own purchase, then its own
/// actions' (the empire's supplies and upgrades).
fn actions(item: u32) -> Vec<Action> {
    let mut v = Vec::new();
    // On a page opened by a button (Customize), each action shows its text.
    let opened = shop::details().iter().any(|d| d.key == item && d.parent.is_some());
    let text = |key: u32| opened.then(|| shop::details().iter().find(|d| d.key == key).map(|d| d.about.clone())).flatten().filter(|t| !t.is_empty());
    for key in buttons(item) {
        // (A hidden action is not offered: a home's packs before it is his.)
        if key != item && shop::is_hidden(key) {
            continue;
        }
        // (A page a button opened has no button of its own: the home's
        // Customize page. A home's or an operation's own purchase stays.)
        if key == item && opened {
            continue;
        }
        let l = shop::live(key);
        let price = price_text(key);
        if l.disabled {
            // The item's own "Possédé": its price chip says it already.
            // (Also when its line would say the same twice: "Owned  Owned".)
            if key == item && (l.tag.is_none() || l.tag == l.button) {
                continue;
            }
            v.push(Action { key, label: l.button.clone().unwrap_or_default(), value: l.tag.clone(), enabled: false, detail: None });
            continue;
        }
        let label = l.button.clone().unwrap_or_else(|| match price.as_str() {
            "Gratuit" => "L'obtenir gratuitement".to_owned(),
            _ => "Acheter".to_owned(),
        });
        // (A free button says so in its label; a label with its price,
        // "Pay $11,000", has no chip repeating it.)
        let value = (!matches!(price.as_str(), "Possédé" | "Prix au paiement" | "Gratuit") && !label.contains(price.as_str())).then_some(price);
        v.push(Action { key, label, value, enabled: true, detail: text(key) });
    }
    v
}





/// The app's words for a state: "Possédé" is "Yours".
fn voice_word(s: &str) -> String {
    match s.strip_prefix("Possédé") {
        Some(rest) => format!("À toi{rest}"),
        None => s.to_owned(),
    }
}

/// Whether a notice reports a refusal (drawn as one).
fn refused(text: &str) -> bool {
    let t = text.to_lowercase();
    t.contains("not bought") || t.contains("failed") || t.contains("refused") || t.contains("not paid") || t.contains("not enough")
        // JuiceMarket's French notices.
        || ["non acheté", "refusé", "pas assez", "impossible", "n'a pas pu", "rien récupéré", "rien déposé", "rien retiré", "loyer non récupéré"].iter().any(|w| t.contains(w))
}

/// `text` with every "$<digits>" given thousands commas (the shop's status
/// lines write "$24500").
fn commas(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(at) = rest.find('$') {
        out.push_str(&rest[..at]);
        let digits: String = rest[at + 1..].chars().take_while(char::is_ascii_digit).collect();
        match digits.parse::<u64>() {
            Ok(v) if !digits.is_empty() => out.push_str(&money(v)),
            _ => out.push('$'),
        }
        rest = &rest[at + 1 + digits.len()..];
    }
    out.push_str(rest);
    out
}

/// Opens the app on its first page.
pub(super) fn open() {
    with(|a| {
        a.open = true;
        a.lot = Default::default();
        a.level = Level::Home;
        a.repeat = None;
        // Whatever is held now (the A that opened the app) is not a press
        // in the app until let go (run 236: it opened the first group).
        a.held = u32::MAX;
        a.status_seen = shop::status_numbered().0;
        a.notice = None;
    });
    *AT.lock().unwrap_or_else(|e| e.into_inner()) = groups(false).first().map_or(String::new(), |g| g.name.clone());
    tracing::info!("phone shop: opened on the phone's screen");
    redraw();
}

pub(super) fn close() {
    let was = with(|a| std::mem::replace(&mut a.open, false));
    if was {
        tracing::info!("phone shop: closed");
    }
    redraw();
}

/// The phone's vehicle app came or went: true if the app takes care of the
/// shop's entry (its icon on the home screen), so the panel's hint is not
/// wanted in My Vehicles.
pub(super) fn hint(_phone: bool) -> bool {
    usable()
}

/// Whether Y opens the app now: on the phone's home screen.
pub(super) fn on_home() -> bool {
    shop::screen() == shop::Screen::Home
}

// ---------------------------------------------------------------------------
// The title's cursor on the home screen, and our icon chosen with the d-pad.
//
// The title keeps its cursor to itself (the screen's read-back did not show
// it, runs 227-230), so it is followed from the pad (dead reckoning): the
// slot it starts on when the home screen opens, every d-pad press (and the
// left stick, as the menu reads it) moved by the title's own grid rules, set
// again whenever the home screen opens an app the slot of which is known.
// It can go wrong if the title drops a press (while its screen animates),
// if the stick crosses the title's threshold but not ours or the other way,
// or if something else moves the cursor; it is right again at the next app
// opened from the home screen or the next time the phone is taken out.

/// The slots (row by row, four to a row) of the title's apps with known
/// screens: WhatUp, My Vehicles, Camera, Settings (shopphonepage.rs logs).
const KNOWN_APPS: [(u32, u8); 4] = [(0xface_6fbe, 0), (0x824b_06cf, 1), (0xafa5_c049, 4), (0x5069_a1d9, 13)];
/// The title's apps on the home screen (14: three rows of four, two).
const SLOTS: u8 = 14;
/// Where the cursor stands when the home screen opens from away.
const START_SLOT: u8 = 0;
/// Our icon's place: row 4, column 3 (slot 14 of a full grid). From the
/// last app (13) RIGHT, from the app above (10) DOWN reach it.
const LEFT_OF_OURS: u8 = 13;
const ABOVE_OURS: u8 = 10;

struct Track {
    /// The title's cursor, if known.
    slot: Option<u8>,
    /// The screen last seen.
    screen: shop::Screen,
    /// App screens met on the home screen and the slot they were opened
    /// from (learned when A opened them).
    learned: Vec<(u32, u8)>,
    /// When A was last pressed on the home screen.
    a_at: Option<Instant>,
    /// Our icon is chosen: the title's slot whose ring is hidden.
    ours: Option<u8>,
}

static TRACK: std::sync::Mutex<Track> = std::sync::Mutex::new(Track { slot: None, screen: shop::Screen::Away, learned: Vec::new(), a_at: None, ours: None });

fn track<R>(f: impl FnOnce(&mut Track) -> R) -> R {
    f(&mut TRACK.lock().unwrap_or_else(|e| e.into_inner()))
}

/// The title's own move from `slot` on a d-pad direction (its grid rules,
/// measured from its focus messages in run 237: RIGHT at a row's end goes on
/// to the next row's first app; LEFT and UP at the first app stay; DOWN where
/// nothing is below goes to the last app of the row below, and stays on the
/// last row).
fn game_move(slot: u8, dir: u32) -> u8 {
    let row = slot / 4;
    match dir {
        RIGHT if slot + 1 < SLOTS => slot + 1,
        LEFT if slot > 0 => slot - 1,
        UP if row > 0 => slot - 4,
        DOWN if slot + 4 < SLOTS => slot + 4,
        DOWN if row + 1 < (SLOTS + 3) / 4 => SLOTS - 1,
        _ => slot,
    }
}

/// The presses that take the title's cursor from `from` to `to` (its own
/// rules, shortest first), if any.
fn path(from: u8, to: u8) -> Vec<u32> {
    let mut seen = [None::<(u8, u32)>; SLOTS as usize];
    let mut queue = std::collections::VecDeque::from([from]);
    seen[usize::from(from)] = Some((from, 0));
    while let Some(s) = queue.pop_front() {
        if s == to {
            break;
        }
        for dir in [UP, DOWN, LEFT, RIGHT] {
            let n = game_move(s, dir);
            if seen[usize::from(n)].is_none() {
                seen[usize::from(n)] = Some((s, dir));
                queue.push_back(n);
            }
        }
    }
    let mut out = Vec::new();
    let mut at = to;
    while at != from {
        let Some((prev, dir)) = seen[usize::from(at)] else { return Vec::new() };
        out.push(dir);
        at = prev;
    }
    out.reverse();
    out
}

/// The title's cursor now: read back from the screen (`LARP_SHOP_PHONE_CURSOR=1`)
/// or followed from the pad.
pub(super) fn cursor() -> Option<u8> {
    if screen::cursor_reading() {
        return screen::home_cursor().map(|s| s as u8);
    }
    track(|t| t.slot)
}

/// Whether our icon is chosen, and the title's slot whose ring is hidden.
pub(super) fn chosen() -> Option<u8> {
    track(|t| t.ours)
}

/// Whether the d-pad reaches our icon (`LARP_SHOP_PHONE_DPAD`, on unless 0).
fn dpad() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    // (Not while the shop is a real app in the grid: the title's own cursor
    // reaches it then.)
    *ON.get_or_init(|| std::env::var("LARP_SHOP_PHONE_DPAD").as_deref() != Ok("0")) && !shop::grid_app()
}

/// VISE can consume the next app's focus message. A must never reopen
/// PandaMart once its native tile has lost focus.
pub(super) fn release_tile(old: u8) {
    track(|t| {
        if t.slot == Some(old) {
            t.slot = None;
        }
    });
    DIRTY.store(true, std::sync::atomic::Ordering::Release);
}

/// Whether the title's cursor is on the shop as a real grid app.
fn on_grid_app() -> bool {
    shop::grid_slot().is_some_and(|slot| cursor() == Some(slot))
}

fn choose(ring_off: Option<u8>) {
    track(|t| t.ours = ring_off);
    with(|a| a.selected = ring_off.is_some());
    DIRTY.store(true, std::sync::atomic::Ordering::Release);
    redraw();
}

/// What the home screen does with a press while the app is closed: true if
/// the press is ours (the title must not get it). Every press the title
/// gets moves the followed cursor. RIGHT on the last app or DOWN on the app
/// above our place chooses our icon (the title's ring is hidden where its
/// cursor stays); while it is chosen A (or Y) opens the app, LEFT and UP
/// give the choice back (the title's cursor taken to the app left of or
/// above our place, by presses given to it), B lets go and goes to the
/// title.
pub(super) fn home_press(pressed: u32) -> bool {
    if is_open() {
        return false;
    }
    if !usable() || !on_home() {
        if chosen().is_some() {
            choose(None);
        }
        return false;
    }
    if pressed & CONFIRM != 0 {
        track(|t| t.a_at = Some(Instant::now()));
    }
    // The shop as a real grid app: A on it opens the shop (the title never
    // gets that A: its script does not know the app).
    if pressed & CONFIRM != 0 && on_grid_app() {
        tracing::info!("phone shop: A on the shop in the grid");
        open();
        return true;
    }
    if !dpad() {
        return false;
    }
    if let Some(ring_off) = chosen() {
        if pressed & CONFIRM != 0 {
            tracing::info!("phone shop: A on the chosen icon");
            open();
            return true;
        }
        let back_to = if pressed & LEFT != 0 {
            Some(LEFT_OF_OURS)
        } else if pressed & UP != 0 {
            Some(ABOVE_OURS)
        } else {
            None
        };
        if let Some(to) = back_to {
            let moves = path(ring_off, to);
            tracing::info!("phone shop: the icon let go to slot {to} (the title's cursor on {ring_off}; {} presses given to it)", moves.len());
            if !moves.is_empty() {
                super::menu::give_presses(&moves);
                track(|t| t.slot = Some(to));
            }
            choose(None);
            return true;
        }
        if pressed & (DOWN | RIGHT) != 0 {
            // Nothing beyond or below our place: stay.
            return true;
        }
        if pressed & BACK != 0 {
            choose(None);
        }
        return false;
    }
    let Some(at) = cursor() else { return false };
    // (DOWN from the last app of the row above too: the title itself goes
    // to the last app of the row below from there, which is ours now.)
    if (pressed & RIGHT != 0 && at == LEFT_OF_OURS) || (pressed & DOWN != 0 && (at == ABOVE_OURS || at == ABOVE_OURS + 1)) {
        tracing::info!("phone shop: the icon chosen (from slot {at})");
        choose(Some(at));
        return true;
    }
    // The title's move.
    let mut s = at;
    for dir in [UP, DOWN, LEFT, RIGHT] {
        if pressed & dir != 0 {
            s = game_move(s, dir);
        }
    }
    if s != at {
        track(|t| t.slot = Some(s));
        tracing::debug!("phone shop: the title's cursor {at} -> {s}");
    }
    false
}

/// The title's UI told its script where the home screen's cursor is (one
/// message per move, run 237): the cursor is that, whatever was followed.
pub(crate) fn focused(slot: u8) {
    let (was, ours) = track(|t| (std::mem::replace(&mut t.slot, Some(slot)), t.ours));
    if was != Some(slot) {
        // (The shop's label follows the title's cursor onto the grid app.)
        if shop::grid_slot().is_some_and(|ours| was == Some(ours) || slot == ours) {
            DIRTY.store(true, std::sync::atomic::Ordering::Release);
        }
        if was.is_some() {
            tracing::debug!("phone shop: the title's cursor on {slot} (followed: {was:?})");
        }
        // Our icon chosen while the title's cursor went elsewhere (a move
        // we did not see): the choice is the title's again.
        if ours.is_some_and(|r| r != slot) {
            tracing::info!("phone shop: the title's cursor moved to {slot}; the icon let go");
            choose(None);
        }
    }
}

/// The followed cursor kept with what the phone shows (the screen changed).
fn follow_screen(now: shop::Screen) {
    track(|t| {
        let was = std::mem::replace(&mut t.screen, now);
        let slot_of = |h: u32, t: &Track| KNOWN_APPS.iter().chain(t.learned.iter()).find(|(k, _)| *k == h).map(|(_, s)| *s);
        match (was, now) {
            (shop::Screen::Away, shop::Screen::Home) => {
                t.slot = Some(START_SLOT);
                tracing::info!("phone shop: home screen open; the title's cursor taken as on slot {START_SLOT}");
            }
            (shop::Screen::App(h), shop::Screen::Home) => {
                if let Some(s) = slot_of(h, t) {
                    t.slot = Some(s);
                }
                tracing::info!("phone shop: back on the home screen from {h:#010x}; the title's cursor on {:?}", t.slot);
            }
            (shop::Screen::Home, shop::Screen::App(h)) => {
                let by_a = t.a_at.is_some_and(|at| at.elapsed() < Duration::from_millis(1500));
                match slot_of(h, t) {
                    Some(s) => {
                        if t.slot != Some(s) {
                            tracing::info!("phone shop: app {h:#010x} opened from slot {s}; the followed cursor said {:?} (set right)", t.slot);
                        }
                        t.slot = Some(s);
                    }
                    None if by_a => {
                        if let Some(s) = t.slot {
                            t.learned.push((h, s));
                            tracing::info!("phone shop: app {h:#010x} opened from slot {s} (learned)");
                        }
                    }
                    None => {}
                }
            }
            (_, shop::Screen::Away) => t.slot = None,
            _ => {}
        }
    });
}

/// The phone's page changed (the application's script thread): the app
/// closes if the phone went away or another screen came (a call), and the
/// icon follows; drawn at the input's next poll.
pub(crate) fn screen_changed() {
    let s = shop::screen();
    follow_screen(s);
    screen::watch(enabled() && s != shop::Screen::Away);
    if s != shop::Screen::Home && with(|a| a.open) {
        with(|a| a.open = false);
        tracing::info!("phone shop: closed (the phone shows {s:?})");
    }
    DIRTY.store(true, std::sync::atomic::Ordering::Release);
}

/// At every poll of the input: pages changed from the script thread are
/// drawn here, and the home-screen icon follows whether it is wanted.
/// Some (shown) when the icon changed.
pub(super) fn poll(_phone: bool) -> Option<bool> {
    screen::watch(enabled() && shop::screen() != shop::Screen::Away);
    // A settled copy of the screen (the cursor, a test's picture).
    screen::poll_readback();
    let dirty = DIRTY.swap(false, std::sync::atomic::Ordering::AcqRel);
    let on = usable() && on_home();
    let changed = with(|a| {
        if a.icon != on && !a.open {
            a.icon = on;
            Some(on)
        } else {
            None
        }
    });
    if dirty || changed.is_some() {
        redraw();
    }
    changed
}

/// The panel was asked for from the app (its "Text list" row): taken by
/// [`input`]'s caller.
static PANEL: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

impl App {
    // A held direction must not wrap the two Homes choices or cross
    // several tabs. Only scrolling a list repeats. A selection cancels
    // the repeat, including while the next page is opening.
    fn navigate(&mut self, held: u32, act: u32, now: Instant) -> u32 {
        if held & (BACK | CONFIRM) != 0 || self.level != Level::List {
            self.repeat = None;
            return act;
        }
        if act & (UP | DOWN | LEFT | RIGHT | PREV_PAGE | NEXT_PAGE) != 0 {
            self.repeat = match act & (UP | DOWN | LEFT | RIGHT | PREV_PAGE | NEXT_PAGE) {
                d @ (UP | DOWN) => Some((d, now, now + REPEAT_AFTER)),
                _ => None,
            };
            return act;
        }
        if let Some((d, since, at)) = self.repeat {
            if held & d == 0 {
                self.repeat = None;
            } else if now >= at {
                let every = if now.duration_since(since) >= FAST_AFTER { REPEAT_FAST } else { REPEAT_EVERY };
                self.repeat = Some((d, since, now + every));
                return d;
            }
        }
        act
    }
}

#[cfg(test)]
mod navigation_tests {
    use super::*;

    #[test]
    fn one_move_per_tab_or_home_choice_even_if_held() {
        let mut app = App::default();
        let now = Instant::now();
        for dir in [RIGHT, LEFT, DOWN, UP] {
            assert_eq!(app.navigate(dir, dir, now), dir);
            assert_eq!(app.navigate(dir, 0, now + Duration::from_secs(2)), 0);
        }
    }

    #[test]
    fn list_scroll_waits_and_stops_when_the_user_selects_a_row() {
        let mut app = App { level: Level::List, ..Default::default() };
        let now = Instant::now();
        assert_eq!(app.navigate(DOWN, DOWN, now), DOWN);
        assert_eq!(app.navigate(DOWN, 0, now + Duration::from_millis(400)), 0);
        assert_eq!(app.navigate(DOWN, 0, now + REPEAT_AFTER), DOWN);
        assert_eq!(app.navigate(DOWN | CONFIRM, CONFIRM, now + FAST_AFTER), CONFIRM);
        assert_eq!(app.navigate(DOWN, 0, now + FAST_AFTER + REPEAT_EVERY), 0);
    }
}

/// Pad input while the app is open: `held` the actions held now. True if
/// the app asks for the old panel instead (it closed itself).
pub(super) fn input(held: u32) -> bool {
    // A second A within this of the last is taken as the pad's chatter, not
    // a press: the owner's first play, 2026-12-12, had three asks for one
    // lounge table 50 and 44 ms apart from a real controller (a person
    // cannot press that fast). Three taps half a second apart still count.
    const CONFIRM_GAP: Duration = Duration::from_millis(250);
    static LAST_CONFIRM: std::sync::Mutex<Option<Instant>> = std::sync::Mutex::new(None);
    let now = Instant::now();
    let act = with(|a| {
        let pressed = held & !a.held;
        a.held = held;
        let mut act = pressed;
        if act & CONFIRM != 0 {
            let mut last = LAST_CONFIRM.lock().unwrap_or_else(|e| e.into_inner());
            if last.is_some_and(|t| now.duration_since(t) < CONFIRM_GAP) {
                tracing::info!("phone shop: A again {} ms after the last: not a press", last.map_or(0, |t| now.duration_since(t).as_millis()));
                act &= !CONFIRM;
            } else {
                *last = Some(now);
            }
        }
        a.navigate(held, act, now)
    });
    if act != 0 {
        act_on(act);
        redraw();
    } else if with(|a| a.notice.as_ref().is_some_and(|(_, at)| at.elapsed() > NOTICE_FOR)) {
        with(|a| a.notice = None);
        redraw();
    }
    PANEL.swap(false, std::sync::atomic::Ordering::AcqRel)
}

/// `at` moved by the act on a list of `n` (up/down wrap; page jumps stop
/// at the ends).
fn moved(at: usize, n: usize, act: u32) -> usize {
    if n == 0 {
        return 0;
    }
    if act & UP != 0 {
        (at + n - 1) % n
    } else if act & DOWN != 0 {
        (at + 1) % n
    } else if act & (LEFT | PREV_PAGE) != 0 {
        at.saturating_sub(PAGE_ROWS)
    } else if act & (RIGHT | NEXT_PAGE) != 0 {
        (at + PAGE_ROWS).min(n - 1)
    } else {
        at
    }
}

fn act_on(act: u32) {
    let by_price = with(|a| a.by_price);
    let groups = groups(by_price);
    let mut close_now = false;
    let moves = UP | DOWN | LEFT | RIGHT | PREV_PAGE | NEXT_PAGE;
    with(|a| {
        if lotpage::act(a, act) { return; }
        let at_text;
        match a.level {
            Level::Home => {
                // JuiceMarket's grid: one tile a tab (`a.tab`), then the price
                // switch and the full list under it (`a.home_at` 1 and 2; 0 is
                // the grid). The arrows move in the grid, LB/RB step through it.
                let dir = if act & UP != 0 { Some(Dir::Up) } else if act & DOWN != 0 { Some(Dir::Down) } else if act & LEFT != 0 { Some(Dir::Left) } else if act & RIGHT != 0 { Some(Dir::Right) } else { None };
                if act & PREV_PAGE != 0 {
                    a.tab = (a.tab + TABS.len() - 1) % TABS.len();
                    a.home_at = 0;
                } else if act & NEXT_PAGE != 0 {
                    a.tab = (a.tab + 1) % TABS.len();
                    a.home_at = 0;
                } else if let Some(dir) = dir {
                    if a.home_at == 0 {
                        let to = grid_move(a.tab, TABS.len(), GRID_COLS, dir);
                        if to == a.tab && dir == Dir::Down {
                            a.home_at = 1;
                        }
                        a.tab = to;
                    } else if dir == Dir::Up {
                        a.home_at -= 1;
                    } else if dir == Dir::Down {
                        a.home_at = (a.home_at + 1).min(HOME_EXTRAS);
                    }
                } else if act & CONFIRM != 0 && a.home_at == 1 {
                    shop::set_free(!shop::free());
                } else if act & CONFIRM != 0 && a.home_at == 2 {
                    PANEL.store(true, std::sync::atomic::Ordering::Release);
                    close_now = true;
                } else if act & CONFIRM != 0 {
                    let shown = on_tab(&groups, a.tab);
                    match shown.first() {
                        Some(&g) => {
                            a.group = g;
                            a.list_at = 1;
                            a.level = Level::List;
                        }
                        None => {
                            let why = if TABS[a.tab].0 == "Drogue" { "Achète d'abord une entreprise : les opérations apparaîtront ici." } else { "Rien en vente ici pour le moment." };
                            a.notice = Some((why.to_owned(), Instant::now()));
                        }
                    }
                } else if act & BACK != 0 {
                    close_now = true;
                }
                let tab = TABS[a.tab].0;
                at_text = match a.home_at {
                    1 => "price".to_owned(),
                    2 => "text list".to_owned(),
                    _ => tab.to_owned(),
                };
            }
            Level::List => {
                let Some(g) = groups.get(a.group) else {
                    a.level = Level::Home;
                    return;
                };
                // Row 0 sorts; the items follow. LB/RB: the next shelf of the
                // same tile (Voitures, Motos...), when it has more than one.
                let n = g.items.len() + 1;
                a.list_at = a.list_at.min(n - 1);
                let shelves = on_tab(&groups, tab_of(&g.name));
                let at_shelf = shelves.iter().position(|&i| i == a.group);
                if act & (PREV_PAGE | NEXT_PAGE) != 0 && shelves.len() > 1 && at_shelf.is_some() {
                    let k = at_shelf.unwrap_or(0);
                    let k = if act & PREV_PAGE != 0 { (k + shelves.len() - 1) % shelves.len() } else { (k + 1) % shelves.len() };
                    a.group = shelves[k];
                    a.list_at = 1;
                } else if act & moves != 0 {
                    a.list_at = moved(a.list_at, n, act);
                } else if act & CONFIRM != 0 && a.list_at == 0 {
                    a.by_price = !a.by_price;
                } else if act & CONFIRM != 0 {
                    if let Some(&(key, _)) = g.items.get(a.list_at - 1) {
                        a.item = key;
                        a.item_at = 0;
                        a.level = Level::Item;
                    }
                } else if act & BACK != 0 {
                    a.level = Level::Home;
                    a.home_at = 0;
                }
                let g = groups.get(a.group).unwrap_or(g);
                at_text = if a.list_at == 0 { "sort".to_owned() } else { g.items.get(a.list_at - 1).map_or(String::new(), |i| i.1.clone()) };
            }
            Level::Item => {
                // The cursor moves over the buttons only.
                let live: Vec<Action> = actions(a.item).into_iter().filter(|x| x.enabled).collect();
                if !live.is_empty() {
                    a.item_at = a.item_at.min(live.len() - 1);
                }
                if act & (UP | DOWN) != 0 && !live.is_empty() {
                    a.item_at = moved(a.item_at, live.len(), act & (UP | DOWN));
                } else if act & CONFIRM != 0 && live.get(a.item_at).is_some_and(|x| x.key != a.item && opens(x.key)) {
                    // A button with a page of its own (Customize) opens it.
                    let to = live[a.item_at].key;
                    a.came_from.push((a.item, a.item_at));
                    a.item = to;
                    a.item_at = 0;
                } else if act & CONFIRM != 0 {
                    if let Some(x) = live.get(a.item_at) {
                        let name = groups.iter().flat_map(|g| &g.items).find(|i| i.0 == a.item).map_or_else(|| title_of(a.item), |i| i.1.clone());
                        shop::ask(x.key);
                        let what = match &x.value {
                            Some(v) => format!("{} pour {v}", x.label.to_lowercase()),
                            None => x.label.to_lowercase(),
                        };
                        a.notice = Some((format!("{name} : {what}…"), Instant::now()));
                        tracing::info!("phone shop: asked for {name} ({:#x}): {}", x.key, x.label);
                    }
                } else if act & BACK != 0 {
                    match a.came_from.pop() {
                        Some((item, at)) => {
                            a.item = item;
                            a.item_at = at;
                        }
                        None => a.level = Level::List,
                    }
                }
                at_text = groups.iter().flat_map(|g| &g.items).find(|i| i.0 == a.item).map_or_else(|| title_of(a.item), |i| i.1.clone());
            }
        }
        // Report the selection after changing levels. A newly opened list
        // already has its first item selected, even if no arrow was pressed.
        let at_text = if a.level == Level::List && a.list_at > 0 {
            groups.get(a.group).and_then(|g| g.items.get(a.list_at - 1)).map_or(at_text, |i| i.1.clone())
        } else {
            at_text
        };
        tracing::info!("phone shop: at {at_text} ({:?})", a.level);
        *AT.lock().unwrap_or_else(|e| e.into_inner()) = at_text;
    });
    if close_now {
        close();
    }
}

/// A page change waits for the input's next poll ([`poll`]).
static DIRTY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// The shop's status, prices or live state changed (on the title's script
/// thread): shown, if the app is open, at the input's next poll.
pub(crate) fn refresh() {
    let (number, text) = shop::status_numbered();
    let changed = with(|a| {
        if a.open && number != a.status_seen && !text.is_empty() {
            a.status_seen = number;
            a.notice = Some((commas(&text), Instant::now()));
            tracing::info!("phone shop: notice: {text}");
            true
        } else {
            a.open
        }
    });
    if changed {
        DIRTY.store(true, std::sync::atomic::Ordering::Release);
    }
}

/// The page for the app as it stands, given to the phone's screen (or
/// taken away).
fn redraw() {
    let by_price = with(|a| a.by_price);
    let groups = groups(by_price);
    let details = shop::details();
    let cash = shop::money_now().map(|m| money(m.max(0) as u64));
    let page = with(|a| {
        if a.notice.as_ref().is_some_and(|(_, at)| at.elapsed() > NOTICE_FOR) {
            a.notice = None;
        }
        if !a.open {
            // The app's icon in the home screen's empty place, with a "Y".
            // The title's ring on our grid app is its own; we add the label.
            let home_slot = shop::grid_slot();
            let grid = home_slot.is_some();
            let ring_off = if grid { None } else { chosen() };
            let selected = if grid { cursor() == home_slot } else { ring_off.is_some() };
            return (a.icon && on_home()).then(|| Page { title: "JuiceMarket".into(), home_icon: true, home_slot, home_selected: selected, ring_off, game_ring: grid, no_badge: grid || dpad(), ..Page::default() });
        }
        let notice = a.notice.as_ref().map(|(t, _)| t.clone());
        let notice_refused = notice.as_deref().is_some_and(refused);
        if a.lot.open { return Some(lotpage::page(a, cash, notice, notice_refused)); }
        let page = match a.level {
            Level::Home => {
                // JuiceMarket's grid: one tile a tab, with its icon and the
                // number of listings in its groups; the price switch and the
                // full list under it.
                let mut rows: Vec<Row> = TABS
                    .iter()
                    .enumerate()
                    .map(|(t, (name, _))| {
                        let n: usize = on_tab(&groups, t).iter().map(|&g| groups[g].items.len()).sum();
                        Row { detail: Some(if n == 1 { "1 article".to_owned() } else { format!("{n} articles") }), ..Row::item(Some(TAB_ICONS[t]), *name) }
                    })
                    .collect();
                rows.push(Row { value: Some(if shop::free() { "Gratuit".into() } else { "Du jeu".into() }), detail: Some("A pour changer".into()), ..Row::item(None, "Prix") });
                rows.push(Row { detail: Some("Tous les articles sur une page".into()), more: true, ..Row::item(None, "Liste complète") });
                let chosen = if a.home_at == 0 { a.tab } else { TABS.len() + a.home_at - 1 };
                Page {
                    title: "JuiceMarket".into(),
                    back: true,
                    back_to: Some("Téléphone".into()),
                    chosen: Some(chosen.min(rows.len() - 1)),
                    rows,
                    notice,
                    notice_refused,
                    money: cash,
                    layout: Layout::Grid { cols: GRID_COLS as u8 },
                    hints: Some(hints(Screen::Home).into()),
                    ..Page::default()
                }
            }
            Level::List => {
                let g = groups.get(a.group)?;
                let mut rows = vec![Row { value: Some(if a.by_price { "Par prix".into() } else { "De A à Z".into() }), ..Row::item(None, "Tri") }];
                rows.extend(g.items.iter().map(|(key, name)| {
                    let live = shop::live(*key);
                    let price = price_text(*key);
                    // "Possédé" as a second line ("Possédé" in the price chip
                    // already says it): no badge beside the name.
                    let owned = live.tag.clone().filter(|_| price != "Possédé").map(|t| voice_word(&t));
                    let thumb = details.iter().find(|d| d.key == *key).and_then(|d| d.picture.clone()).filter(|p| p.exists());
                    // "Yours" faint at the right, not a price.
                    let (value, tag) = if price.starts_with("Possédé") { (None, Some(voice_word(&price))) } else { (Some(price), None) };
                    Row { value, tag, detail: owned, thumb, ..Row::item(None, name.clone()) }
                }));
                if g.items.is_empty() {
                    rows.push(Row { detail: Some("Rien en vente ici pour le moment.".into()), ..Row::of(RowKind::Note, None, "") });
                }
                let n = g.items.len();
                let kicker = Some(if n == 1 { "1 article".to_owned() } else { format!("{n} articles") });
                // The tile's other shelves as tabs (LB/RB), when it has more than one.
                let shelves = on_tab(&groups, tab_of(&g.name));
                let (tabs, tab) = if shelves.len() > 1 { (shelves.iter().map(|&i| groups[i].name.clone()).collect(), shelves.iter().position(|&i| i == a.group).unwrap_or(0)) } else { (Vec::new(), 0) };
                let has_tabs = !tabs.is_empty();
                Page { title: g.name.clone(), back: true, back_to: Some("JuiceMarket".into()), kicker, chosen: Some(a.list_at.min(rows.len() - 1)), rows, notice, notice_refused, tabs, tab, hints: Some(hints(Screen::List { tabs: has_tabs }).into()), money: cash, ..Page::default() }
            }
            Level::Item => {
                let name = groups.iter().flat_map(|g| &g.items).find(|i| i.0 == a.item).map_or_else(|| title_of(a.item), |i| i.1.clone());
                let d = details.iter().find(|d| d.key == a.item);
                let live = shop::live(a.item);
                let mut about = d.map_or_else(String::new, |d| d.about.clone());
                // Short "Label: value." lines are lines of state; the rest
                // go with the text.
                let mut states: Vec<(String, String)> = Vec::new();
                for line in &live.lines {
                    let short = line.trim_end_matches('.');
                    match short.split_once(": ") {
                        Some((label, value)) if !value.contains(". ") && value.len() <= 28 && label.len() <= 24 => states.push((label.to_owned(), value.to_owned())),
                        // (Not a sentence the text already has: run 1092, a
                        // business's "Hold Y at its door to collect them." twice.)
                        _ if about.to_lowercase().contains(&short.to_lowercase()) => {}
                        _ => {
                            about.push(' ');
                            about.push_str(line);
                        }
                    }
                }
                let price = price_text(a.item);
                let all = actions(a.item);
                // (A price a button's label says, "Pay $11,000", is not shown
                // again at the top: the price once.)
                // (Nor when the item's own button is there: "Buy  $6,000,000",
                // "L'obtenir gratuitement". Run 1091 showed the price twice.)
                let on_button = all.iter().any(|x| x.enabled && (x.key == a.item || x.label.contains(price.as_str())));
                // (An owned item whose text already says it is his has no
                // "Yours" row as well.)
                let says_owned = price.starts_with("Possédé") && (about.contains(" is yours") || about.contains("You own") || about.contains("est à toi") || about.contains("Ceci est à toi") || about.contains("Tu en possèdes"));
                // (An owned vehicle's count is in its lines.)
                // The serif sales line, then the facts: the price (when no
                // button says it), the item's own lines, and for a home the
                // previous owner.
                let group_name = d.map_or(String::new(), |d| d.group.clone());
                let about_lc = about.to_lowercase();
                // JuiceMarket's sheet: the price large under the photo, the
                // facts as chips, the buttons (the first one the main action),
                // then the text and the remaining facts.
                let repeated = states.iter().any(|(_, v)| *v == price);
                let money_like = price.contains('$') || matches!(price.as_str(), "Gratuit" | "Prix au paiement");
                // (On the sheet the price shows large even with a Buy button:
                // the button then says only "Acheter".)
                let show_price = !says_owned && !repeated && group_name != "Pots-de-vin" && !(on_button && !money_like);
                let big_price = (show_price && money_like).then(|| price.clone());
                let mut facts: Vec<(String, String)> = Vec::new();
                if show_price && !money_like {
                    let label = if group_name == "Gardes du corps" { "En service" } else { "Statut" };
                    facts.push((label.to_owned(), voice_word(&price)));
                }
                facts.extend(states.iter().map(|(l, v)| (l.clone(), voice_word(v))));
                let chip_list = chips(&facts, None);
                let mut rows: Vec<Row> = Vec::new();
                let enabled: Vec<&Action> = all.iter().filter(|x| x.enabled).collect();
                for x in &enabled {
                    let value = x.value.clone().filter(|v| big_price.as_deref() != Some(v.as_str()));
                    rows.push(Row { value, ..Row::of(RowKind::Button, None, x.label.clone()) });
                }
                // What the chosen button does (a fixture, an upgrade), under the buttons.
                if let Some(text) = enabled.get(a.item_at.min(enabled.len().saturating_sub(1))).and_then(|x| x.detail.clone()) {
                    rows.push(Row { detail: Some(text), ..Row::of(RowKind::Note, None, "") });
                }
                if !about.trim().is_empty() {
                    rows.push(Row { detail: Some(about), ..Row::of(RowKind::Note, None, "") });
                }
                for (label, value) in facts.iter().skip(chip_list.len()) {
                    rows.push(Row { value: Some(value.clone()), ..Row::of(RowKind::State, None, label.clone()) });
                }
                if group_name == "Maisons" && d.is_some_and(|d| d.parent.is_none()) {
                    rows.push(Row { value: Some("Injoignable".into()), ..Row::of(RowKind::State, None, "Ancien propriétaire") });
                }
                for (label, value, most, text) in &live.bars {
                    rows.push(Row { value: Some(text.clone()), fill: if *most == 0 { 0.0 } else { *value as f32 / *most as f32 }, ..Row::of(RowKind::Bar, None, label.clone()) });
                }
                for x in all.iter().filter(|x| !x.enabled) {
                    // (A state the text already says is not said again.)
                    let value = x.value.as_deref().map(voice_word);
                    if value.as_deref().is_some_and(|v| !v.contains('$') && about_lc.contains(&v.to_lowercase())) {
                        continue;
                    }
                    let label = if x.label == name { "Statut".to_owned() } else { voice_word(&x.label) };
                    rows.push(Row { value, ..Row::of(RowKind::State, None, label) });
                }
                let chosen = (!enabled.is_empty()).then(|| a.item_at.min(enabled.len() - 1));
                let buy = enabled.first().is_some_and(|x| x.key == a.item);
                // "Article 3 sur 9 · Maisons": its place in its group's list.
                let kicker = groups.iter().find_map(|g| g.items.iter().position(|i| i.0 == a.item).map(|at| format!("Article {} sur {} \u{b7} {}", at + 1, g.items.len(), g.name)))
                    .or_else(|| (!group_name.is_empty()).then(|| group_name.clone()));
                // (A page a button opened goes back to its owner's page, named.)
                let parent_name = d.and_then(|d| d.parent).map(|p| groups.iter().flat_map(|g| &g.items).find(|i| i.0 == p).map_or_else(|| title_of(p), |i| i.1.clone()));
                let back_to = parent_name.or_else(|| groups.iter().find(|g| g.items.iter().any(|i| i.0 == a.item)).map(|g| g.name.clone())).or_else(|| Some("Retour".into()));
                Page {
                    title: name,
                    back: true,
                    back_to,
                    kicker,
                    chosen,
                    rows,
                    picture: d.and_then(|d| d.picture.clone()),
                    notice,
                    notice_refused,
                    money: cash,
                    layout: Layout::Sheet,
                    big_price,
                    chips: chip_list,
                    hints: Some(hints(Screen::Sheet { buy }).into()),
                    ..Page::default()
                }
            }
        };
        Some(page)
    });
    match page {
        Some(page) => screen::show(page),
        None => screen::hide(),
    }
}
