//! Businesses that earn money (phone-mod stage B, 2026-12-11). The title has
//! no buyable businesses, so these are the mod's own, like its homes: real
//! places of the world (the title's own map blips there give each its place
//! and its name text), bought on the phone shop's page after the homes, with
//! takings that build up with the title's clock (`shopclock`, in-game
//! seconds since 1970) up to two in-game days, collected on foot at the
//! place with Y held ("Hold Y   Collect $12,400 from The Vault").
//!
//! Shared with the drug empire (merge of 2026-12-11): money moves only
//! through `shopmoney` (the title's own add request; why there), the state
//! is kept per story save by `modsave` (lines `b <key> <owned> <last>`), the
//! line at a spot goes through `shopprompt` (the nearest spot's line shows)
//! and the map blips through `shopmap`. Owning a business opens the empire
//! (`owns_any`).
//!
//! Everything here runs only with `LARP_SHOP=1` and on build 1794606036
//! (`shopnames::build_check`). Test switches (all optional; times as
//! `shopgoto::moment`, `w<s>` after the world began):
//! - `LARP_BUSINESS_BUY=<name part>@<t>[@free]|...`: asks the shop for that
//!   business then (as the menu would; `@free` with the free price).
//! - `LARP_BUSINESS_LOG=<every s>`: each business's state, the clock and the
//!   cash total that often.
//! - `LARP_BUSINESS_PROBE=<s>`: once, the cash item's costs, the cash stacks
//!   and the label texts, logged (read only).
//! - `LARP_BUSINESS_PRIVACY=<name part>@<t>|...`: its privacy row pressed
//!   then (open to private, or back).
//! - `LARP_BUSINESS_GIVE=<amount>@<t>`: that much income added (a test of
//!   the add; no business needed).
//! - `LARP_BUSINESS_SPOTPROBE=1|<name parts>`: collection spots measured.
//! - The clock: `shopclock` (`LARP_CLOCK_ADVANCE`, `LARP_BUSINESS_CLOCK`).

use crate::modaddr::Addr;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};

use larp_hle::settings::shop as menu;

use crate::shop::{call, children, joaat};
use crate::shopmoney::{Ask, money};
use crate::shopprompt::Source;

/// The businesses' and operations' upgrades (the effective figures).
#[path = "shopupgrades.rs"]
pub(crate) mod upgrades;

/// The kind of trade. The drug empire (shopempire.rs) is its own module;
/// this table holds the legal ones.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Tier {
    /// A legal business: bought on the phone, takings collected at its door.
    Legal,
}

/// One business: its key (ours, not an item of the title: the shop row's
/// key), its name, the place where the takings are collected (x, y, z of the
/// title's own blip there, heading to face when put there), the title's
/// text label of the place (for our blip's name), price and takings per
/// in-game day.
pub(crate) struct Business {
    pub(crate) key: u32,
    pub(crate) name: &'static str,
    pub(crate) kind: &'static str,
    pub(crate) spot: [f32; 4],
    pub(crate) label: u32,
    /// The price and takings a day (before upgrades): shopconfig's.
    pub(crate) price: crate::shopconfig::K,
    pub(crate) per_day: crate::shopconfig::K,
    pub(crate) tier: Tier,
    /// The map blip's place when it is not the collection spot (the club,
    /// whose takings wait at its bar inside: the blip at its entrance).
    pub(crate) blip: Option<[f32; 3]>,
    /// Whether its owner can make it private (a row on its page).
    pub(crate) privacy: bool,
}

impl Business {
    pub(crate) fn price(&self) -> u32 {
        crate::shopconfig::money(self.price)
    }

    pub(crate) fn per_day(&self) -> u32 {
        crate::shopconfig::money(self.per_day)
    }
}

/// "two days" (as the texts had it), "1 day", "14 days".
pub(crate) fn wait_days_text(days: i64) -> String {
    format!("{} {}", crate::shopconfig::word(days), if days == 1 { "jour" } else { "jours" })
}

const N: usize = 7;

