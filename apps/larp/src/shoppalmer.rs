//! Keep local ambient guards from attacking an owner at that property.
//! All changes belong to one validated character in one save generation.

use super::{DOES_ENTITY_EXIST, GET_ENTITY_MODEL, IS_MISSION_ENTITY, call, dist, people_within};
use crate::{business, modaddr::Addr, shop::{INVENTORY_ID_FROM_PED, joaat}, shopempire, shopentry};
use std::collections::HashMap;
use std::sync::OnceLock;

const PALMER: usize = 4;
const WATSON: u32 = 0x398a_64a7;
const ALLY: u32 = joaat(b"rel_player_ally");
const COUNT_WITH_ITEMID: Addr = Addr(0x3e8_a820);
const ENTITY_SCRIPT: Addr = Addr(0x3c0_a820);

// Each released ambient guard's model and group in GuardStay, in the
// order of shopempire::OPS. A group by itself also includes civilians.
const GUARDS: [(u64, u32); 5] = [
    (0x9bf5_4474_92ae_efe2, 0x0072_a73d),
    (0x6ee1_5340_10e2_4b98, 0x618c_aa60),
    (0x575a_b5e9_b004_66e4, 0xcc7d_7358),
    (0x760b_4753_9ccb_62ef, 0x8c74_960f),
    (0xe3a7_4c7b_8720_055e, 0x6548_cab1),
];
// GuardCheck, The Vault. Its bouncers normally left the owner alone.
const BOUNCER: (u64, u32) = (0xf634_49a8_e51d_b6a3, joaat(b"rel_bouncer"));

// The same resolved calls used by shopguards, shopcruise and shopbribes.
pub(super) const GET_REL: Addr = Addr(0x4bc_d6a0);
pub(super) const IN_COMBAT: Addr = Addr(0x3cd_46a0);
const SET_REL: Addr = Addr(0x4bd_a5d0);
const IS_A_PLAYER: Addr = Addr(0x4bc_fb50);
const IS_PED_A_COP: Addr = Addr(0x3e8_c080);
const DEAD_OR_DYING: Addr = Addr(0x4bd_0030);
const EVENTS_BLOCKED: Addr = Addr(0x4bc_a690);
const BLOCK_EVENTS: Addr = Addr(0x4bd_5cb0);
const CUTSCENE: Addr = Addr(0x4bf_56c0);

type Ped = [u64; 2];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Site {
    Way(u32),
    Business(u32),
    Operation(usize),
    UnmappedPair,
    Parking,
}

impl Site {
    fn label(self) -> &'static str {
        match self {
            Self::Way(WATSON) => "watson",
            Self::Operation(PALMER) => "palmer",
            Self::Way(key) => shopentry::WAYS.iter().find(|w| w.key == key).map_or("Persistence Road Garage", |w| w.name),
            Self::Business(key) => business::BUSINESSES.iter().find(|b| b.key == key).map_or("business", |b| b.name),
            Self::Operation(i) => shopempire::OPS[i].name,
            Self::UnmappedPair => "Diablo or Pegassi garage",
            Self::Parking => "Vice Dock parking",
        }
    }

    fn owns_with(self, count: impl Fn(u32) -> bool) -> bool {
        match self {
            // JuiceMarket: the guards do not let the owner of a rented home in.
            Self::Way(key) if crate::homerent::rented(key) => false,
            Self::Way(shopentry::BELVILLE) => shopentry::owned(shopentry::BELVILLE),
            Self::Way(key) => count(key),
            Self::Business(key) => business::owns(key),
            Self::Operation(i) => shopempire::owns_op(i) == Some(true),
            // See shopphotos::LOOSE_GARAGES. The two unnamed keys have no
            // confirmed order, and the Bayside key may refer to Diablo in
            // game data. Require every candidate deed at these two markers.
            Self::UnmappedPair => count(0x1d28_5cdb) && count(0x3bb3_ec12) && count(0x242f_09fb),
            Self::Parking => larp_hle::settings::shop::lotlist::inventory().bays > 0,
        }
    }

    fn accepts(self, model: u64, group: u32, attacking: bool) -> bool {
        let pair = (model, group);
        if pair == BOUNCER {
            return attacking && matches!(self, Self::Business(_));
        }
        let Some(faction) = GUARDS.iter().position(|&g| g == pair) else { return false };
        // Only preempt a location's own guard. Elsewhere there must be
        // a direct attack against the current owner at this exact site.
        attacking || self == Self::Operation(faction) || (self == Self::Way(WATSON) && faction == PALMER)
    }
}

#[derive(Clone, Copy)]
struct Area {
    site: Site,
    at: [f32; 3],
    radius: f32,
}

fn point([x, y, z, _]: [f32; 4]) -> [f32; 3] {
    [x, y, z]
}

