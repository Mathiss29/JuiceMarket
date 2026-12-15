//! PandaMart's native map markers. Properties stay on the map through a
//! purchase. Their names change in place. Buyers follow the carried load
//! and a marked parking bay follows the player's selection.
//!
//! Natives [D, Ghidra pm88-pm90, offsets from the image start]:
//! BLIP_ADD_FOR_COORDS 0x44bbfe0 (cell 0 the u32 style hash, cells 1-2
//! the place, x/y then z) -> the new blip's handle (run 92);
//! SET_BLIP_SPRITE 0x44c29c0 (blip, sprite hash, flag); _SET_BLIP_LABEL_KEY
//! 0x44bc690 (blip, text label hash); REMOVE_BLIP 0x44c2080 (a POINTER to
//! the handle, zeroed when removed). A blip is applied a frame later [M,
//! run 184].
//!
//! Two lessons, one from each feature:
//! - Whether a blip is there is read in the title's blip pool (handle =
//!   slot << 8 | generation, the entry's +0x140 holds it): DOES_BLIP_EXIST
//!   answers for the calling script only and said no for blips the pool held
//!   (run 104: each was made again, a leak of 200 blips).
//! - A blip belongs to the script thread that made it and goes when that
//!   script ends (run 180: blips made on passing threads were gone within
//!   seconds). So all blips are made and removed on ONE host thread: of the
//!   threads seen calling the hook in the last 10 s (20 times at least), the
//!   one seen most; it is kept while it is seen every 10 s (run 182: a 3 s
//!   window moved it to a passing thread). A host whose blips vanish
//!   is put on cooldown. A map rebuild must not permanently exclude the
//!   only long-lived script in a save.

use crate::modaddr::Addr;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Instant;

use crate::shop::call;

const BLIP_ADD_FOR_COORDS: Addr = Addr(0x44b_bfe0);
const ADD_MODIFIER: Addr = Addr(0x44b_c2f0);
const REMOVE_MODIFIER: Addr = Addr(0x44b_c550);
const SET_BLIP_SPRITE: Addr = Addr(0x44c_29c0);
const SET_BLIP_LABEL: Addr = Addr(0x44b_c690);
/// The blip pool [D: FUN_140c1c150; shopgoto.rs]: +0 base, +8 stride,
/// +0xc capacity, +0x28 flags (u32 a slot), +0x30 mask.
const BLIP_POOL: Addr = Addr(0x7bc_6828);
const REMOVE_BLIP: Addr = Addr(0x44c_2080);
/// GET_ID_OF_THIS_THREAD, GET_HASH_OF_THIS_SCRIPT_NAME (no argument).
const THIS_THREAD: Addr = Addr(0x446_8ff0);
const THIS_SCRIPT: Addr = Addr(0x445_e0b0);

/// A blip wanted: whose (a property or business key, an empire spot),
/// where, its sprite and its text label (0: the sprite's own name).
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct Want {
    pub(crate) key: u32,
    pub(crate) at: [f32; 3],
    pub(crate) sprite: u32,
    pub(crate) label: u32,
}

/// The title's safehouse sprite (run 91: "Y Hotel", "Bayside Apartment").
pub(crate) const HOME_SPRITE: u32 = 0x9386_a142;

// The style selects the pause-map filter and radar behaviour. A sprite
// alone on style zero produces long-range radar icons with no map category.
// Use the stock property category for all listings and nearby buyers.
const PROPERTY_STYLE: u32 = crate::shop::joaat(b"blip_style_safehouse");
const OBJECTIVE_STYLE: u32 = crate::shop::joaat(b"blip_style_objective");