/// The places are the title's own map blips (run 91's blip pool: place and
/// label of each); the spot is that blip point (The Vault: its door) or,
/// where that point is inside the building, the street-level point next to
/// it that `LARP_BUSINESS_SPOTPROBE` measured (run 105: the car wash 1 m,
/// Riverbank 5 m, Rusty Anchor 3 m, Vice Auto Customs 14.5 m from the blip
/// point; run 108, outside any interior: Bump & Grind 13.5 m, on the street
/// in front of it - its run 105 spot was in the shop's interior and the
/// player fell through, run 106), with the heading that faces it. Income
/// is 2.2 to 3.6 % of the price per in-game day.
pub(crate) static BUSINESSES: [Business; N] = [
    Business { key: joaat(b"larp_business_bump_and_grind_coffee"), name: "Bump & Grind Coffee", kind: "coffee shop", spot: [-1371.89, 786.62, 4.55, 30.0], label: 0x4bf3_07af, price: crate::shopconfig::K::BIZ_BUMP_PRICE, per_day: crate::shopconfig::K::BIZ_BUMP_DAY, tier: Tier::Legal, blip: None, privacy: false },
    Business { key: joaat(b"larp_business_ron_car_wash_salton"), name: "RON Car Wash - Salton", kind: "car wash", spot: [-1986.52, 197.81, 3.35, 165.0], label: 0x290b_13ef, price: crate::shopconfig::K::BIZ_WASH_PRICE, per_day: crate::shopconfig::K::BIZ_WASH_DAY, tier: Tier::Legal, blip: None, privacy: false },
    Business { key: joaat(b"larp_business_riverbank_waterside_bar"), name: "Riverbank Waterside Bar", kind: "bar", spot: [-1220.63, -125.60, 2.20, 285.0], label: 0xa2d0_9ceb, price: crate::shopconfig::K::BIZ_RIVERBANK_PRICE, per_day: crate::shopconfig::K::BIZ_RIVERBANK_DAY, tier: Tier::Legal, blip: None, privacy: false },
    Business { key: joaat(b"larp_business_the_rusty_anchor"), name: "The Rusty Anchor", kind: "Keys bar", spot: [-2245.72, -5276.69, 3.64, 15.0], label: 0x4d22_8969, price: crate::shopconfig::K::BIZ_ANCHOR_PRICE, per_day: crate::shopconfig::K::BIZ_ANCHOR_DAY, tier: Tier::Legal, blip: None, privacy: false },
    Business { key: joaat(b"larp_business_vice_auto_customs"), name: "Vice Auto Customs", kind: "car tuning shop", spot: [-1618.10, 397.96, 3.35, 210.0], label: 0x4af2_946e, price: crate::shopconfig::K::BIZ_CUSTOMS_PRICE, per_day: crate::shopconfig::K::BIZ_CUSTOMS_DAY, tier: Tier::Legal, blip: None, privacy: false },
    Business { key: joaat(b"larp_business_the_vault"), name: "The Vault", kind: "nightclub", spot: [-785.22, 487.56, 3.43, 0.0], label: 0x142b_7313, price: crate::shopconfig::K::BIZ_VAULT_PRICE, per_day: crate::shopconfig::K::BIZ_VAULT_DAY, tier: Tier::Legal, blip: None, privacy: false },
    // The strip club in Port Gellhorn (interior tw10_04_stp_1, STRETCH.md):
    // the takings wait at its bar inside (run 545/551: the floor at z 6.7,
    // a standing ped's place 1 m up); the blip at the game's own one at its
    // entrance (run 91: "Delights Cabaret", label 0x263e0d6a).
    Business { key: joaat(b"larp_business_delights_cabaret"), name: "Delights Cabaret", kind: "strip club", spot: [-6373.50, 3575.50, 7.72, 90.0], label: 0x263e_0d6a, price: crate::shopconfig::K::BIZ_CABARET_PRICE, per_day: crate::shopconfig::K::BIZ_CABARET_DAY, tier: Tier::Legal, blip: Some([-6361.54, 3588.88, 8.0]), privacy: true },
];

/// Where a business's takings are collected, for its texts.
pub(crate) fn collect_where(b: &Business) -> &'static str {
    if b.blip.is_some() { "au bar, à l'intérieur" } else { "devant sa porte" }
}

/// Takings wait at most this many in-game days (shopconfig's).
fn cap_days() -> i64 {
    crate::shopconfig::int(crate::shopconfig::K::TAKINGS_WAIT_DAYS)
}
const DAY: i64 = 86_400;

/// The map blip of an owned business (sprite of the title's "Bank" blips,
/// run 91: distinct from every place's own).
pub(crate) const SPRITE: u32 = 0x8a71_66bc;

/// The business whose name holds `query` (letters and digits only, any
/// case: "vault" finds "The Vault"), for the test switches.
pub(crate) fn named(query: &str) -> Option<&'static Business> {
    let norm = |s: &str| s.chars().filter(char::is_ascii_alphanumeric).map(|c| c.to_ascii_lowercase()).collect::<String>();
    let q = norm(query);
    (!q.is_empty()).then(|| BUSINESSES.iter().find(|b| norm(b.name).contains(&q))).flatten()
}

/// Whether `key` is one of the businesses.
pub(crate) fn is_business(key: u32) -> bool {
    BUSINESSES.iter().any(|b| b.key == key)
}

/// The privacy rows' keys: PRIVACY | the business's index (no item of the
/// title's database has these; the shop's other ranges: 0xe3e0_0000 the
/// empire, 0x5354_4100 the stash, 0x5041_0000 the packs).
const PRIVACY: u32 = 0x5052_5600;

/// Whether `key` is a business's privacy row.
pub(crate) fn is_privacy(key: u32) -> bool {
    key & !0xff == PRIVACY && BUSINESSES.get((key & 0xff) as usize).is_some_and(|b| b.privacy)
}

/// The privacy rows (one per business that has one), for the catalogue.
pub(crate) fn privacy_rows() -> Vec<menu::Entry> {
    (0..N).filter(|&i| BUSINESSES[i].privacy).map(|i| menu::Entry { key: PRIVACY | i as u32, name: format!("  {} : confidentialité", BUSINESSES[i].name) }).collect()
}

/// The phone app's description of a privacy row: its business's page, its
/// name, its text.
pub(crate) fn privacy_detail(key: u32) -> Option<(u32, String, String)> {
    is_privacy(key).then(|| {
        let b = &BUSINESSES[(key & 0xff) as usize];
        (b.key, "Confidentialité".to_owned(), format!("Ouvert : {} fonctionne normalement. Privé : les autres clients restent dehors pendant que tu es à l'intérieur. Les danseuses et le personnel du bar restent.", b.name))
    })
}

/// Whether the player owns the business with this key and has made it
/// private (shoprooms.rs keeps other customers out then).
pub(crate) fn is_private(key: u32) -> bool {
    let Some(i) = BUSINESSES.iter().position(|b| b.key == key) else { return false };
    STATE.try_lock().ok().and_then(|g| g.as_ref().map(|s| s.owned[i] && s.private[i])).unwrap_or(false)
}

/// Whether the player owns the business with this key (as last read).
pub(crate) fn owns(key: u32) -> bool {
    let Some(i) = BUSINESSES.iter().position(|b| b.key == key) else { return false };
    crate::modsave::ready() && STATE.try_lock().ok().and_then(|g| g.as_ref().map(|s| s.owned[i])).unwrap_or(false)
}

