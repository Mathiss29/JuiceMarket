//! The shop page of the mods-folder DLL: the Vehicles page of larp's menu
//! (crates\larp-hle\src\settings\menu.rs), with the same keys, rules and
//! text, without larp's settings pages. Drawn by `crate::overlay`; driven
//! by `crate::input` from the title's own pad reads.

use std::sync::Mutex;
use std::time::{Duration, Instant};

use super::{phoneapp, shop};

// Moving off the extra grid slot can require a short path of d-pad
// presses. Keep release gaps so the title sees separate moves.
static MOVES: Mutex<(Vec<u32>, Option<Instant>)> = Mutex::new((Vec::new(), None));
pub(super) fn give_presses(moves: &[u32]) {
    *MOVES.lock().unwrap_or_else(|e| e.into_inner()) = (moves.to_vec(), Some(Instant::now()));
}

pub(crate) fn navigation() -> Option<u32> {
    let mut state = MOVES.lock().unwrap_or_else(|e| e.into_inner());
    if !phoneapp::on_home() { state.1 = None; }
    let ms = state.1?.elapsed().as_millis();
    if let Some(&dir) = state.0.get((ms / 160) as usize) {
        Some(if ms % 160 < 80 { dir } else { 0 })
    } else { state.1 = None; None }
}
use crate::overlay::{self, Band, Panel, Row, Span, Tone};

pub const UP: u32 = 1;
pub const DOWN: u32 = 2;
pub const LEFT: u32 = 4;
pub const RIGHT: u32 = 8;
pub const CONFIRM: u32 = 0x10;
pub const BACK: u32 = 0x20;
pub const PREV_PAGE: u32 = 0x40;
pub const NEXT_PAGE: u32 = 0x80;
/// Opens the shop page while the phone shows its vehicle app.
pub const SHOP_KEY: u32 = 0x200;
/// How long Y is held at a "Hold Y" line to act there (larp's DOOR_HOLD).
const DOOR_HOLD: Duration = Duration::from_millis(600);
/// A shorter press at such a line is given to the title on release, this long.
const TAP_GIVEN: Duration = Duration::from_millis(150);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Share {
    All,
    Nothing,
    NoY,
    WithY,
    Pad(u32),
}

const DIRECTIONS: u32 = UP | DOWN | LEFT | RIGHT;
const REPEAT_AFTER: Duration = Duration::from_millis(350);
const REPEAT_EVERY: Duration = Duration::from_millis(90);
const COLUMNS: u16 = 64;
const VISIBLE: usize = 14;
const LABEL_AT: u16 = 2;
const VALUE_AT: u16 = 34;
const STATUS_ROWS: usize = 4;

// The title may read its current pad followed by the previous sample.
// A replayed release must not re-arm a held press or move the native
// phone grid. The same current sample still drives normal held repeats.
#[derive(Default)]
struct PhoneReads {
    latest: u64,
    captured: bool,
    consumed_through: Option<u64>,
}

impl PhoneReads {
    fn history(&mut self, home: bool, stamp: u64) -> Option<Share> {
        if !home {
            *self = Self::default();
            return None;
        }
        if stamp < self.latest {
            return Some(if self.captured || self.consumed_through.is_some_and(|end| stamp <= end) {
                Share::Nothing
            } else {
                Share::All
            });
        }
        self.latest = stamp;
        None
    }

    fn finish(&mut self, open: bool, anything: bool) {
        // Consume the closing Back until release, then hand the grid
        // back immediately. The original pad binding remains authoritative.
        self.captured = open || (self.captured && anything);
        if self.captured {
            self.consumed_through = Some(self.latest);
        }
    }
}

static PHONE_KEYS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub(crate) fn phone_owns_keys() -> bool {
    PHONE_KEYS.load(std::sync::atomic::Ordering::Acquire) && phoneapp::on_home()
}

struct Menu {
    phone_reads: PhoneReads,
    open: bool,
    held: u32,
    repeat: Option<(u32, Instant)>,
    swallow: bool,
    note: Option<String>,
    at: usize,
    top: usize,
    sure: bool,
    door_since: Option<Instant>,
    door_fired: bool,
    tap_until: Option<Instant>,
}