// Map blips have a separate pool. Never create props or script entities
// for a marker. Leave room for the game's own missions and spawn in batches.
const RESERVE: usize = 32;
const LIMIT: usize = 32;
const BATCH: usize = 6;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Status {
    Destination,
    Owned,
    ForSale,
    Locked,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Marker {
    pin: Want,
    name: String,
    status: Status,
}

impl Marker {
    pub(crate) fn new(pin: Want, name: &str, status: Status) -> Self {
        // JuiceMarket: a rented home says so on the map.
        if status == Status::Owned && let Some(rent) = crate::homerent::map_suffix(pin.key) {
            return Self { pin, name: format!("{name}{rent}"), status };
        }
        let name = match (pin.key, status) {
            // The named vacation home uses the exact title on the deed.
            (crate::shopentry::BELVILLE, _) | (_, Status::Destination) => name.to_owned(),
            (_, Status::Owned) => format!("{name} (possédée)"),
            (_, Status::ForSale) => format!("{name} (à vendre)"),
            (_, Status::Locked) => format!("{name} (verrouillée)"),
        };
        Self { pin, name, status }
    }

    fn same_pin(&self, other: &Self) -> bool {
        self.pin.key == other.pin.key && self.pin.at == other.pin.at && self.pin.sprite == other.pin.sprite && self.style() == other.style()
    }

    fn style(&self) -> u32 {
        // The marked bay is a single explicit selection. The six possible
        // buyers shown while carrying a load are alternatives, not six goals.
        if self.status == Status::Destination && self.pin.key == crate::shoprooms::lot::LOT {
            OBJECTIVE_STYLE
        } else {
            PROPERTY_STYLE
        }
    }

    fn visibility(&self) -> Option<u32> {
        match self.status {
            Status::Locked | Status::ForSale => Some(crate::shop::joaat(b"blip_modifier_pause_map_only")),
            Status::Destination if self.pin.key == crate::shoprooms::lot::LOT => None,
            Status::Owned | Status::Destination => Some(crate::shop::joaat(b"blip_modifier_short_range")),
        }
    }

    fn coordinate_args(&self) -> [u64; 3] {
        let [xy, z] = place(self.pin.at);
        [u64::from(self.style()), xy, z]
    }
}

// Change only the modifier we applied to this marker. Keep the handle
// (including a player's selection) through a property purchase.
unsafe fn visibility(image: usize, handle: u32, old: Option<u32>, new: Option<u32>) {
    if old == new { return; }
    let (add, remove) = (image + ADD_MODIFIER, image + REMOVE_MODIFIER);
    if add == 0 || remove == 0 { return; }
    // SAFETY: the calling host owns the live handle, both natives take
    // the blip handle and an exact nonzero modifier hash.
    unsafe {
        if let Some(key) = old {
            call(remove, &[u64::from(handle), u64::from(key)]);
        }
        if let Some(key) = new {
            let applied = call(add, &[u64::from(handle), u64::from(key)])[0] & 0xff != 0;
            tracing::info!("shop map: blip {handle:#x} visibility {key:08x} applied {applied}");
        }
    }
}

// shopentry already took its inventory snapshot. Never take its state
// lock here, as the doorway code also calls set_homes under that lock.
fn home_markers(owned: &[Want]) -> Vec<Marker> {
    crate::shopentry::WAYS.iter().filter_map(|way| {
        let name = crate::shophud::home_name(way.key)?;
        let [x, y, z, _] = way.door();
        let held = owned.iter().find(|h| h.key == way.key);
        let pin = Want {
            key: way.key,
            at: [x, y, z - 0.5],
            sprite: HOME_SPRITE,
            label: held.map_or(0, |w| w.label),
        };
        Some(Marker::new(pin, name, if held.is_some() { Status::Owned } else { Status::ForSale }))
    }).collect()
}

fn catalog(mut all: Vec<Marker>) -> Vec<Marker> {
    // Give a player-selected destination or an owned home precedence over
    // a listing at the same door. Keep separate entrances to the same motel.
    all.sort_by_key(|m| m.status);
    let mut unique: Vec<Marker> = Vec::new();
    for marker in all {
        let pin = marker.pin;
        if pin.key == 0 || pin.sprite == 0 || !pin.at.iter().all(|v| v.is_finite()) || pin.at[2] <= -1000. {
            continue;
        }
        if unique.iter().any(|m| {
            let [x, y, z] = m.pin.at;
            m.pin.key == pin.key || ((pin.at[0] - x).hypot(pin.at[1] - y) < 1. && (pin.at[2] - z).abs() < 2.)
        }) {
            continue;
        }
        unique.push(marker);
    }
    unique
}

struct Live {
    marker: Marker,
    handle: u32,
    thread: u32,
}

/// A script thread seen calling the hook: id, script name hash, first and
/// last seen (ms), times seen.
#[derive(Clone, Copy)]
struct Seen {
    thread: u32,
    script: u32,
    first: u64,
    last: u64,
    times: u32,
}

#[derive(Default)]
struct State {
    /// Last inventory observation by shopentry and the save it belongs to.
    homes: Vec<Want>,
    homes_generation: Option<u64>,
    have: Vec<Live>,
    threads: Vec<Seen>,
    host: Option<u32>,
    bad_hosts: Vec<(u32, u64)>,
    failed_batches: u8,
    pool_warning_at: u64,
    /// The load (modsave generation) the bad hosts were found in.
    bad_generation: u64,
    checked: u64,
    wanted_at: u64,
    wanted: Vec<Marker>,
}

static STATE: Mutex<State> = Mutex::new(State {
    homes: Vec::new(),
    homes_generation: None,
    have: Vec::new(),
    threads: Vec::new(),
    host: None,
    bad_hosts: Vec::new(),
    failed_batches: 0,
    pool_warning_at: 0,
    bad_generation: 0,
    checked: 0,
    wanted_at: 0,
    wanted: Vec::new(),
});
static OFF: AtomicBool = AtomicBool::new(false);
static BUSY: AtomicBool = AtomicBool::new(false);
static STARTED: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
static NEXT_MS: AtomicU64 = AtomicU64::new(0);

/// The mod's homes the player owns, with their doors (shopentry.rs).
pub(crate) fn set_homes(homes: Vec<Want>) {
    let mut s = STATE.lock().unwrap_or_else(|e| e.into_inner());
    let generation = crate::modsave::ready().then(crate::modsave::generation);
    if s.homes_generation != generation || s.homes != homes {
        s.homes = homes;
        s.homes_generation = generation;
        s.wanted_at = 0;
    }
}

/// What is wanted changed (a purchase, a load picked up): looked at soon.
/// Takes no lock (the empire calls it holding its own, and this module's
/// step asks the empire for its blips holding this module's).
pub(crate) fn refresh() {
    REFRESH.store(true, Ordering::Release);
}

static REFRESH: AtomicBool = AtomicBool::new(false);

unsafe extern "system" {
    fn GetCurrentProcess() -> isize;
    fn ReadProcessMemory(process: isize, at: usize, to: *mut u8, len: usize, read: *mut usize) -> i32;
}

/// `len` bytes at `at`, or none if any cannot be read.
fn read(at: usize, len: usize) -> Option<Vec<u8>> {
    if at < 0x1_0000 || at >> 47 != 0 || len == 0 || len > 0x2_0000 {
        return None;
    }
    let mut to = vec![0u8; len];
    let mut got = 0usize;
    // SAFETY: writes at most `len` bytes into `to`; fails, not faults.
    let ok = unsafe { ReadProcessMemory(GetCurrentProcess(), at, to.as_mut_ptr(), len, &mut got) };
    (ok != 0 && got == len).then_some(to)
}

fn u32_at(b: &[u8], at: usize) -> u32 {
    b.get(at..at + 4).map_or(0, |c| u32::from_le_bytes([c[0], c[1], c[2], c[3]]))
}
fn u64_at(b: &[u8], at: usize) -> u64 {
    b.get(at..at + 8).map_or(0, |c| u64::from_le_bytes(c.try_into().unwrap_or_default()))
}

/// Whether blip `h` is in the title's blip pool: its slot is live and
/// holds that handle. None when the pool cannot be read.
fn in_pool(image: usize, h: u32) -> Option<bool> {
    let pool = u64_at(&read(image + BLIP_POOL, 8)?, 0) as usize;
    let head = read(pool, 0x38)?;
    let (base, stride, capacity) = (u64_at(&head, 0) as usize, u32_at(&head, 8) as usize, u32_at(&head, 0xc) as usize);
    let (flags, mask) = (u64_at(&head, 0x28) as usize, u32_at(&head, 0x30));
    if !(0x150..=0x1000).contains(&stride) || capacity == 0 || capacity > 20_000 || mask == 0 {
        return None;
    }
    let slot = (h >> 8) as usize;
    if slot >= capacity {
        return Some(false);
    }
    let flag = u32_at(&read(flags + slot * 4, 4)?, 0);
    if !flag & mask != 0 {
        return Some(false);
    }
    Some(u32_at(&read(base + slot * stride + 0x140, 4)?, 0) == h)
}

fn pool_usage(image: usize) -> Option<(usize, usize)> {
    let pool = u64_at(&read(image + BLIP_POOL, 8)?, 0) as usize;
    let head = read(pool, 0x38)?;
    let (capacity, flags, mask) = (u32_at(&head, 0xc) as usize, u64_at(&head, 0x28) as usize, u32_at(&head, 0x30));
    if capacity == 0 || capacity > 20_000 || mask == 0 {
        return None;
    }
    let all = read(flags, capacity * 4)?;
    // Live as in_pool reads it: every bit of the mask set.
    Some(((0..capacity).filter(|i| !u32_at(&all, i * 4) & mask == 0).count(), capacity))
}

fn allowance(pool: Option<(usize, usize)>, ours: usize) -> usize {
    let Some((live, slots)) = pool else { return 0 };
    slots.saturating_sub(live).saturating_sub(RESERVE).min(LIMIT.saturating_sub(ours)).min(BATCH)
}

fn place(v: [f32; 3]) -> [u64; 2] {
    [u64::from(v[0].to_bits()) | u64::from(v[1].to_bits()) << 32, u64::from(v[2].to_bits())]
}

/// On every call of the shop's hook.
pub(crate) fn tick(image: usize) {
    if OFF.load(Ordering::Relaxed) || image == 0 {
        return;
    }
    let now = STARTED.get_or_init(Instant::now).elapsed().as_millis() as u64;
    if now < NEXT_MS.load(Ordering::Relaxed) || BUSY.swap(true, Ordering::Acquire) {
        return;
    }
    let mut s = STATE.lock().unwrap_or_else(|e| e.into_inner());
    // SAFETY: on the hook's script thread inside a native call; the
    // natives are this build's (business.rs checked the build).
    let rest = unsafe { step(image, &mut s, now) };
    drop(s);
    NEXT_MS.store(now + rest, Ordering::Relaxed);
    BUSY.store(false, Ordering::Release);
}

/// The script thread the mod's blips are made on, if one is chosen (the
/// HUD's prompts are made there too: shophud.rs).
pub(crate) fn host() -> Option<u32> {
    STATE.try_lock().ok().and_then(|s| s.host)
}

const HOST_WINDOW: u64 = 10_000;
const MAX_THREADS: usize = 512;

// Keep the handles and their creators across a load until the pool says
// they are gone. Only the script history belongs to the previous world.
fn new_world(s: &mut State, generation: u64) {
    s.bad_generation = generation;
    s.bad_hosts.clear();
    s.threads.clear();
    s.host = None;
    s.failed_batches = 0;
    s.pool_warning_at = 0;
    s.wanted_at = 0;
    s.checked = 0;
}

fn cool_host(s: &mut State, now: u64) {
    if let Some(thread) = s.host.take() {
        s.bad_hosts.push((thread, now + HOST_WINDOW));
        s.threads.retain(|t| t.thread != thread);
        tracing::info!("shop map: pausing host {thread:#x} for 10 s");
    }
    s.failed_batches = 0;
    s.wanted_at = 0;
}

// Do not switch scripts on a single failed allocation, or if this
// script already owns live markers. A full pool is handled separately.
fn failed_batch(s: &mut State, now: u64) {
    if s.have.is_empty() {
        s.failed_batches = s.failed_batches.saturating_add(1);
        if s.failed_batches >= 3 {
            cool_host(s, now);
        }
    }
}

/// Notes the thread of this call and keeps or picks the host.
fn host_pick(s: &mut State, thread: u32, script: u32, now: u64) {
    let alive = |t: &Seen| now.saturating_sub(t.last) < HOST_WINDOW;
    s.bad_hosts.retain(|&(_, until)| now < until);
    if let Some(t) = s.threads.iter_mut().find(|t| t.thread == thread) {
        if t.script != script || !alive(t) {
            // A reused ID is not evidence of a long-running script.
            if s.host == Some(thread) {
                s.host = None;
                s.failed_batches = 0;
            }
            *t = Seen { thread, script, first: now, last: now, times: 1 };
        } else {
            t.last = now;
            t.times = t.times.saturating_add(1);
        }
    } else {
        if s.threads.len() >= MAX_THREADS {
            s.threads.retain(alive);
        }
        if s.threads.len() < MAX_THREADS {
            s.threads.push(Seen { thread, script, first: now, last: now, times: 1 });
        }
    }
    if s.host.is_some_and(|h| s.threads.iter().any(|t| t.thread == h && alive(t))) {
        return;
    }
    let previous = s.host.take();
    s.failed_batches = 0;
    let pick = s.threads.iter()
        .filter(|t| alive(t) && t.times >= 20 && !s.bad_hosts.iter().any(|&(id, _)| id == t.thread))
        .max_by_key(|t| t.times).copied();
    if let Some(t) = pick {
        tracing::info!("shop map: blips are made on script thread {:#x} (script {:08x}, seen {} times since {} s) from now; was {:x?}", t.thread, t.script, t.times, t.first / 1000, previous);
        s.host = Some(t.thread);
        s.wanted_at = 0;
    }
}

/// The work due; how long until the next look (ms).
///
/// # Safety
/// As `call`.
unsafe fn step(image: usize, s: &mut State, now: u64) -> u64 {
    // SAFETY: by contract, throughout.
    unsafe {
        let thread = call(image + THIS_THREAD, &[])[0] as u32;
        let script = call(image + THIS_SCRIPT, &[])[0] as u32;
        let generation = crate::modsave::generation();
        let new_save = generation != s.bad_generation;
        if new_save {
            new_world(s, generation);
        }
        host_pick(s, thread, script, now);
        if REFRESH.swap(false, Ordering::AcqRel) {
            s.wanted_at = 0;
        }
        if !crate::modsave::ready() {
            s.wanted.clear();
            s.wanted_at = 0;
        } else if now >= s.wanted_at {
            s.wanted_at = now + 2000;
            let mut wanted = Vec::new();
            if s.homes_generation == Some(generation) {
                wanted.extend(home_markers(&s.homes));
            }
            wanted.extend(crate::business::wanted_blips());
            wanted.extend(crate::shopempire::wanted_blips());
            wanted.extend(crate::ce_main::wanted_blips());
            if let Some(pin) = crate::shoprooms::lot::marked_bay() {
                if let Some(name) = crate::shoprooms::lot::marked_name() {
                    wanted.push(Marker::new(pin, &name, Status::Destination));
                }
            }
            s.wanted = catalog(wanted);
        }
        if now >= s.checked && !s.have.is_empty() {
            s.checked = now + 5000;
            let before = s.have.len();
            s.have.retain(|live| {
                // An unreadable entry is never a reason to add a duplicate.
                let there = in_pool(image, live.handle).unwrap_or(true);
                if !there {
                    tracing::info!("shop map: blip {:#x} for {:08x} is gone", live.handle, live.marker.pin.key);
                }
                there
            });
            // A single despawn does not invalidate the other markers' host.
            if s.have.is_empty() && !new_save && crate::modsave::ready() {
                tracing::info!("shop map: all {before} markers gone");
                cool_host(s, now);
                return 100;
            }
        }
        if s.have.len() == s.wanted.len() && s.have.iter().all(|live| s.wanted.contains(&live.marker)) {
            return 100;
        }
        // Only the creating script may rename or release one of its own.
        // Verify the slot and generation first, including during a save switch.
        for i in (0..s.have.len()).rev() {
            let live = &mut s.have[i];
            if live.thread != thread || s.wanted.contains(&live.marker) {
                continue;
            }
            let h = live.handle;
            match in_pool(image, h) {
                None => continue,
                Some(false) => {
                    s.have.swap_remove(i);
                    continue;
                }
                Some(true) => {}
            }
            let key = live.marker.pin.key;
            if let Some(next) = s.wanted.iter().find(|m| m.same_pin(&live.marker)) {
                visibility(image, h, live.marker.visibility(), next.visibility());
                crate::shophud::name_blip(image, h, &next.name);
                live.marker = next.clone();
                tracing::info!("shop map: updated {h:#x} for {key:08x} to {}", next.name);
            } else {
                let mut cell = u64::from(h);
                call(image + REMOVE_BLIP, &[&mut cell as *mut u64 as u64]);
                if cell == 0 {
                    s.have.swap_remove(i);
                    tracing::info!("shop map: blip {h:#x} for {key:08x} removed");
                }
            }
        }
        let missing = |m: &&Marker| !s.have.iter().any(|live| live.marker.pin.key == m.pin.key);
        let mut pending = s.wanted.iter().filter(missing).take(BATCH).peekable();
        if pending.peek().is_none() {
            return 100;
        }
        if s.host != Some(thread) {
            return 0;
        }
        let pool = pool_usage(image);
        let limit = allowance(pool, s.have.len());
        if limit == 0 {
            if now >= s.pool_warning_at {
                tracing::warn!("shop map: waiting for marker space, pool {pool:?}, live {}, wanted {}, reserve {RESERVE}", s.have.len(), s.wanted.len());
                s.pool_warning_at = now + HOST_WINDOW;
            }
            return 500;
        }
        s.pool_warning_at = 0;
        let batch: Vec<_> = pending.take(limit).cloned().collect();
        for marker in batch {
            let w = marker.pin;
            let args = marker.coordinate_args();
            let h = call(image + BLIP_ADD_FOR_COORDS, &args)[0] as u32;
            if h == 0 {
                tracing::warn!("shop map: no blip made for {:08x} at ({:.2} {:.2} {:.2})", w.key, w.at[0], w.at[1], w.at[2]);
                failed_batch(s, now);
                return 500;
            }
            s.failed_batches = 0;
            call(image + SET_BLIP_SPRITE, &[u64::from(h), u64::from(w.sprite), 1]);
            visibility(image, h, None, marker.visibility());
            if w.label != 0 {
                call(image + SET_BLIP_LABEL, &[u64::from(h), u64::from(w.label)]);
            }
            crate::shophud::name_blip(image, h, &marker.name);
            tracing::info!("shop map: blip {h:#x} made for {:08x} at ({:.2} {:.2} {:.2}), sprite {:08x} label {:08x}; pool before batch {pool:?}, style {:08x}", w.key, w.at[0], w.at[1], w.at[2], w.sprite, w.label, args[0]);
            s.have.push(Live { marker, handle: h, thread });
        }
        s.checked = now + 1000;
        100
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn homes_follow_the_door_table_including_the_vacation_home() {
        let homes = home_markers(&[]);
        let count = crate::shopentry::WAYS.iter().filter(|way| crate::shopentry::is_home(way)).count();
        assert_eq!(homes.len(), count);
        assert!(homes.iter().all(|m| m.status == Status::ForSale && m.pin.sprite == HOME_SPRITE));
        let vacation = homes.iter().find(|m| m.pin.key == crate::shopentry::BELVILLE).unwrap();
        assert_eq!(vacation.name, "RASPUTIN's vacation home");
        let [x, y, z, _] = crate::shopentry::door_of(vacation.pin.key).unwrap();
        assert_eq!(vacation.pin.at, [x, y, z - 0.5]);
        let updated = home_markers(&[vacation.pin, homes[0].pin]);
        assert!(updated.iter().any(|m| m.same_pin(vacation) && m.status == Status::Owned && m.name == vacation.name));
        assert!(updated[0].same_pin(&homes[0]));
        assert!(updated[0].name.ends_with("(Owned)"));
        assert!(homes[0].name.ends_with("(For sale)"));
    }

    #[test]
    fn all_sites_fit_alongside_buyers_and_a_marked_bay() {
        let mut markers = home_markers(&[]);
        let home_count = markers.len();
        let businesses = crate::business::business_markers(&vec![false; crate::business::BUSINESSES.len()]);
        for (business, marker) in crate::business::BUSINESSES.iter().zip(&businesses) {
            assert_eq!(marker.pin.key, business.key);
            assert_eq!(marker.pin.sprite, crate::business::SPRITE);
            if let Some(door) = business.blip {
                assert_eq!(marker.pin.at, door);
            }
        }
        markers.extend(businesses);
        let empire = crate::shopempire::empire_markers(true, true, |i| i == 0);
        let buyers = crate::shopempire::SELL_POINTS.len();
        assert_eq!(empire.iter().filter(|m| m.status == Status::Destination).count(), buyers);
        assert_eq!(empire[0].status, Status::Owned);
        assert_eq!(empire[1].status, Status::ForSale);
        let locked = crate::shopempire::empire_markers(false, false, |_| false);
        assert_eq!(locked.len(), crate::shopempire::OPS.len());
        assert!(locked.iter().all(|m| m.status == Status::Locked));
        assert!(locked[0].same_pin(&empire[0]));
        markers.extend(empire);
        let total = home_count + crate::business::BUSINESSES.len() + crate::shopempire::OPS.len() + buyers;
        assert_eq!(catalog(markers).len(), total);
        assert!(total < LIMIT);
    }

    #[test]
    fn full_map_listings_use_the_stock_property_style_in_the_native_call() {
        let mut sites = home_markers(&[]);
        assert_eq!(sites.len(), 10);
        sites.extend(crate::business::business_markers(&[false; 7]));
        sites.extend(crate::shopempire::empire_markers(false, false, |_| false));
        let sites = catalog(sites);
        assert_eq!(sites.len(), 22);
        for m in sites {
            assert!(!m.name.is_empty());
            let [xy, z] = place(m.pin.at);
            assert_eq!(m.coordinate_args(), [0xfa79_d23f, xy, z]);
            let owned = Marker::new(m.pin, "Purchased", Status::Owned);
            assert!(m.same_pin(&owned));
            assert_eq!(owned.coordinate_args(), m.coordinate_args());
            assert_eq!(owned.visibility(), Some(0x5252_1b55));
            assert_eq!(m.visibility(), Some(0xb170_e8af));
        }
    }

    #[test]
    fn only_a_marked_parking_bay_is_a_long_range_objective() {
        let alternatives = crate::shopempire::empire_markers(true, true, |_| true);
        assert!(alternatives.iter().all(|m| m.coordinate_args()[0] == 0xfa79_d23f));
        let bay = Want { key: crate::shoprooms::lot::LOT, at: [1., 2., 3.], sprite: 0x79b2_3f08, label: 0 };
        assert_eq!(Marker::new(bay, "Bay 4", Status::Destination).visibility(), None);
        assert!(alternatives.iter().all(|m| m.visibility() == Some(0x5252_1b55)));
        assert_eq!(Marker::new(bay, "Bay 4", Status::Destination).coordinate_args()[0], 0x1857_a152);
    }

    #[test]
    fn suppress_duplicate_keys_and_doors_and_reject_unknown_locations() {
        let pin = Want { key: 1, at: [1., 2., 3.], sprite: HOME_SPRITE, label: 0 };
        let owned = Marker::new(pin, "Home", Status::Owned);
        let items = catalog(vec![
            Marker::new(pin, "Home", Status::ForSale),
            Marker::new(Want { key: 2, ..pin }, "Other listing", Status::ForSale),
            Marker::new(Want { key: 3, at: [0., 0., -1000.5], ..pin }, "Unknown", Status::ForSale),
            Marker::new(Want { key: 4, at: [0., f32::NAN, 0.], ..pin }, "Invalid", Status::ForSale),
            owned.clone(),
        ]);
        assert_eq!(items, [owned]);
    }

    #[test]
    fn host_requalifies_after_a_map_rebuild_or_rejected_start() {
        let mut s = State::default();
        for now in 0..20 { host_pick(&mut s, 7, 123, now); }
        assert_eq!(s.host, Some(7));
        failed_batch(&mut s, 100);
        failed_batch(&mut s, 600);
        assert_eq!(s.host, Some(7));
        failed_batch(&mut s, 1100);
        assert_eq!(s.host, None);
        for now in 1101..1121 { host_pick(&mut s, 7, 123, now); }
        assert_eq!(s.host, None);
        host_pick(&mut s, 7, 123, 1100 + HOST_WINDOW);
        assert_eq!(s.host, Some(7));
        cool_host(&mut s, 12000);
        for now in 12001..12021 { host_pick(&mut s, 8, 222, now); }
        assert_eq!(s.host, Some(8));
        new_world(&mut s, 2);
        assert!(s.bad_hosts.is_empty() && s.threads.is_empty() && s.host.is_none());
        for now in 12100..12120 { host_pick(&mut s, 7, 123, now); }
        assert_eq!(s.host, Some(7));
    }

    #[test]
    fn expired_thread_ids_do_not_exhaust_or_hijack_host_selection() {
        let mut s = State::default();
        for id in 1..=MAX_THREADS as u32 { host_pick(&mut s, id, 77, 1); }
        assert_eq!(s.threads.len(), MAX_THREADS);
        for now in 1..=20 { host_pick(&mut s, 1000, 456, HOST_WINDOW + now); }
        assert_eq!(s.host, Some(1000));
        assert_eq!(s.threads.len(), 1);
        host_pick(&mut s, 1000, 777, HOST_WINDOW + 21);
        assert_eq!(s.host, None);
        assert_eq!(s.threads[0].times, 1);
    }

    #[test]
    fn respect_pool_capacity_and_local_budget() {
        assert_eq!(allowance(None, 0), 0);
        assert_eq!(allowance(Some((100, 99)), 0), 0);
        assert_eq!(allowance(Some((100, 100 + RESERVE)), 0), 0);
        assert_eq!(allowance(Some((100, 102 + RESERVE)), 0), 2);
        assert_eq!(allowance(Some((100, 1000)), LIMIT - 1), 1);
        assert_eq!(allowance(Some((100, 1000)), 0), BATCH);
    }
}