/// The privacy rows' live state (a button on owned businesses' pages) and
/// the keys to hide (businesses not owned).
pub(crate) fn privacy_live() -> (Vec<(u32, menu::Live)>, Vec<u32>) {
    let mut live = Vec::new();
    let mut hidden = Vec::new();
    let Ok(guard) = STATE.try_lock() else { return (live, hidden) };
    for i in (0..N).filter(|&i| BUSINESSES[i].privacy) {
        let key = PRIVACY | i as u32;
        match guard.as_ref() {
            Some(s) if s.owned[i] && crate::modsave::ready() => {
                let (tag, button) = if s.private[i] { ("Privé", "Ouvrir à tout le monde") } else { ("Ouvert", "Rendre privé") };
                live.push((key, menu::Live { tag: Some(tag.into()), button: Some(button.into()), price: Some("Gratuit".into()), ..Default::default() }));
            }
            _ => hidden.push(key),
        }
    }
    (live, hidden)
}

/// The menu asked for a privacy row: switched at once.
pub(crate) fn privacy_ask(key: u32) {
    if !is_privacy(key) {
        return;
    }
    let i = (key & 0xff) as usize;
    let b = &BUSINESSES[i];
    let mut guard = STATE.lock().unwrap_or_else(|e| e.into_inner());
    let Some(s) = guard.as_mut() else { return };
    if !s.owned[i] {
        menu::status(format!("Achète d'abord {}.", b.name));
        return;
    }
    s.private[i] = !s.private[i];
    tracing::info!("business: {} made {}", b.name, if s.private[i] { "private" } else { "open" });
    menu::status(if s.private[i] { format!("{} est privé. Les autres clients restent dehors pendant que tu es à l'intérieur.", b.name) } else { format!("{} est de nouveau ouvert à tout le monde.", b.name) });
}

/// The shop row's text: the name and the price (the menu shows 31 characters).
pub(crate) fn row_name(b: &Business) -> String {
    format!("{} {}", b.name, crate::shopconfig::short_money(b.price()))
}

const INVENTORY_ID_FROM_PED: Addr = Addr(0x3e8_a2d0);
const GET_ENTITY_COORDS: Addr = Addr(0x3c0_9d00);
const SET_ENTITY_COORDS: Addr = Addr(0x3c1_3760);
const SET_ENTITY_HEADING: Addr = Addr(0x3c1_3b80);
const REQUEST_COLLISION: Addr = Addr(0x446_9e80);
const GET_INTERIOR_AT_COORDS: Addr = Addr(0x3e8_5d40);
/// IS_PED_IN_ANY_VEHICLE (ped 2 cells, three flags).
const IN_ANY_VEHICLE: Addr = Addr(0x4bf_5e90);
/// GET_GROUND_Z_AND_NORMAL_FOR_3D_COORD (place, ground out*, normal out*).
const GROUND_Z: Addr = Addr(0x3e8_5910);
const GET_ITEM: Addr = Addr(0x3e8_a4b0);
const COUNT_WITH_ITEMID: Addr = Addr(0x3e8_a820);
const COSTS_COUNT: Addr = Addr(0x3e8_d040);
const COST: Addr = Addr(0x3e8_cfd0);
const ITEM_INFO: Addr = Addr(0x3e8_cf10);

/// What the state holds.
struct State {
    owned: [bool; N],
    /// Made private by its owner (a business with a privacy row).
    private: [bool; N],
    /// In-game seconds when each one's takings were last collected (or it
    /// was bought).
    last: [i64; N],
    job: Option<Job>,
    /// The amount the line at a business shows, and which one.
    shown: Option<(usize, u32)>,
    /// Test switches' times done.
    buys: Vec<(String, u64, bool, bool)>,
    /// `LARP_BUSINESS_PRIVACY`: name part, time, done.
    privacy_at: Vec<(String, u64, bool)>,
    give: Option<(u32, u64)>,
    log_every: u64,
    log_next: u64,
    probe_at: Option<u64>,
    /// After a collection: its line, until this time.
    said: Option<(String, Instant)>,
    /// `LARP_BUSINESS_SPOTPROBE`: collection spots measured this run (they
    /// stand in for the table's), the one being measured and since when,
    /// and frames to ask for (ms).
    spots: [Option<[f32; 4]>; N],
    probing: Option<(usize, u64)>,
    shots: Vec<u64>,
}

/// A purchase or a collection under way: its money ticket.
struct Job {
    what: What,
    ticket: u64,
}

enum What {
    Buy { i: usize, price: u32 },
    Collect { i: usize, amount: u32, at: i64 },
    Give { amount: u32 },
}

static STATE: Mutex<Option<State>> = Mutex::new(None);
static OFF: AtomicBool = AtomicBool::new(false);
static NEXT_MS: AtomicU64 = AtomicU64::new(0);
static STARTED: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();

fn ms() -> u64 {
    STARTED.get_or_init(Instant::now).elapsed().as_millis() as u64
}

fn switch(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|v| !v.trim().is_empty())
}