static MENU: Mutex<Menu> = Mutex::new(Menu {
    phone_reads: PhoneReads { latest: 0, captured: false, consumed_through: None },
    open: false,
    held: 0,
    repeat: None,
    swallow: false,
    note: None,
    at: 0,
    top: 0,
    sure: false,
    door_since: None,
    door_fired: false,
    tap_until: None,
});

fn menu() -> std::sync::MutexGuard<'static, Menu> {
    MENU.lock().unwrap_or_else(|e| e.into_inner())
}

/// Drawn again if the page shows (the purchase's line changed).
pub fn refresh() {
    let m = menu();
    if m.open {
        show_shop(&m);
    }
}

/// The phone's vehicle app or a line came or went: the hint with it.
pub fn hint() {
    let m = menu();
    if !m.open {
        show_hint();
    }
}

fn show_hint() {
    let line = if phoneapp::on_home() && !phoneapp::is_open() {
        Some("Y   JuiceMarket".to_owned())
    } else if shop::phone() {
        Some("Y   La liste complète".to_owned())
    } else { shop::door().filter(|_| !shop::door_native()) };
    match line {
        Some(line) => {
            let columns = (line.chars().count() as u16 + 3).max(30);
            overlay::show(Panel { columns, rows: vec![Row { band: Band::Title, spans: vec![span(1, line, Tone::Heading)] }] });
        }
        None => overlay::hide(),
    }
}

// Keep the active phone on a single axis until the thumb returns
// towards centre. A noisy sample near the threshold is not a new tap.
fn phone_stick([x, y]: [f32; 2], previous: u32) -> u32 {
    for (strength, dir) in [(x, RIGHT), (-x, LEFT), (y, UP), (-y, DOWN)] {
        if previous & dir != 0 && strength > 0.35 {
            return dir;
        }
    }
    if x.abs().max(y.abs()) < 0.62 {
        0
    } else if x.abs() > y.abs() {
        if x > 0.0 { RIGHT } else { LEFT }
    } else if y > 0.0 { UP } else { DOWN }
}

/// Translate a current pad reading and consume only the controls used by the mod.
pub fn input(buttons: u32, anything: bool, stamp: u64, [x, y]: [f32; 2]) -> Share {
    let mut m = menu();
    let home = phoneapp::on_home();
    if let Some(share) = m.phone_reads.history(home, stamp) {
        return share;
    }
    let mut held = buttons;
    if home && phoneapp::is_open() {
        if buttons & DIRECTIONS == 0 {
            held |= phone_stick([x, y], m.held);
        }
    } else {
        for (on, action) in [(y > 0.5, UP), (y < -0.5, DOWN), (x < -0.5, LEFT), (x > 0.5, RIGHT)] {
            if on { held |= action; }
        }
    }
    let share = dispatch(&mut m, held, anything);
    if home {
        m.phone_reads.finish(phoneapp::is_open(), anything);
    }
    PHONE_KEYS.store(m.phone_reads.captured, std::sync::atomic::Ordering::Release);
    share
}

