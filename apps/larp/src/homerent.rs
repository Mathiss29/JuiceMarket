//! JuiceMarket: renting out and selling the homes the shop sells
//! (`shop::HOME_PRICES`). A rented home earns its rent each in-game day
//! (`shopclock`), up to `rent_wait_days` days, collected on foot at its door
//! with Y held, as a business's takings (business.rs is the model). A rented
//! home cannot be entered. Selling gives back `resale_percent` of its price.
//! The sums and save lines are juicemarket-logic's; the state is kept per
//! story save by `modsave` (lines `r <key> <rented> <last> <pending>`).

use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::time::{Duration, Instant};

use juicemarket_logic::{Book, DAY, Rental, rent_due, resale};
use larp_hle::settings::shop as menu;

use crate::modaddr::Addr;
use crate::shop::call;
use crate::shopconfig::K;
use crate::shopmoney::{Ask, money};
use crate::shopprompt::Source;

const INVENTORY_ID_FROM_PED: Addr = Addr(0x3e8_a2d0);
const GET_ENTITY_COORDS: Addr = Addr(0x3c0_9d00);
const IN_ANY_VEHICLE: Addr = Addr(0x4bf_5e90);
const COUNT_WITH_ITEMID: Addr = Addr(0x3e8_a820);
/// The remove request's kind "sold" (shop::remove_struct).
const SOLD: u32 = 0x644a_fcbe;

/// The phone rows: a home's rent switch and its sale, `| index` in RENTS.
const RENT_ROW: u32 = 0x4a4d_5200;
const SELL_ROW: u32 = 0x4a4d_5300;
const ROW_MASK: u32 = 0xffff_ff00;

/// Each home's rent setting, in `shop::HOME_PRICES`' order.
const RENTS: [(u32, K); 10] = [
    (0x3bbf_01dd, K::RENT_LEONIDA_KEYS_TRAILER),
    (0x16aa_abe0, K::RENT_PORT_GELLHORN_MOTEL_ROOM),
    (0x85e7_36e9, K::RENT_PORT_GELLHORN_MOTEL_SUITE),
    (0x242f_09fb, K::RENT_BAYSIDE_APARTMENT),
    (0x2bfc_1c7d, K::RENT_KEY_LENTO_HOUSE),
    (0x398a_64a7, K::RENT_WATSON_BAY_HOUSE),
    (crate::shopentry::BELVILLE, K::RENT_BELVILLE_POOL_HOUSE),
    (0xcb30_8c9e, K::RENT_KEY_LENTO_BEACH_HOUSE),
    (0x5c9c_70e7, K::RENT_VICE_SEVEN_CONDO),
    (0x01c6_75fb, K::RENT_PEGASSI_PENTHOUSE),
];

static BOOK: Mutex<Option<Book>> = Mutex::new(None);

fn with<T>(f: impl FnOnce(&mut Book) -> T) -> T {
    let mut guard = BOOK.lock().unwrap_or_else(|e| e.into_inner());
    let book = guard.get_or_insert_with(|| Book::new(&RENTS.map(|r| r.0)));
    f(book)
}

/// Whether `key` is one of the homes that can be rented out and sold.
pub(crate) fn is_rentable(key: u32) -> bool {
    RENTS.iter().any(|r| r.0 == key)
}

/// The home's rental as last read (default when not a home).
pub(crate) fn rental(key: u32) -> Rental {
    with(|b| b.get(key)).unwrap_or_default()
}

/// Whether the home is rented out (false until the save's state is read).
pub(crate) fn rented(key: u32) -> bool {
    crate::modsave::ready() && rental(key).rented
}

/// The home's rent a day (juicemarket.ini).
pub(crate) fn per_day(key: u32) -> u32 {
    RENTS.iter().find(|r| r.0 == key).map_or(0, |r| crate::shopconfig::money(r.1))
}

/// The state's lines for the save being written (modsave).
pub(crate) fn save_lines() -> Vec<String> {
    with(|b| b.save_lines())
}

/// The state of the save loaded (modsave).
pub(crate) fn restore(lines: &[String]) {
    with(|b| b.restore(crate::modsave::tagged(lines, "r")));
    tracing::info!("homerent: state restored: {:?}", save_lines());
}

fn name(key: u32) -> &'static str {
    crate::shophud::home_name(key).unwrap_or("cette maison")
}

fn index(key: u32) -> Option<usize> {
    RENTS.iter().position(|r| r.0 == key)
}