/// Turns the businesses on (with the shop). Call once, at the shop's start.
pub(crate) fn install() {
    let buys = switch("LARP_BUSINESS_BUY").map_or_else(Vec::new, |v| {
        v.split('|')
            .filter_map(|t| {
                let mut it = t.trim().split('@');
                let name = it.next()?.trim().to_owned();
                let at = crate::shopgoto::moment(it.next()?)?;
                let free = it.next().is_some_and(|f| f.trim() == "free");
                Some((name, at, free, false))
            })
            .collect()
    });
    let give = switch("LARP_BUSINESS_GIVE").and_then(|v| {
        let (a, s) = v.split_once('@')?;
        Some((a.trim().parse().ok()?, crate::shopgoto::moment(s)?))
    });
    let log_every = switch("LARP_BUSINESS_LOG").and_then(|v| v.parse::<u64>().ok()).unwrap_or(0) * 1000;
    let probe_at = switch("LARP_BUSINESS_PROBE").and_then(|v| v.parse::<f64>().ok()).map(|s| (s * 1000.0) as u64);
    tracing::info!("business: on, {N} businesses; test buys {}, give {give:?}, log every {} s, probe {probe_at:?}", buys.len(), log_every / 1000);
    for b in &BUSINESSES {
        tracing::info!("business: {:08x} {} ({}, {:?}): {} at ({:.2} {:.2} {:.2}), {} a day", b.key, b.name, b.kind, b.tier, money(i64::from(b.price())), b.spot[0], b.spot[1], b.spot[2], money(i64::from(b.per_day())));
    }
    *STATE.lock().unwrap_or_else(|e| e.into_inner()) = Some(State {
        privacy_at: switch("LARP_BUSINESS_PRIVACY").map_or_else(Vec::new, |v| {
            v.split('|')
                .filter_map(|t| {
                    let (name, at) = t.trim().split_once('@')?;
                    Some((name.trim().to_owned(), crate::shopgoto::moment(at)?, false))
                })
                .collect()
        }),
        owned: [false; N],
        private: [false; N],
        last: [0; N],
        job: None,
        shown: None,
        buys,
        give,
        log_every,
        log_next: 30_000,
        probe_at,
        said: None,
        spots: [None; N],
        probing: None,
        shots: Vec::new(),
    });
}

/// Whether the player owns at least one business (the drug empire's gate).
pub(crate) fn owns_any() -> bool {
    crate::modsave::ready() && STATE.lock().unwrap_or_else(|e| e.into_inner()).as_ref().is_some_and(|s| s.owned.iter().any(|o| *o))
}

/// The state's lines for the save being written (modsave): one per owned
/// business, `b <key> 1 <last collection, in-game seconds> <private 0/1>`.
pub(crate) fn save_lines() -> Vec<String> {
    let guard = STATE.lock().unwrap_or_else(|e| e.into_inner());
    let Some(s) = guard.as_ref() else { return Vec::new() };
    (0..N).filter(|&i| s.owned[i]).map(|i| format!("b {:08x} 1 {} {} # {}", BUSINESSES[i].key, s.last[i], u8::from(s.private[i]), BUSINESSES[i].name)).collect()
}

/// The state of the save loaded (modsave): what it owns, nothing else.
pub(crate) fn restore(lines: &[String]) {
    let mut guard = STATE.lock().unwrap_or_else(|e| e.into_inner());
    let Some(s) = guard.as_mut() else { return };
    s.owned = [false; N];
    s.private = [false; N];
    s.last = [0; N];
    s.job = None;
    s.shown = None;
    s.said = None;
    for w in crate::modsave::tagged(lines, "b") {
        let (Some(key), Some(owned), Some(last)) = (w.first().and_then(|k| u32::from_str_radix(k, 16).ok()), w.get(1), w.get(2).and_then(|l| l.parse::<i64>().ok())) else { continue };
        if let Some(i) = BUSINESSES.iter().position(|b| b.key == key) {
            s.owned[i] = *owned == "1";
            s.last[i] = last;
            // (A fourth field since the club: older saves have none.)
            s.private[i] = BUSINESSES[i].privacy && w.get(3).is_some_and(|p| *p == "1");
        }
    }
    let owned: Vec<&str> = (0..N).filter(|&i| s.owned[i]).map(|i| BUSINESSES[i].name).collect();
    tracing::info!("business: state restored: owned {owned:?}");
}

/// The takings of business `i` at in-game second `now`.
fn takings(s: &State, i: usize, now: i64) -> u32 {
    if !s.owned[i] || now <= s.last[i] {
        return 0;
    }
    let per_day = i64::from(upgrades::per_day(i));
    let earned = per_day * (now - s.last[i]) / DAY;
    earned.clamp(0, per_day * upgrades::cap_days(i)) as u32
}

/// The menu asked for business `key`: bought at once with the free price,
/// else its price is charged (the purchase ends in a later tick). The
/// status line's text.
///
/// # Safety
/// On the hook's script thread, inside a native call.
pub(crate) unsafe fn buy(image: usize, handler: usize, key: u32) -> String {
    let Some(i) = BUSINESSES.iter().position(|b| b.key == key) else { return "Ce n'est pas une entreprise.".into() };
    let b = &BUSINESSES[i];
    let mut guard = STATE.lock().unwrap_or_else(|e| e.into_inner());
    let Some(s) = guard.as_mut() else { return format!("{} non acheté. Les entreprises ne sont pas encore prêtes. Réessaie dans un instant.", b.name) };
    if OFF.load(Ordering::Relaxed) {
        return format!("{} non acheté. Les entreprises ne sont pas encore prêtes. Réessaie dans un instant.", b.name);
    }
    if !crate::modsave::ready() {
        return format!("{} non acheté. Attends que la partie soit chargée.", b.name);
    }
    if s.owned[i] {
        return format!("Tu possèdes déjà {}. Maintiens Y {} pour récupérer les recettes.", b.name, collect_where(b));
    }
    if s.job.is_some() {
        return format!("{} non acheté. Un autre paiement est en cours. Réessaie dans un instant.", b.name);
    }
    // SAFETY: by contract, throughout.
    unsafe {
        let me = call(handler, &[]);
        if me[0] == 0 && me[1] == 0 {
            return format!("{} non acheté. Attends d'être dans le monde du jeu.", b.name);
        }
        let now = crate::shopclock::epoch(image);
        if menu::free() {
            s.owned[i] = true;
            crate::shopmap::refresh();
            s.last[i] = now;
            tracing::info!("business: bought {} free at clock {now}", b.name);
            return format!("{} est à toi, gratuitement. Il rapporte {} par jour, jusqu'à {}. Maintiens Y {} pour récupérer.", b.name, money(i64::from(b.per_day())), wait_days_text(cap_days()), collect_where(b));
        }
        let inventory = call(image + INVENTORY_ID_FROM_PED, &[me[0], me[1]])[0] as u32;
        match crate::shopmoney::start(image, inventory, Ask::Charge(b.price()), "a business") {
            Ok(ticket) => {
                tracing::info!("business: buying {} for {}", b.name, money(i64::from(b.price())));
                s.job = Some(Job { what: What::Buy { i, price: b.price() }, ticket });
                format!("Achat de {} pour {}.", b.name, money(i64::from(b.price())))
            }
            Err(why) => {
                tracing::warn!("business: {} not bought: {why}", b.name);
                format!("{} non acheté. {why}", b.name)
            }
        }
    }
}