// Resolve the nearest location before checking its deed. Owning a room
// must not turn the neighbouring motel's doorway into owned ground.
fn areas() -> &'static [Area] {
    static AREAS: OnceLock<Vec<Area>> = OnceLock::new();
    AREAS.get_or_init(|| {
        let mut areas = Vec::new();
        for w in &shopentry::WAYS {
            if business::is_business(w.key) {
                continue; // Delights is already covered by its business record.
            }
            let site = Site::Way(w.key);
            let at = point(w.door());
            let radius = match w.key {
                WATSON => 18.0,
                0x16aa_abe0 | 0x85e7_36e9 => 5.0,
                _ if w.made.is_none() => 9.0,
                _ => 12.0,
            };
            areas.push(Area { site, at, radius });
        }
        // Three garage markers without a shopentry::Way. CptnTrainer map
        // data (CC BY 4.0), as in shopphotos::LOOSE_GARAGES.
        areas.push(Area { site: Site::Way(0x846a_e545), at: [-1709.16, 2633.99, 14.01], radius: 9.0 });
        for at in [[-1364.96, -378.16, 4.17], [-2.88, -1002.5, 5.33]] {
            areas.push(Area { site: Site::UnmappedPair, at, radius: 9.0 });
        }
        for b in &business::BUSINESSES {
            areas.push(Area { site: Site::Business(b.key), at: point(b.spot), radius: 16.0 });
        }
        for (i, op) in shopempire::OPS.iter().enumerate() {
            areas.push(Area { site: Site::Operation(i), at: point(op.spot), radius: if i == PALMER { 65.0 } else { 20.0 } });
        }
        // Some homes have a separate furnished interior, including Vice
        // Seven's remote shell. Do not include transient ship rooms.
        for room in super::table() {
            let site = if let Some(key) = room.home.filter(|&key| shopentry::WAYS.iter().any(|w| w.key == key)) {
                Site::Way(key)
            } else if let Some(key) = room.business.filter(|&key| business::is_business(key)) {
                Site::Business(key)
            } else {
                continue;
            };
            areas.push(Area { site, at: room.at, radius: room.radius.min(28.0) });
        }
        areas
    })
}

fn locate(pos: [f32; 3]) -> Option<Area> {
    if !pos.iter().all(|n| n.is_finite()) {
        return None;
    }
    let mut best = f32::INFINITY;
    let mut found = None;
    for &area in areas() {
        let d = dist(pos, area.at);
        if d <= area.radius && d < best {
            best = d;
            found = Some(area);
        }
    }
    // The lot is a rotated rectangle. Its diameter is under 80 metres.
    found.or_else(|| super::lot::on_lot(pos).then_some(Area { site: Site::Parking, at: pos, radius: 40.0 }))
}

// SAFETY: live player on the maker thread, as in shopentry::step. Do not
// reuse the four-second door cache across a save or character switch.
unsafe fn owner_area(image: usize, me: Ped, pos: [f32; 3]) -> Option<Area> {
    let area = locate(pos)?;
    let owns = area.site.owns_with(|key| {
        if image + INVENTORY_ID_FROM_PED == 0 || image + COUNT_WITH_ITEMID == 0 {
            return false;
        }
        unsafe {
            let inv = call(image + INVENTORY_ID_FROM_PED, &me)[0] as u32;
            inv != 0 && call(image + COUNT_WITH_ITEMID, &[u64::from(inv), u64::from(key), 0])[0] as i64 > 0
        }
    });
    owns.then_some(area)
}

#[derive(Default)]
pub(super) struct Dock {
    generation: u64,
    next_scan: u64,
    // Full handle and model. Never restore a group on a reused handle.
    changed: HashMap<(Ped, u64), Change>,
}

struct Change {
    site: Site,
    group: u32,
    blocked_by_us: bool,
    fighting: bool,
}

impl Change {
    fn started_attack(&mut self, fighting: bool) -> bool {
        let started = fighting && !self.fighting;
        self.fighting = fighting;
        started
    }

    fn applies(&self, site: Site, current: u32) -> bool {
        self.site == site && current == ALLY
    }
}

// SAFETY: only on the maker thread, with a handle from the current world.
unsafe fn ambient(image: usize, ped: Ped, model: u64) -> bool {
    unsafe {
        call(image + DOES_ENTITY_EXIST, &ped)[0] & 255 != 0
            && call(image + GET_ENTITY_MODEL, &ped)[0] == model
            && call(image + IS_A_PLAYER, &ped)[0] & 255 == 0
            && call(image + IS_MISSION_ENTITY, &ped)[0] & 255 == 0
            && call(image + ENTITY_SCRIPT, &ped)[0] as u32 == 0
            && call(image + IS_PED_A_COP, &ped)[0] & 255 == 0
            && call(image + DEAD_OR_DYING, &[ped[0], ped[1], 1])[0] & 255 == 0
    }
}