fn dispatch(m: &mut Menu, held: u32, anything: bool) -> Share {
    let pressed = held & !m.held;
    m.held = held;
    if let Some(action) = shop::valet::input(held, anything, m.open) {
        m.swallow = true;
        return Share::Pad(action);
    }
    shop::note_y(held & SHOP_KEY != 0);
    shop::note_b(held & BACK != 0);
    if !m.open && shop::chooser_on() {
        shop::note_chooser(pressed & (LEFT | RIGHT | CONFIRM | BACK));
        m.swallow = true;
        return Share::Nothing;
    }
    if phoneapp::poll(shop::phone()).is_some() && !m.open {
        show_hint();
    }
    if !m.open && phoneapp::is_open() {
        if phoneapp::input(held) {
            m.open = true;
            show_shop(m);
        } else if !phoneapp::is_open() {
            m.swallow = true;
            show_hint();
        }
        return Share::Nothing;
    }
    if !m.open && !m.swallow && pressed != 0 && phoneapp::on_home() && phoneapp::usable() && !shop::catalog().is_empty() {
        if pressed & SHOP_KEY != 0 || phoneapp::home_press(pressed) {
            if !phoneapp::is_open() && pressed & SHOP_KEY != 0 { phoneapp::open(); }
            overlay::start();
            overlay::hide();
            return Share::Nothing;
        }
    }
    if !m.open && pressed & SHOP_KEY != 0 && shop::phone() && !shop::catalog().is_empty() {
        m.open = true;
        m.swallow = false;
        show_shop(m);
        return Share::Nothing;
    }
    let now = Instant::now();
    let y = held & SHOP_KEY != 0;
    let mut share = Share::All;
    if !m.open && !shop::phone() && pressed & SHOP_KEY != 0 && shop::door_takes_y() {
        m.door_since = Some(now);
        m.door_fired = false;
    }
    if let (Some(since), true) = (m.door_since, y) {
        if !m.door_fired && shop::door_is_hold() && now.duration_since(since) >= DOOR_HOLD {
            m.door_fired = true;
            shop::press_door();
        }
        share = Share::NoY;
    } else if !y {
        if let Some(since) = m.door_since.take()
            && !m.door_fired
            && now.duration_since(since) < DOOR_HOLD
        {
            m.tap_until = Some(now + TAP_GIVEN);
            tracing::info!("menu: a tap of Y at a Hold Y line ({} ms) is given to the title", now.duration_since(since).as_millis());
        }
        m.door_fired = false;
    }
    if !m.open {
        if m.swallow && anything {
            return Share::Nothing;
        }
        m.swallow = false;
        if share == Share::All && m.tap_until.is_some_and(|t| now < t) {
            return Share::WithY;
        }
        return share;
    }
    let mut act = pressed;
    match m.repeat {
        _ if pressed & DIRECTIONS != 0 => {
            let d = pressed & DIRECTIONS;
            m.repeat = Some((d & d.wrapping_neg(), now + REPEAT_AFTER));
        }
        Some((d, _)) if held & d == 0 => m.repeat = None,
        Some((d, at)) if now >= at => {
            act |= d;
            m.repeat = Some((d, now + REPEAT_EVERY));
        }
        _ => {}
    }
    if act != 0 {
        act_on(m, act);
        if m.open {
            show_shop(m);
        }
    }
    Share::Nothing
}

fn close(m: &mut Menu) {
    m.open = false;
    m.repeat = None;
    m.note = None;
    m.swallow = true;
    show_hint();
}

/// Row 0 is the price; the catalogue's listed rows follow. A twice buys.
fn act_on(m: &mut Menu, act: u32) {
    let list = shop::listed();
    let n = list.len() + 1;
    m.at = m.at.min(n - 1);
    if m.sure {
        m.sure = false;
        if act & CONFIRM != 0
            && let Some(&e) = m.at.checked_sub(1).and_then(|i| list.get(i))
        {
            shop::want(e.key);
            m.note = Some(format!("{} : demandé.", shop::shown(e)));
        }
        return;
    }
    m.note = None;
    if act & UP != 0 {
        m.at = (m.at + n - 1) % n;
    } else if act & DOWN != 0 {
        m.at = (m.at + 1) % n;
    } else if act & CONFIRM != 0 && m.at == 0 {
        shop::set_free(!shop::free());
    } else if act & CONFIRM != 0 {
        m.sure = true;
    } else if act & BACK != 0 {
        close(m);
        return;
    }
    tracing::info!("menu shop: at {}", m.at.checked_sub(1).and_then(|i| list.get(i)).map_or("price", |e| e.name.as_str()));
    if m.at < m.top {
        m.top = m.at;
    } else if m.at >= m.top + VISIBLE {
        m.top = m.at + 1 - VISIBLE;
    }
}

fn span(column: u16, text: impl Into<String>, tone: Tone) -> Span {
    Span { column, text: text.into(), tone }
}

fn row(band: Band, spans: Vec<Span>) -> Row {
    Row { band, spans }
}

fn wrap(text: &str, width: usize) -> Vec<String> {
    let mut lines = vec![String::new()];
    for word in text.split_whitespace() {
        let line = lines.last_mut().expect("one line at least");
        if !line.is_empty() && line.len() + 1 + word.len() > width {
            lines.push(word.to_owned());
        } else {
            if !line.is_empty() {
                line.push(' ');
            }
            line.push_str(word);
        }
    }
    lines
}