fn wait_days() -> i64 {
    crate::shopconfig::int(K::RENT_WAIT_DAYS)
}

/// What a sale of `key` gives back now (juicemarket.ini's price and share).
pub(crate) fn sale_price(key: u32) -> u32 {
    let percent = u32::try_from(crate::shopconfig::int(K::RESALE_PERCENT)).unwrap_or(0);
    resale(crate::shop::home_price(key).unwrap_or(0), percent)
}

/// The map's word for a rented home (shopmap.rs), none for the rest.
pub(crate) fn map_suffix(key: u32) -> Option<&'static str> {
    rented(key).then_some(" (louée)")
}

// ---- The phone's rows -------------------------------------------------

/// Whether `key` is one of this module's phone rows.
pub(crate) fn is_ours(key: u32) -> bool {
    matches!(key & ROW_MASK, RENT_ROW | SELL_ROW) && ((key & 0xff) as usize) < RENTS.len()
}

/// The rows for the catalogue: per home, its rent switch and its sale.
pub(crate) fn rows() -> Vec<menu::Entry> {
    let mut v = Vec::new();
    for (i, (key, _)) in RENTS.iter().enumerate() {
        v.push(menu::Entry { key: RENT_ROW | i as u32, name: format!("  {} : location", name(*key)) });
        v.push(menu::Entry { key: SELL_ROW | i as u32, name: format!("  {} : vente", name(*key)) });
    }
    v
}

/// The phone app's description of a row: its home's page, its name, its text.
pub(crate) fn detail(key: u32) -> Option<(u32, String, String)> {
    if !is_ours(key) {
        return None;
    }
    let home = RENTS[(key & 0xff) as usize].0;
    let n = name(home);
    Some(if key & ROW_MASK == RENT_ROW {
        (
            home,
            "Location".to_owned(),
            format!(
                "Mets {n} en location : elle rapporte {} par jour de jeu, jusqu'à {} jours d'attente. Récupère le loyer devant la porte en maintenant Y. Tant qu'elle est louée, tu ne peux plus y entrer.",
                money(i64::from(per_day(home))),
                wait_days()
            ),
        )
    } else {
        (home, "Vendre".to_owned(), format!("Revends {n} pour {}. Les meubles et le personnel sont perdus. Le loyer en attente t'est versé.", money(i64::from(sale_price(home)))))
    })
}

/// The rows' live state (buttons on owned homes' pages) and the rows to
/// hide (homes not owned).
pub(crate) fn live() -> (Vec<(u32, menu::Live)>, Vec<u32>) {
    let mut live = Vec::new();
    let mut hidden = Vec::new();
    let ready = crate::modsave::ready();
    for (i, (key, _)) in RENTS.iter().enumerate() {
        let (rent, sell) = (RENT_ROW | i as u32, SELL_ROW | i as u32);
        if !ready || !crate::shopentry::owned(*key) {
            hidden.extend([rent, sell]);
            continue;
        }
        let r = rental(*key);
        let (tag, button) = if r.rented { ("Louée", "Reprendre") } else { ("Libre", "Mettre en location") };
        live.push((rent, menu::Live { tag: Some(tag.into()), button: Some(button.into()), price: Some(format!("{} / jour", money(i64::from(per_day(*key))))), ..Default::default() }));
        live.push((sell, menu::Live { button: Some("Vendre".into()), price: Some(money(i64::from(sale_price(*key)))), ..Default::default() }));
    }
    (live, hidden)
}

/// The row asked for (shop.rs); done on the next tick.
static ASKED: AtomicU32 = AtomicU32::new(0);

pub(crate) fn ask(key: u32) {
    if is_ours(key) {
        ASKED.store(key, Ordering::Release);
    }
}

// ---- The ticks: rows asked, money, the line at a door -------------------

enum Job {
    /// Rent asked for at the door.
    Collect { key: u32, amount: u32, at: i64, ticket: u64 },
    /// Money owed (a sale, rent at a take-back) being paid in.
    Pay { key: u32, amount: u32, ticket: u64 },
    /// A sale: the home's item is being removed; paid once it is gone.
    Removing { key: u32, since: Instant, was: Rental },
}

#[derive(Default)]
struct Run {
    job: Option<Job>,
    /// The amount shown at a door (key, amount) for the next press.
    shown: Option<(u32, u32)>,
    /// A line kept at the door for a moment after a collection.
    said: Option<(String, Instant)>,
    /// No payment of money owed before this.
    pay_after: Option<Instant>,
}