impl Dock {
    fn current(&mut self, generation: u64, ready: bool) -> bool {
        // World handles cannot be used after a load, even on a same-save reload.
        if self.generation != generation || !ready {
            self.changed.clear();
            self.next_scan = 0;
            self.generation = generation;
        }
        ready
    }

    /// # Safety
    /// Called on the maker thread with the current player and game image.
    pub(super) unsafe fn tick(&mut self, image: usize, me: Ped, pos: [f32; 3], now: u64) {
        if !self.current(crate::modsave::generation(), crate::modsave::ready()) || now < self.next_scan {
            return;
        }
        self.next_scan = now + 350;
        // SAFETY: the current player's inventory is read only at a nearby site.
        let owned = unsafe { owner_area(image, me, pos) };
        if owned.is_none() && self.changed.is_empty() {
            return;
        }
        // A missing classification call must not look like an ambient character.
        if [super::PED_POOL, super::ENTITY_HANDLE, DOES_ENTITY_EXIST, GET_ENTITY_MODEL,
            GET_REL, SET_REL, IS_A_PLAYER, IS_MISSION_ENTITY, ENTITY_SCRIPT, IS_PED_A_COP, DEAD_OR_DYING,
            CUTSCENE, IN_COMBAT, super::CLEAR_PED_TASKS_NOW, EVENTS_BLOCKED, BLOCK_EVENTS]
            .iter().any(|&a| image + a == 0) {
            return;
        }
        // SAFETY: maker thread. Recheck the full handle and model before
        // touching a guard and again before returning it to the title.
        unsafe {
            let active = owned.filter(|_| call(image + CUTSCENE, &[])[0] & 255 == 0
                && !crate::shophud::title_objective_shows(image)
                && call(image + DEAD_OR_DYING, &[me[0], me[1], 1])[0] & 255 == 0);
            let mut previous = std::mem::take(&mut self.changed);
            if let Some(area) = active {
                let site = area.site;
                let label = site.label();
                for (ped, model, at) in people_within(image, pos, 2.0 * area.radius) {
                    if ped == me || (model != BOUNCER.0 && !GUARDS.iter().any(|g| g.0 == model))
                        || locate(at).is_none_or(|a| a.site != site)
                        || !ambient(image, ped, model) {
                        continue;
                    }
                    let group = call(image + GET_REL, &ped)[0] as u32;
                    let key = (ped, model);
                    let fighting = call(image + IN_COMBAT, &[ped[0], ped[1], me[0], me[1]])[0] & 255 != 0;
                    let mut change = if let Some(old) = previous.remove(&key) {
                        if !old.applies(site, group) {
                            previous.insert(key, old);
                            continue;
                        }
                        old
                    } else {
                        if !site.accepts(model, group, fighting) {
                            continue;
                        }
                        let blocked = call(image + EVENTS_BLOCKED, &ped)[0] & 255 != 0;
                        call(image + SET_REL, &[ped[0], ped[1], u64::from(ALLY)]);
                        if call(image + GET_REL, &ped)[0] as u32 != ALLY {
                            continue;
                        }
                        if !blocked {
                            call(image + BLOCK_EVENTS, &[ped[0], ped[1], 1]);
                        }
                        let after = call(image + EVENTS_BLOCKED, &ped)[0] & 255 != 0;
                        tracing::info!("{label}: local {model:#018x} group {group:08x} now friendly to owner, events blocked {blocked} -> {after}");
                        Change { site, group, blocked_by_us: !blocked && after, fighting: false }
                    };
                    if change.started_attack(fighting) {
                        call(image + super::CLEAR_PED_TASKS_NOW, &[ped[0], ped[1], 0, 0]);
                        tracing::info!("{label}: local {model:#018x} stopped fighting owner");
                    }
                    self.changed.insert(key, change);
                }
            }
            // Either party left, ownership changed or a story event started.
            // A script that took over the character owns its new assignments.
            for ((ped, model), change) in previous {
                if !ambient(image, ped, model) {
                    continue;
                }
                let label = change.site.label();
                let original = change.group;
                if call(image + GET_REL, &ped)[0] as u32 == ALLY {
                    call(image + SET_REL, &[ped[0], ped[1], u64::from(original)]);
                }
                if change.blocked_by_us {
                    call(image + BLOCK_EVENTS, &[ped[0], ped[1], 0]);
                }
                let group = call(image + GET_REL, &ped)[0] as u32;
                let blocked = call(image + EVENTS_BLOCKED, &ped)[0] & 255 != 0;
                tracing::info!("{label}: local {model:#018x} on departure group {group:08x}, original {original:08x}, events blocked {blocked}");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn site(pos: [f32; 3]) -> Option<Site> {
        locate(pos).map(|a| a.site)
    }

    #[test]
    fn covers_the_sale_catalogue_with_separate_deeds() {
        for w in &shopentry::WAYS {
            let owner = if business::is_business(w.key) { Site::Business(w.key) } else { Site::Way(w.key) };
            assert_eq!(site(point(w.door())), Some(owner), "{}", w.name);
            if !matches!(owner, Site::Business(_) | Site::Way(shopentry::BELVILLE)) {
                assert!(owner.owns_with(|key| key == w.key));
                assert!(!owner.owns_with(|key| key != w.key));
            }
        }
        for (i, op) in shopempire::OPS.iter().enumerate() {
            assert_eq!(site(point(op.spot)), Some(Site::Operation(i)));
        }
        for b in &business::BUSINESSES {
            assert_eq!(site(point(b.spot)), Some(Site::Business(b.key)));
        }
        assert_eq!(site([-1709.16, 2633.99, 14.01]), Some(Site::Way(0x846a_e545)));
        for pos in [[-1364.96, -378.16, 4.17], [-2.88, -1002.5, 5.33]] {
            assert_eq!(site(pos), Some(Site::UnmappedPair));
        }
        let candidates = [0x1d28_5cdb, 0x3bb3_ec12, 0x242f_09fb];
        for missing in candidates {
            assert!(!Site::UnmappedPair.owns_with(|k| k != missing));
        }
        assert!(Site::UnmappedPair.owns_with(|k| candidates.contains(&k)));
        assert_eq!(site([-42.73, 33.25, 1.95]), Some(Site::Parking));
        assert_eq!(site([-42.73, 33.25, 20.0]), None);
    }

    #[test]
    fn yard_and_vertical_limits() {
        assert_eq!(site([-4592.54, -2924.95, 2.60]), Some(Site::Way(WATSON)));
        assert_eq!(site([-4593.30, -2922.30, 2.15]), Some(Site::Way(WATSON)));
        assert_eq!(site([-4610.25, -2926.61, 5.73]), None);
        assert_eq!(site([-4590.25, -2926.61, 25.0]), None);
        assert_eq!(site([-5388.6, -3117.5, 7.0]), Some(Site::Operation(PALMER)));
        assert_eq!(site([-5428.0, -3132.0, 4.0]), None);
        assert_eq!(site([-5355.67, -3131.72, 100.0]), None);
        assert_eq!(site([f32::NAN; 3]), None);
        assert_ne!(site([-5374.71, 3483.87, 66.17]), site([-5369.45, 3474.41, 66.18]));
    }

    #[test]
    fn model_and_group_both_required() {
        assert_eq!(ALLY, 0xa448_ef1c);
        assert_eq!(BOUNCER, (crate::shoprooms::mm3("s_m_m_aa_bouncerhigh_00"), 0x94a3_15b3));
        let names = ["kingfishers", "m7mara", "koltandassoc", "finalchapter", "polillanegra"];
        for (i, (model, group)) in GUARDS.into_iter().enumerate() {
            assert_eq!(model, crate::shoprooms::mm3(&format!("g_m_m_{}_grd_00", names[i])));
            let local = Site::Operation(i);
            assert!(local.accepts(model, group, false));
            assert!(!local.accepts(1, group, true));
            assert!(!local.accepts(model, 1, true));
            assert!(!local.accepts(model, ALLY, true));
            assert!(!Site::Parking.accepts(model, group, false));
            assert!(Site::Parking.accepts(model, group, true));
            assert_eq!(Site::Way(WATSON).accepts(model, group, false), i == PALMER);
        }
        let club = Site::Business(business::BUSINESSES[5].key);
        assert!(!club.accepts(BOUNCER.0, BOUNCER.1, false));
        assert!(club.accepts(BOUNCER.0, BOUNCER.1, true));
        assert!(!Site::Way(WATSON).accepts(BOUNCER.0, BOUNCER.1, true));
    }

    #[test]
    fn only_cancel_once_per_attack_and_forget_old_world_handles() {
        let mut change = Change { site: Site::Way(WATSON), group: GUARDS[PALMER].1, blocked_by_us: true, fighting: false };
        assert!(!change.started_attack(false));
        assert!(change.started_attack(true));
        assert!(!change.started_attack(true));
        assert!(!change.started_attack(false));
        assert!(change.started_attack(true));
        assert!(change.applies(Site::Way(WATSON), ALLY));
        assert!(!change.applies(Site::Operation(PALMER), ALLY));
        assert!(!change.applies(Site::Way(WATSON), change.group));
        let mut dock = Dock::default();
        dock.changed.insert(([1, 2], GUARDS[PALMER].0), change);
        assert!(dock.current(0, true));
        assert_eq!(dock.changed.len(), 1);
        assert!(dock.current(1, true));
        assert!(dock.changed.is_empty());
        assert!(!dock.current(1, false));
    }
}