/// The line at a business for the player at `pos` (on foot), with how far
/// its spot is, and a held Y there. None when he is at none.
///
/// # Safety
/// On the hook's script thread, inside a native call.
unsafe fn spot_line(image: usize, s: &mut State, me: [u64; 2], pos: [f32; 3], pressed: bool) -> Option<(f32, String)> {
    let Some(i) = (0..N).find(|&i| s.owned[i] && near(pos, spot_of(s, i))) else {
        // At one not owned: where to buy it.
        let i = (0..N).find(|&i| !s.owned[i] && near(pos, spot_of(s, i)))?;
        let b = &BUSINESSES[i];
        return Some((flat(pos, spot_of(s, i)), format!("{} est à vendre pour {}. Achète-le dans JuiceMarket sur ton téléphone.", b.name, money(i64::from(b.price())))));
    };
    let d = flat(pos, spot_of(s, i));
    let b = &BUSINESSES[i];
    if let Some((line, until)) = &s.said {
        if Instant::now() < *until {
            return Some((d, line.clone()));
        }
    }
    if s.job.is_some() {
        return Some((d, format!("Encaissement en cours ({}).", b.name)));
    }
    // SAFETY: by contract.
    let now = unsafe { crate::shopclock::epoch(image) };
    if pressed {
        if let Some((j, amount)) = s.shown.filter(|&(j, a)| j == i && a > 0) {
            // SAFETY: by contract.
            let inventory = unsafe { call(image + INVENTORY_ID_FROM_PED, &[me[0], me[1]]) }[0] as u32;
            // SAFETY: by contract.
            match unsafe { crate::shopmoney::start(image, inventory, Ask::Income(amount), "a business's takings") } {
                Ok(ticket) => {
                    tracing::info!("business: Y held at {}: collecting {} (clock {now}, last {})", b.name, money(i64::from(amount)), s.last[j]);
                    s.job = Some(Job { what: What::Collect { i: j, amount, at: now }, ticket });
                    return Some((d, format!("Encaissement de {} ({}).", money(i64::from(amount)), b.name)));
                }
                Err(why) => {
                    tracing::warn!("business: collection at {} failed: {why}", b.name);
                    s.said = Some((format!("Rien récupéré ({}). {why}", b.name), Instant::now() + Duration::from_secs(4)));
                }
            }
        }
    }
    let amount = takings(s, i, now);
    s.shown = Some((i, amount));
    Some((
        d,
        if amount > 0 { format!("Hold Y   Récupérer {} ({})", money(i64::from(amount)), b.name) } else { format!("{} n'a pas encore de recettes. Il rapporte {} par jour.", b.name, money(i64::from(upgrades::per_day(i)))) },
    ))
}

/// Where business `i`'s takings are collected: a spot measured this run
/// (`LARP_BUSINESS_SPOTPROBE`), else the table's.
fn spot_of(s: &State, i: usize) -> [f32; 4] {
    s.spots[i].unwrap_or(BUSINESSES[i].spot)
}

fn flat(pos: [f32; 3], spot: [f32; 4]) -> f32 {
    ((pos[0] - spot[0]).powi(2) + (pos[1] - spot[1]).powi(2)).sqrt()
}

fn near(pos: [f32; 3], spot: [f32; 4]) -> bool {
    flat(pos, spot) < 2.5 && (pos[2] - spot[2]).abs() < 3.0
}

/// Keep the club's map marker outside even though collection happens inside.
pub(crate) fn wanted_blips() -> Vec<crate::shopmap::Marker> {
    if !crate::modsave::ready() {
        return Vec::new();
    }
    let guard = STATE.lock().unwrap_or_else(|e| e.into_inner());
    let Some(s) = guard.as_ref() else { return Vec::new() };
    business_markers(&s.owned)
}

pub(crate) fn business_markers(owned: &[bool]) -> Vec<crate::shopmap::Marker> {
    use crate::shopmap::{Marker, Status, Want};
    BUSINESSES.iter().zip(owned).map(|(b, &held)| {
        let at = b.blip.unwrap_or([b.spot[0], b.spot[1], b.spot[2]]);
        let pin = Want { key: b.key, at, sprite: SPRITE, label: b.label };
        Marker::new(pin, b.name, if held { Status::Owned } else { Status::ForSale })
    }).collect()
}

/// On every call of the shop's hook: jobs, the line at a spot, test switches.
pub(crate) fn tick(image: usize, handler: usize) {
    if OFF.load(Ordering::Relaxed) || image == 0 || handler == 0 {
        return;
    }
    let now = ms();
    if now < NEXT_MS.load(Ordering::Relaxed) {
        return;
    }
    NEXT_MS.store(now + 100, Ordering::Relaxed);
    let Ok(mut guard) = STATE.try_lock() else { return };
    let Some(s) = guard.as_mut() else { return };
    // SAFETY: on the hook's script thread inside a native call; the build
    // is checked before anything else is done.
    unsafe { step(image, handler, s, now) };
    // While a request is out, its end is looked for often.
    if s.job.is_some() {
        NEXT_MS.store(now + 5, Ordering::Relaxed);
    }
}