static RUN: Mutex<Option<Run>> = Mutex::new(None);
static NEXT_MS: AtomicU64 = AtomicU64::new(0);
static STARTED: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();

fn ms() -> u64 {
    STARTED.get_or_init(Instant::now).elapsed().as_millis() as u64
}

pub(crate) fn install() {
    *RUN.lock().unwrap_or_else(|e| e.into_inner()) = Some(Run::default());
    tracing::info!("homerent: on ({} homes)", RENTS.len());
}

/// On every call of the shop's hook (a script thread, inside a native call).
pub(crate) fn tick(image: usize, handler: usize) {
    if image == 0 || handler == 0 {
        return;
    }
    let now = ms();
    if now < NEXT_MS.load(Ordering::Relaxed) {
        return;
    }
    NEXT_MS.store(now + 100, Ordering::Relaxed);
    let Ok(mut guard) = RUN.try_lock() else { return };
    let Some(run) = guard.as_mut() else { return };
    // SAFETY: on the hook's script thread inside a native call.
    unsafe { step(image, handler, run) };
    if run.job.is_some() {
        NEXT_MS.store(now + 5, Ordering::Relaxed);
    }
}

/// # Safety
/// As `call`.
unsafe fn step(image: usize, handler: usize, run: &mut Run) {
    // SAFETY: by contract, throughout.
    unsafe {
        let me = call(handler, &[]);
        let me = [me[0], me[1]];
        if me == [0, 0] || !crate::modsave::ready() {
            crate::shopprompt::offer(Source::Rent, None);
            return;
        }
        let inventory = call(image + INVENTORY_ID_FROM_PED, &[me[0], me[1]])[0] as u32;
        let clock = crate::shopclock::epoch(image);
        // A clock behind a rental's last collection (an older save): the
        // rent counts from now, as the businesses' takings.
        if clock > 0 {
            with(|b| {
                for (key, _) in RENTS {
                    if let Some(r) = b.get_mut(key).filter(|r| r.rented && clock < r.last) {
                        r.last = clock;
                    }
                }
            });
        }
        finish_job(image, inventory, run, clock);
        let asked = ASKED.swap(0, Ordering::AcqRel);
        if asked != 0 {
            on_ask(image, inventory, run, asked, clock);
        }
        pay_owed(image, inventory, run);
        let r = call(image + GET_ENTITY_COORDS, &[me[0], me[1], 1]);
        let pos = [f32::from_bits(r[0] as u32), f32::from_bits((r[0] >> 32) as u32), f32::from_bits(r[1] as u32)];
        let pressed = crate::shopprompt::pressed(Source::Rent);
        let in_vehicle = call(image + IN_ANY_VEHICLE, &[me[0], me[1], 0, 0, 0])[0] & 0xff != 0;
        let line = if in_vehicle || menu::world_ms().is_none() { None } else { door_line(image, inventory, run, pos, pressed, clock) };
        crate::shopprompt::offer(Source::Rent, line);
    }
}

fn flat(pos: [f32; 3], spot: [f32; 4]) -> f32 {
    ((pos[0] - spot[0]).powi(2) + (pos[1] - spot[1]).powi(2)).sqrt()
}

fn near(pos: [f32; 3], spot: [f32; 4]) -> bool {
    flat(pos, spot) < 2.5 && (pos[2] - spot[2]).abs() < 3.0
}

/// The line at a rented home's door, and a held Y there.
///
/// # Safety
/// As `call`.
unsafe fn door_line(image: usize, inventory: u32, run: &mut Run, pos: [f32; 3], pressed: bool, clock: i64) -> Option<(f32, String)> {
    let (key, door) = RENTS.iter().filter_map(|r| crate::shopentry::door_of(r.0).map(|d| (r.0, d))).find(|(k, d)| near(pos, *d) && rented(*k))?;
    let d = flat(pos, door);
    let n = name(key);
    if let Some((line, until)) = &run.said {
        if Instant::now() < *until {
            return Some((d, line.clone()));
        }
    }
    if run.job.is_some() {
        return Some((d, format!("Encaissement en cours ({n}).")));
    }
    if pressed {
        if let Some((k, amount)) = run.shown.filter(|&(k, a)| k == key && a > 0) {
            // SAFETY: by contract.
            match unsafe { crate::shopmoney::start(image, inventory, Ask::Income(amount), "a home's rent") } {
                Ok(ticket) => {
                    tracing::info!("homerent: Y held at {n}: collecting {} (clock {clock})", money(i64::from(amount)));
                    run.job = Some(Job::Collect { key: k, amount, at: clock, ticket });
                    return Some((d, format!("Encaissement de {} ({n}).", money(i64::from(amount)))));
                }
                Err(why) => {
                    tracing::warn!("homerent: collection at {n} failed: {why}");
                    run.said = Some((format!("Loyer non récupéré ({n}). {why}"), Instant::now() + Duration::from_secs(4)));
                }
            }
        }
    }
    let amount = rent_due(per_day(key), rental(key).last, clock, wait_days());
    run.shown = Some((key, amount));
    Some((
        d,
        if amount > 0 {
            format!("Maintenir Y   Récupérer {} ({n})", money(i64::from(amount)))
        } else {
            format!("{n} est louée. Loyer : {} par jour.", money(i64::from(per_day(key))))
        },
    ))
}