fn show_shop(m: &Menu) {
    let list = shop::listed();
    let at = m.at.min(list.len());
    let mut rows = vec![row(Band::Title, vec![span(1, "Boutique de véhicules et de maisons", Tone::Heading), span(COLUMNS - 10, format!("{}/{}", at, list.len()), Tone::Dim)])];
    rows.push(row(Band::Rule, Vec::new()));
    for slot in 0..VISIBLE {
        let selected = m.top + slot == at;
        let band = if selected { Band::Selected } else { Band::Plain };
        if m.top + slot == 0 {
            let value = if shop::free() { "gratuit (quand le jeu le permet)" } else { "le prix du jeu" };
            rows.push(row(band, vec![span(LABEL_AT, "Prix", if selected { Tone::Heading } else { Tone::Text }), span(VALUE_AT, value, Tone::Value)]));
            continue;
        }
        let Some(&e) = list.get(m.top + slot - 1) else {
            rows.push(row(Band::Plain, Vec::new()));
            continue;
        };
        let mut spans = vec![span(LABEL_AT, shop::shown(e), if selected { Tone::Heading } else { Tone::Text })];
        if selected && m.sure {
            spans.push(span(VALUE_AT, "A de nouveau pour acheter", Tone::Value));
        }
        rows.push(row(band, spans));
    }
    rows.push(row(Band::Rule, Vec::new()));
    let mut lines = wrap(&shop::status_text(), (COLUMNS - 2) as usize);
    lines.resize(STATUS_ROWS, String::new());
    for line in lines.into_iter().take(STATUS_ROWS) {
        rows.push(row(Band::Plain, vec![span(1, line, Tone::Now)]));
    }
    rows.push(row(Band::Plain, vec![span(1, m.note.clone().unwrap_or_default(), Tone::Later)]));
    rows.push(row(Band::Rule, Vec::new()));
    rows.push(row(Band::Plain, vec![span(1, "Haut/Bas déplacer   A acheter ou changer   B fermer", Tone::Dim)]));
    overlay::show(Panel { columns: COLUMNS, rows });
}

#[cfg(test)]
mod phone_tests {
    use super::*;

    #[test]
    fn phone_stick_filters_drift_and_diagonal_chatter() {
        assert_eq!(phone_stick([0.51, -0.32], 0), 0);
        assert_eq!(phone_stick([0.75, -0.69], 0), RIGHT);
        assert_eq!(phone_stick([0.42, -0.68], RIGHT), RIGHT);
        assert_eq!(phone_stick([0.33, -0.21], RIGHT), 0);
        assert_eq!(phone_stick([0.1, -0.92], 0), DOWN);
    }

    #[test]
    fn previous_pad_release_cannot_rearm_held_confirm_or_directions() {
        let mut r = PhoneReads::default();
        assert_eq!(r.history(true, 100), None);
        r.finish(true, true);
        assert_eq!(r.history(true, 90), Some(Share::Nothing));
        assert_eq!(r.latest, 100);
        assert_eq!(r.history(true, 100), None); // keep ordinary timed repeats
        assert_eq!(r.history(true, 110), None);
        r.finish(true, false);
        assert!(r.captured);
        assert_eq!(r.history(true, 100), Some(Share::Nothing));
    }

    #[test]
    fn raw_keyboard_copy_stays_hidden_through_back_not_next_grid_press() {
        let mut r = PhoneReads::default();
        assert_eq!(r.history(true, 10), None);
        r.finish(false, true);
        assert!(!r.captured);
        assert_eq!(r.history(true, 20), None);
        r.finish(true, true);
        assert!(r.captured);
        assert_eq!(r.history(true, 30), None);
        r.finish(false, true);
        assert!(r.captured);
        assert_eq!(r.history(true, 40), None);
        r.finish(false, false);
        assert!(!r.captured);
        assert_eq!(r.history(true, 30), Some(Share::Nothing));
        assert_eq!(r.history(true, 50), None);
        r.finish(false, true);
        assert!(!r.captured);
        assert_eq!(r.history(true, 40), Some(Share::All));
    }

    #[test]
    fn another_screen_immediately_releases_phone_input() {
        let mut r = PhoneReads::default();
        assert_eq!(r.history(true, 100), None);
        r.finish(true, true);
        assert_eq!(r.history(false, 90), None);
        assert!(!r.captured);
        assert_eq!(r.history(true, 80), None);
    }
}