static CHECKED: AtomicBool = AtomicBool::new(false);

/// # Safety
/// As `call`.
unsafe fn step(image: usize, handler: usize, s: &mut State, now: u64) {
    if !CHECKED.swap(true, Ordering::Relaxed) {
        if let Err(e) = crate::shopnames::build_check(image) {
            tracing::warn!("business: off: {e}");
            OFF.store(true, Ordering::Relaxed);
            crate::shopprompt::offer(Source::Business, None);
            return;
        }
    }
    // SAFETY: by contract, throughout.
    unsafe {
        let me = call(handler, &[]);
        let me = [me[0], me[1]];
        if me == [0, 0] || !crate::modsave::ready() {
            crate::shopprompt::offer(Source::Business, None);
            return;
        }
        let inventory = call(image + INVENTORY_ID_FROM_PED, &[me[0], me[1]])[0] as u32;
        let clock = crate::shopclock::epoch(image);
        // A clock behind a business's last collection (a save older than
        // its state): the takings count from now.
        for i in 0..N {
            if s.owned[i] && clock > 0 && clock < s.last[i] {
                tracing::info!("business: the clock ({clock}) is behind {}'s last collection ({}); counted from now", BUSINESSES[i].name, s.last[i]);
                s.last[i] = clock;
            }
        }
        if let Some(job) = s.job.take() {
            match crate::shopmoney::take(job.ticket) {
                Some(o) => finish(s, job.what, &o, clock),
                None => s.job = Some(job),
            }
        }
        if s.probe_at.is_some_and(|t| now >= t) {
            s.probe_at = None;
            probe(image, inventory);
        }
        if let Some((amount, _)) = s.give.filter(|g| crate::shopgoto::due(g.1, now)) {
            s.give = None;
            match crate::shopmoney::start(image, inventory, Ask::Income(amount), "a test income") {
                Ok(ticket) => s.job = Some(Job { what: What::Give { amount }, ticket }),
                Err(e) => tracing::warn!("business: test income of {amount} not sent: {e}"),
            }
        }
        if let Some(n) = s.privacy_at.iter().position(|p| !p.2 && crate::shopgoto::due(p.1, now)) {
            s.privacy_at[n].2 = true;
            match named(&s.privacy_at[n].0).filter(|b| b.privacy) {
                Some(b) => {
                    let i = BUSINESSES.iter().position(|x| x.key == b.key).unwrap_or(0);
                    if s.owned[i] {
                        s.private[i] = !s.private[i];
                        tracing::info!("business: LARP_BUSINESS_PRIVACY: {} made {}", b.name, if s.private[i] { "private" } else { "open" });
                    } else {
                        tracing::warn!("business: LARP_BUSINESS_PRIVACY: {} is not owned", b.name);
                    }
                }
                None => tracing::warn!("business: LARP_BUSINESS_PRIVACY: no business with a privacy row named {}", s.privacy_at[n].0),
            }
        }
        if s.job.is_none() {
            if let Some(n) = s.buys.iter().position(|b| !b.3 && crate::shopgoto::due(b.1, now)) {
                s.buys[n].3 = true;
                let (name, free) = (s.buys[n].0.clone(), s.buys[n].2);
                if let Some(b) = named(&name) {
                    tracing::info!("business: LARP_BUSINESS_BUY asks for {} (free {free})", b.name);
                    menu::set_free(free);
                    menu::ask(b.key);
                } else {
                    tracing::warn!("business: LARP_BUSINESS_BUY: no business named {name}");
                }
            }
        }
        let r = call(image + GET_ENTITY_COORDS, &[me[0], me[1], 1]);
        let pos = [f32::from_bits(r[0] as u32), f32::from_bits((r[0] >> 32) as u32), f32::from_bits(r[1] as u32)];
        // The line where he stands: on foot, in the world (not over the
        // loading screen, run 105). The press is taken before the line is
        // offered again.
        let pressed = crate::shopprompt::pressed(Source::Business);
        let in_vehicle = call(image + IN_ANY_VEHICLE, &[me[0], me[1], 0, 0, 0])[0] & 0xff != 0;
        let line = if in_vehicle || menu::world_ms().is_none() { None } else { spot_line(image, s, me, pos, pressed) };
        crate::shopprompt::offer(Source::Business, line);
        // LARP_BUSINESS_SPOTPROBE=1: 3 s after the player comes within 30 m
        // of a business, the nearest open-sky point at street height around
        // its blip point is measured and he is put there (a frame 4 s on).
        // (=1: every business; else a comma list of name parts.)
        if let Some(which) = switch("LARP_BUSINESS_SPOTPROBE").filter(|_| menu::world_ms().is_some_and(|w| w > 5000)) {
            let listed = |i: usize| which == "1" || which.split(',').any(|w| named(w).is_some_and(|b| b.key == BUSINESSES[i].key));
            let flat2 = |b: [f32; 4]| ((pos[0] - b[0]).powi(2) + (pos[1] - b[1]).powi(2)).sqrt();
            match s.probing {
                None => {
                    if let Some(i) = (0..N).find(|&i| listed(i) && s.spots[i].is_none() && flat2(BUSINESSES[i].spot) < 30.0) {
                        s.probing = Some((i, now));
                    }
                }
                Some((i, since)) if now >= since + 3000 => {
                    s.probing = None;
                    match spot_probe(image, i) {
                        Some(spot) => {
                            s.spots[i] = Some(spot);
                            let p = place3([spot[0], spot[1], spot[2]]);
                            call(image + REQUEST_COLLISION, &[p[0], p[1]]);
                            call(image + SET_ENTITY_COORDS, &[me[0], me[1], p[0], p[1], 0, 0, 0, 0, 0]);
                            call(image + SET_ENTITY_HEADING, &[me[0], me[1], u64::from(spot[3].to_bits())]);
                            s.shots.push(now + 4000);
                        }
                        None => s.spots[i] = Some(BUSINESSES[i].spot),
                    }
                }
                _ => {}
            }
        }
        if let Some(p) = s.shots.iter().position(|&t| now >= t) {
            s.shots.remove(p);
            if let Some(dir) = switch("LARP_CAPTURE") {
                let _ = std::fs::write(std::path::Path::new(&dir).join("now"), b"");
                tracing::info!("business: frame asked for");
            }
        }
        if s.log_every != 0 && now >= s.log_next {
            s.log_next = now + s.log_every;
            let all = crate::shopmoney::stacks(image, inventory);
            let c = crate::shopclock::now(image);
            let line: Vec<String> = (0..N).filter(|&i| s.owned[i]).map(|i| format!("{} owned, takings {} (last {}, {:.2} days ago)", BUSINESSES[i].name, money(i64::from(takings(s, i, clock))), s.last[i], (clock - s.last[i]) as f64 / DAY as f64)).collect();
            tracing::info!(
                "business state: clock {clock} ({:02}:{:02}, {} ms a game minute); cash {} in {} stacks; {}",
                c.hours,
                c.minutes,
                crate::shopclock::ms_per_minute(image),
                money(crate::shopmoney::total(&all)),
                all.len(),
                if line.is_empty() { "none owned".to_owned() } else { line.join("; ") }
            );
        }
    }
}