/// A row asked for on the phone.
///
/// # Safety
/// As `call`.
unsafe fn on_ask(image: usize, inventory: u32, run: &mut Run, row: u32, clock: i64) {
    let key = RENTS[(row & 0xff) as usize].0;
    let n = name(key);
    if !crate::shopentry::owned(key) {
        menu::status(format!("Achète d'abord {n}."));
        return;
    }
    if crate::shopentry::inside_home() == Some(key) || crate::shopentry::entering_home() == Some(key) {
        menu::status(format!("Sors de {n} d'abord."));
        return;
    }
    if run.job.is_some() {
        menu::status("Un paiement est en cours. Réessaie dans un instant.");
        return;
    }
    if row & ROW_MASK == RENT_ROW {
        let r = rental(key);
        if r.rented {
            let owed = rent_due(per_day(key), r.last, clock, wait_days());
            with(|b| {
                if let Some(x) = b.get_mut(key) {
                    x.rented = false;
                    x.pending = x.pending.saturating_add(owed);
                }
            });
            tracing::info!("homerent: {n} taken back at clock {clock}; rent owed {}", money(i64::from(owed)));
            menu::status(if owed > 0 { format!("{n} n'est plus louée. Le loyer en attente ({}) arrive sur ton compte.", money(i64::from(owed))) } else { format!("{n} n'est plus louée. Tu peux y entrer.") });
        } else {
            with(|b| {
                if let Some(x) = b.get_mut(key) {
                    x.rented = true;
                    x.last = clock;
                }
            });
            tracing::info!("homerent: {n} rented out at clock {clock}");
            menu::status(format!("{n} est louée : {} par jour de jeu. Récupère le loyer devant la porte (Y).", money(i64::from(per_day(key)))));
        }
        crate::shopmap::refresh();
        return;
    }
    // A sale: the home goes first; the money once it is gone.
    let was = rental(key);
    if key == crate::shopentry::BELVILLE {
        crate::shopentry::sell_belville();
    } else {
        // SAFETY: by contract.
        let item = unsafe { crate::shop::children(image, inventory, crate::shop::properties()) }.into_iter().find(|c| c.id == key);
        let Some(item) = item else {
            tracing::warn!("homerent: {n}: no item {key:08x} under the properties; not sold");
            menu::status(format!("{n} n'a pas pu être vendue. Rien n'a changé."));
            return;
        };
        // SAFETY: by contract.
        let req = unsafe { call(image + crate::shop::REMOVE_REQUEST, &[u64::from(inventory), crate::shop::remove_struct(item.id, item.guid, 1, SOLD) as u64]) }[0] & 0xffff_ffff;
        tracing::info!("homerent: selling {n}: remove request {req:#x}");
    }
    with(|b| {
        if let Some(x) = b.get_mut(key) {
            x.rented = false;
        }
    });
    run.job = Some(Job::Removing { key, since: Instant::now(), was });
    menu::status(format!("Vente de {n} en cours…"));
}

/// Whether the player still holds `key`'s item (Belville: its deed).
///
/// # Safety
/// As `call`.
unsafe fn still_held(image: usize, inventory: u32, key: u32) -> bool {
    if key == crate::shopentry::BELVILLE {
        return crate::shopentry::owned(key);
    }
    // SAFETY: by contract.
    unsafe { call(image + COUNT_WITH_ITEMID, &[u64::from(inventory), u64::from(key), 0])[0] as i64 > 0 }
}

/// The end of the job out, if it has ended.
///
/// # Safety
/// As `call`.
unsafe fn finish_job(image: usize, inventory: u32, run: &mut Run, clock: i64) {
    let Some(job) = run.job.take() else { return };
    match job {
        Job::Removing { key, since, was } => {
            let n = name(key);
            // SAFETY: by contract.
            if !unsafe { still_held(image, inventory, key) } {
                let sale = sale_price(key);
                let owed = if was.rented { rent_due(per_day(key), was.last, clock, wait_days()) } else { 0 };
                with(|b| {
                    if let Some(x) = b.get_mut(key) {
                        x.rented = false;
                        x.pending = x.pending.saturating_add(sale).saturating_add(owed);
                    }
                });
                crate::shopmap::refresh();
                tracing::info!("homerent: sold {n}: {} owed (sale {}, rent {})", money(i64::from(sale) + i64::from(owed)), money(i64::from(sale)), money(i64::from(owed)));
                menu::status(format!("{n} est vendue. {} arrivent sur ton compte.", money(i64::from(sale) + i64::from(owed))));
                run.pay_after = None;
            } else if since.elapsed() > Duration::from_secs(6) {
                with(|b| {
                    if let Some(x) = b.get_mut(key) {
                        *x = was;
                    }
                });
                tracing::warn!("homerent: {n} still held 6 s after its remove request; not sold");
                menu::status(format!("{n} n'a pas pu être vendue. Rien n'a changé."));
            } else {
                run.job = Some(Job::Removing { key, since, was });
            }
        }
        Job::Collect { key, amount, at, ticket } => match crate::shopmoney::take(ticket) {
            None => run.job = Some(Job::Collect { key, amount, at, ticket }),
            Some(o) => {
                let n = name(key);
                let got = o.paid_in();
                let line = if got == i64::from(amount) {
                    with(|b| b.get_mut(key).map(|x| juicemarket_logic::collected(x, at)));
                    tracing::info!("homerent: collected {} at {n}", money(got));
                    format!("Loyer récupéré : {} ({n})", money(got))
                } else if got > 0 {
                    let short = i64::from(amount) - got;
                    let back = short * DAY / i64::from(per_day(key).max(1));
                    with(|b| b.get_mut(key).map(|x| x.last = at - back));
                    tracing::warn!("homerent: collected {} of {} at {n}", money(got), money(i64::from(amount)));
                    format!("Loyer récupéré : {}. Ton compte est plein : reviens chercher les {} restants.", money(got), money(short))
                } else {
                    tracing::warn!("homerent: collection at {n} refused: state {:?} code {:#x}", o.state, o.code);
                    "Loyer non récupéré : le jeu a refusé le paiement. Si ton compte est plein, dépense d'abord un peu.".to_owned()
                };
                menu::status(line.clone());
                run.said = Some((line, Instant::now() + Duration::from_secs(5)));
            }
        },
        Job::Pay { key, amount, ticket } => match crate::shopmoney::take(ticket) {
            None => run.job = Some(Job::Pay { key, amount, ticket }),
            Some(o) => {
                let got = u32::try_from(o.paid_in()).unwrap_or(0);
                with(|b| b.get_mut(key).map(|x| x.pending = x.pending.saturating_sub(got)));
                if got < amount {
                    tracing::warn!("homerent: paid {} of {} owed for {}", money(i64::from(got)), money(i64::from(amount)), name(key));
                    menu::status(format!("Ton compte est plein : {} restent dus pour {}. Nouvel essai dans 30 s.", money(i64::from(amount - got)), name(key)));
                    run.pay_after = Some(Instant::now() + Duration::from_secs(30));
                } else {
                    tracing::info!("homerent: paid {} owed for {}", money(i64::from(got)), name(key));
                }
            }
        },
    }
}

/// Money owed to the player (a sale, rent at a take-back) is paid in, one
/// home at a time; kept in the save until it has come in.
///
/// # Safety
/// As `call`.
unsafe fn pay_owed(image: usize, inventory: u32, run: &mut Run) {
    if run.job.is_some() || run.pay_after.is_some_and(|t| Instant::now() < t) {
        return;
    }
    let Some((key, amount)) = RENTS.iter().map(|r| (r.0, rental(r.0).pending)).find(|x| x.1 > 0) else { return };
    // SAFETY: by contract.
    match unsafe { crate::shopmoney::start(image, inventory, Ask::Income(amount), "JuiceMarket money owed") } {
        Ok(ticket) => run.job = Some(Job::Pay { key, amount, ticket }),
        Err(why) => {
            tracing::warn!("homerent: {} owed for {} not paid yet: {why}", money(i64::from(amount)), name(key));
            run.pay_after = Some(Instant::now() + Duration::from_secs(5));
        }
    }
}