fn place3(v: [f32; 3]) -> [u64; 2] {
    [u64::from(v[0].to_bits()) | u64::from(v[1].to_bits()) << 32, u64::from(v[2].to_bits())]
}

/// Business `i`'s collection spot measured around its blip point: the
/// nearest point (1 to 20 m, 24 directions) where the first surface below
/// a point 40 m up is at street height (no roof: between 3 m below the
/// blip point and 0.3 m above it), 1 m above that ground (as
/// GET_ENTITY_COORDS gives a standing ped), facing the blip point.
///
/// # Safety
/// As `call`.
unsafe fn spot_probe(image: usize, i: usize) -> Option<[f32; 4]> {
    let b = &BUSINESSES[i];
    let [bx, by, bz, _] = b.spot;
    for step in 0..39 {
        let r = 1.0 + step as f32 * 0.5;
        for d in 0..24 {
            let a = d as f32 * std::f32::consts::TAU / 24.0;
            let (dx, dy) = (a.sin(), a.cos());
            let (x, y) = (bx + dx * r, by + dy * r);
            let p = place3([x, y, bz + 40.0]);
            let mut ground = [0u64; 4];
            let mut normal = [0u64; 4];
            // SAFETY: by contract; the native writes one float at the first
            // pointer (run 98) and a place at the second.
            let ok = unsafe { call(image + GROUND_Z, &[p[0], p[1], ground.as_mut_ptr() as u64, normal.as_mut_ptr() as u64]) }[0] & 0xff != 0;
            let gz = f32::from_bits(ground[0] as u32);
            // Not inside an interior either (run 106: a point in the coffee
            // shop's interior had no floor until it streamed; the player fell).
            let stand = place3([x, y, gz + 1.0]);
            // SAFETY: by contract.
            let inside = unsafe { call(image + GET_INTERIOR_AT_COORDS, &[stand[0], stand[1]]) }[0] as i32 != 0;
            if ok && gz.is_finite() && gz > bz - 3.0 && gz < bz + 0.3 && !inside {
                let heading = (dx).atan2(-dy).to_degrees().rem_euclid(360.0);
                let spot = [x, y, gz + 1.0, heading];
                tracing::info!("business: spot probe {}: ({:.2}, {:.2}, {:.2}, {:.0}), {r:.1} m from the blip point, ground {gz:.2} (blip z {bz:.2})", b.name, spot[0], spot[1], spot[2], spot[3]);
                return Some(spot);
            }
        }
    }
    tracing::info!("business: spot probe {}: no open sky at street height within 20 m", b.name);
    None
}

/// A job's money request has ended: its outcome applied.
fn finish(s: &mut State, what: What, o: &crate::shopmoney::Outcome, clock: i64) {
    let (before, after, code) = (money(o.before), money(o.after), o.code);
    match what {
        What::Buy { i, price } => {
            let b = &BUSINESSES[i];
            if o.charged() {
                s.owned[i] = true;
                crate::shopmap::refresh();
                s.last[i] = clock;
                tracing::info!("business: bought {} for {}: cash {before} -> {after} (request state {:?})", b.name, money(i64::from(price)), o.state);
                menu::status(format!("{} est à toi, pour {}. Il rapporte {} par jour, jusqu'à {}. Maintiens Y {} pour récupérer.", b.name, money(i64::from(price)), money(i64::from(b.per_day())), wait_days_text(cap_days()), collect_where(b)));
            } else if o.charged_some() {
                // Charged, but not exactly: owned all the same (the money is gone).
                s.owned[i] = true;
                crate::shopmap::refresh();
                s.last[i] = clock;
                tracing::warn!("business: bought {}: cash went {before} -> {after} ({}), not by the price {}", b.name, money(o.delta()), money(i64::from(price)));
                menu::status(format!("{} est à toi, pour {}.", b.name, money(-o.delta())));
            } else {
                tracing::warn!("business: {} not bought: request state {:?} code {code:#x}, cash {before} -> {after}", b.name, o.state);
                menu::status(format!("{} non acheté : {}. Rien n'a été prélevé.", b.name, o.why()));
            }
        }
        What::Collect { i, amount, at } => {
            let b = &BUSINESSES[i];
            let got = o.paid_in();
            if got == i64::from(amount) {
                s.last[i] = at;
                tracing::info!("business: collected {} from {}: cash {before} -> {after} (request state {:?})", money(got), b.name, o.state);
                let line = format!("Récupéré : {} ({})", money(got), b.name);
                menu::status(line.clone());
                s.said = Some((line, Instant::now() + Duration::from_secs(5)));
            } else if got > 0 {
                // Less came in than asked (a full wallet or account): what
                // did not stays to be collected.
                let short = i64::from(amount) - got;
                s.last[i] = at - short * DAY / i64::from(upgrades::per_day(i).max(1));
                tracing::warn!("business: collected at {}: cash went {before} -> {after} ({}), not by {}; {} stays to collect", b.name, money(got), money(i64::from(amount)), money(short));
                s.said = Some((format!("Récupéré : {} ({}). Ton compte est plein : reviens chercher les {} restants plus tard.", money(got), b.name, money(short)), Instant::now() + Duration::from_secs(5)));
            } else {
                tracing::warn!("business: collection at {} failed: request state {:?} code {code:#x}, cash {before} -> {after}", b.name, o.state);
                s.said = Some((format!("Rien récupéré ({}) : le jeu a refusé le paiement. Si ton compte est plein, dépense d'abord un peu.", b.name), Instant::now() + Duration::from_secs(5)));
            }
        }
        What::Give { amount } => {
            tracing::info!("business: test income {}: request state {:?} code {code:#x}, cash {before} -> {after} ({})", money(i64::from(amount)), o.state, money(o.delta()));
        }
    }
}

/// `LARP_BUSINESS_PROBE`: the cash item's own costs, the cash stacks by
/// where they hang, the clock and the label texts (read only).
///
/// # Safety
/// As `call`.
unsafe fn probe(image: usize, inventory: u32) {
    // SAFETY: by contract, throughout.
    unsafe {
        let cash = crate::shopmoney::CASH;
        let n = call(image + COSTS_COUNT, &[u64::from(cash), 0])[0] as u32;
        let mut keys = Vec::new();
        for i in 0..n.min(8) {
            let mut out = [0u64; 64];
            if call(image + COST, &[u64::from(cash), u64::from(i), out.as_mut_ptr() as u64, 0, 0])[0] & 0xff != 0 {
                keys.push(out[0] as u32);
            }
        }
        let mut info = [0u64; 96];
        call(image + ITEM_INFO, &[u64::from(cash), info.as_mut_ptr() as u64, 0]);
        tracing::info!("business probe: currency_cash: {n} costs {keys:x?}; info {:x?}; owned count {}", &info[..6], call(image + COUNT_WITH_ITEMID, &[u64::from(inventory), u64::from(cash), 0])[0] as i64);
        let all = crate::shopmoney::stacks(image, inventory);
        let good = crate::shopmoney::good(&all);
        let mut places: Vec<(([u32; 4], u32), usize, i64)> = Vec::new();
        for c in &all {
            match places.iter_mut().find(|p| p.0 == (c.parent, c.slot)) {
                Some(p) => {
                    p.1 += 1;
                    p.2 += c.count;
                }
                None => places.push(((c.parent, c.slot), 1, c.count)),
            }
        }
        tracing::info!("business probe: {} cash stacks, {} in all, {} that can pay", all.len(), money(crate::shopmoney::total(&all)), good.len());
        for ((parent, slot), k, sum) in places.iter().take(12) {
            let p = {
                let mut key = [0u32; 16];
                key[..4].copy_from_slice(parent);
                let mut out = [0u32; 64];
                let ok = call(image + GET_ITEM, &[u64::from(inventory), key.as_mut_ptr() as u64, out.as_mut_ptr() as u64, 0])[0] & 0xff != 0;
                if ok { out[4] } else { 0 }
            };
            let name = crate::shopnames::item_name(image, p).0;
            tracing::info!("business probe: cash under {:08x}:{:08x}:{:08x}:{:08x} (item {p:08x} {name:?}) slot {slot:08x}: {k} stacks, {}", parent[0], parent[1], parent[2], parent[3], money(*sum));
        }
        for c in good.iter().take(3) {
            let below = children(image, inventory, c.guid);
            tracing::info!("business probe: a good stack {:08x}:{:08x} count {} parent {:08x}:{:08x} slot {:08x}, {} below", c.guid[2], c.guid[3], c.count, c.parent[2], c.parent[3], c.slot, below.len());
        }
        let c = crate::shopclock::now(image);
        tracing::info!("business probe: clock {} ({:02}:{:02}), {} ms a game minute", c.epoch, c.hours, c.minutes, crate::shopclock::ms_per_minute(image));
        let labels = BUSINESSES.iter().map(|b| (b.name, b.label)).chain([("home Pegassi", 0xe8e1_9f36), ("home Bayside", 0x33d5_374f), ("home motel", 0x25da_b739)]);
        let texts: Vec<String> = labels.map(|(n, l)| format!("{n} {l:08x} = {:?}", crate::shopnames::text_of(image, l).map(|t| crate::shopnames::plain(&t)))).collect();
        tracing::info!("business probe: label texts: {}", texts.join("; "));
    }
}

/// The phone app's view (shopphone.rs): per business its key, whether it
/// is owned and its takings not yet collected. None while the state is
/// busy or not read yet.
///
/// # Safety
/// On the hook's script thread, inside a native call (the clock is read).
pub(crate) unsafe fn phone_view(image: usize) -> Option<Vec<(u32, bool, u32)>> {
    let guard = STATE.try_lock().ok()?;
    let s = guard.as_ref()?;
    // SAFETY: by contract.
    let now = unsafe { crate::shopclock::epoch(image) };
    Some((0..N).map(|i| (BUSINESSES[i].key, s.owned[i], takings(s, i, now))).collect())
}
