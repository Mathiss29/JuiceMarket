//! A way into the properties the player owns (house-entry work,
//! 2026-12-10): standing at a property's door with the shop on, the hint
//! panel offers "Y  Enter <name>"; Y puts the player inside the interior the
//! table names (pinned first, PIN_INTERIOR_IN_MEMORY 0x3e8e980, entered
//! when IS_INTERIOR_READY 0x3e8bdf0 says so or after 3 s); standing where he
//! came in, "Y  Leave" puts him back outside the door, facing away from it.
//! Only for properties the player's inventory holds (the item count, as the
//! shop's purchase checks). In memory only; the title's files are not
//! touched. `LARP_SHOP_ENTRY=0` turns it off.
//!
//! The table is data: a property key, its door (a place and the heading to
//! face when leaving) and the place inside (a place and a heading). The
//! garages' doors are their map points (CptnTrainer's map data, CC BY 4.0,
//! upstream GTAVIMap); the places inside are where GET_INTERIOR_AT_COORDS
//! found the garage's interior (`LARP_SHOP_SURVEY`, run 90).

use crate::modaddr::Addr;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Instant;

use crate::shopprompt::Source;

use crate::shop::call;
use crate::shoprooms::doors::{self, PENTHOUSE};

const GET_ENTITY_COORDS: Addr = Addr(0x3c0_9d00);
const SET_ENTITY_COORDS: Addr = Addr(0x3c1_3760);
const SET_ENTITY_HEADING: Addr = Addr(0x3c1_3b80);
const GET_INTERIOR_FROM_ENTITY: Addr = Addr(0x3e8_5e00);
const GET_INTERIOR_AT_COORDS: Addr = Addr(0x3e8_5d40);
const PIN_INTERIOR: Addr = Addr(0x3e8_e980);
const UNPIN_INTERIOR: Addr = Addr(0x3e9_2fc0);
const IS_INTERIOR_READY: Addr = Addr(0x3e8_bdf0);
const REQUEST_COLLISION_AT_COORD: Addr = Addr(0x446_9e80);
const INVENTORY_ID_FROM_PED: Addr = Addr(0x3e8_a2d0);
const COUNT_WITH_ITEMID: Addr = Addr(0x3e8_a820);
/// IS_PED_IN_ANY_VEHICLE (ped 2 cells, three flags; handler 0x144bf5e90):
/// no door is offered from a vehicle (Y gets the player out of one).
const IN_ANY_VEHICLE: Addr = Addr(0x4bf_5e90);
/// GET_GROUND_Z_AND_NORMAL_FOR_3D_COORD (place 2 cells, ground out*,
/// normal out*; handler 0x143e85910): the first surface below a place.
const GROUND_Z: Addr = Addr(0x3e8_5910);
/// NEW_LOAD_SCENE_START_SPHERE (place 2, radius f32, flags) -> bool,
/// IS_LOAD_SCENE_LOADED () -> bool, NEW_LOAD_SCENE_STOP () [D: int13]. The
/// door area is loaded before the player is put back there (run 157: from
/// the condo, 3.4 km away, he saw low-detail blocks for a few seconds).
const LOAD_SCENE_SPHERE: Addr = Addr(0x446_0840);
const IS_LOAD_SCENE_LOADED: Addr = Addr(0x445_fa60);
const LOAD_SCENE_STOP: Addr = Addr(0x446_08b0);
/// How long the leave waits for the door area at most.
const LEAVE_WAIT_MS: u64 = 6000;

/// One way in: the property, its name on the hint, the point on the map
/// at its door and the place GET_INTERIOR_LOCATION_AND_NAMEHASH gives for
/// its interior (run 90's survey). The door outside and the place inside
/// are made from the two: [`Way::door`], [`Way::inside`].
pub(crate) struct Way {
    pub(crate) key: u32,
    pub(crate) name: &'static str,
    pub(crate) mark: [f32; 3],
    pub(crate) interior: [f32; 3],
    /// A way the mod makes itself (a property with no door of its own, put
    /// into an interior elsewhere): the door outside and the place inside,
    /// each x, y, z, heading. None for a garage (made from mark/interior).
    pub(crate) made: Option<([f32; 4], [f32; 4])>,
}

/// Heading (degrees, 0 north, counter-clockwise as the title's) that faces
/// along (dx, dy).
fn heading(dx: f32, dy: f32) -> f32 {
    (-dx).atan2(dy).to_degrees().rem_euclid(360.0)
}

impl Way {
    /// From the door towards the interior's place, flat, of length 1.
    fn inward(&self) -> (f32, f32) {
        let (dx, dy) = (self.interior[0] - self.mark[0], self.interior[1] - self.mark[1]);
        let n = (dx * dx + dy * dy).sqrt().max(0.01);
        (dx / n, dy / n)
    }

    /// Where the player stands to go in, and is put when he leaves: 1 m
    /// outside the map point, facing away from the door.
    pub(crate) fn door(&self) -> [f32; 4] {
        if let Some((door, _)) = self.made {
            if door == [0.0; 4] {
                // Found at run time (`find_door`) and kept.
                let found = FOUND.lock().unwrap_or_else(|e| e.into_inner());
                return found.iter().find(|f| f.0 == self.key).map_or([0.0, 0.0, -1000.0, 0.0], |f| f.1);
            }
            return door;
        }
        let (dx, dy) = self.inward();
        [self.mark[0] - dx, self.mark[1] - dy, self.mark[2] + 0.5, heading(-dx, -dy)]
    }

    /// Where the player is put inside: 1.5 m in from the map point, facing
    /// in (in run 90 a place 3 m in stood on the parked car).
    pub(crate) fn inside(&self) -> [f32; 4] {
        // A home the mod furnishes (shoprooms.rs table: `room ... home <key>
        // enter ...`) leads into its own room.
        if let Some(enter) = crate::shoprooms::home_inside(self.key) {
            return enter;
        }
        if let Some((_, inside)) = self.made {
            return inside;
        }
        let (dx, dy) = self.inward();
        [self.mark[0] + dx * 1.5, self.mark[1] + dy * 1.5, self.mark[2] + 0.5, heading(dx, dy)]
    }
}

/// The garages whose map point (CptnTrainer's map data, CC BY 4.0) has a
/// name of the shop's 30, with the interior run 90's survey found there
/// (the one with the most grid hits).
pub(crate) static WAYS: [Way; 29] = [
    Way { key: 0xd113_02f8, name: "7th Avenue Garage", mark: [-1406.87, -698.48, 3.71], interior: [-1407.81, -693.08, 2.17], made: None },
    Way { key: 0x2579_7657, name: "Atlantic Court Garage", mark: [1825.42, 1020.52, 4.0], interior: [1819.98, 1020.57, 2.85], made: None },
    Way { key: 0x3ce7_6600, name: "Mitchel Auto Center", mark: [-5449.5, 3593.83, 68.48], interior: [-5442.11, 3595.83, 67.0], made: None },
    Way { key: 0x54b8_0379, name: "McClane Garage", mark: [-2349.46, -3426.35, 9.65], interior: [-2343.72, -3427.03, 8.15], made: None },
    Way { key: 0x4b6d_c92f, name: "Store n' Bolt", mark: [-2919.57, 4216.14, 24.3], interior: [-2926.28, 4212.76, 22.62], made: None },
    Way { key: 0x7223_969a, name: "Wyatt Motors", mark: [-2681.13, 4032.7, 25.13], interior: [-2685.95, 4030.27, 23.47], made: None },
    Way { key: 0x4035_403b, name: "Vela Rota Drive Garage", mark: [-6836.04, 16.82, 9.45], interior: [-6841.39, 16.05, 8.11], made: None },
    Way { key: 0x1d29_20c4, name: "Bonita Court Garage", mark: [1510.8, 2053.22, 5.94], interior: [1507.82, 2057.77, 4.56], made: None },
    Way { key: 0xba1c_a319, name: "Domestic Timbers Garage", mark: [-1820.44, 442.46, 3.66], interior: [-1825.82, 442.06, 2.5], made: None },
    Way { key: 0x5f52_94a6, name: "Scuttlebutt Drive Garage", mark: [-2326.72, -5702.18, 4.37], interior: [-2325.49, -5705.67, 2.85], made: None },
    Way { key: 0x3a65_e599, name: "Paradise Garage", mark: [-3988.59, -3005.88, 5.15], interior: [-3989.62, -3000.59, 3.9], made: None },
    Way { key: 0xa5e2_22d4, name: "Caledonia Boulevard Garage", mark: [-670.73, 1385.55, 3.73], interior: [-673.11, 1382.71, 2.08], made: None },
    Way { key: 0x7225_4fb4, name: "Thompson Court Garage", mark: [1655.13, 443.26, 3.57], interior: [1660.64, 442.1, 2.02], made: None },
    Way { key: 0x8239_8b06, name: "Shore Court Garage", mark: [1951.15, 862.26, 4.71], interior: [1947.46, 862.53, 3.22], made: None },
    Way { key: 0x03a8_c82a, name: "Del Rio Boulevard Garage", mark: [-978.27, 1382.35, 5.05], interior: [-978.28, 1376.91, 3.49], made: None },
    Way { key: 0x6a1e_2fa5, name: "Southside Storage", mark: [-1410.8, -1281.43, 3.39], interior: [-1414.22, -1287.09, 2.1], made: None },
    Way { key: 0xbb1c_2bf6, name: "NE 15th Street Garage", mark: [-343.35, 1709.15, 3.92], interior: [-348.22, 1712.06, 2.04], made: None },
    Way { key: 0x6b73_f22b, name: "Port Gellhorn Station Garage", mark: [-6626.43, 3654.51, 5.42], interior: [-6628.1, 3659.89, 4.27], made: None },
    // Made by the mod (the owner: "make interiors if needed"): property
    // 01c675fb has no name and no place of its own (run 89/90); bought, it
    // is a penthouse: the door is Pegassi Residences' entrance (the game's
    // blip there, run 91), the place inside the penthouse at the top of the
    // tower (interior 0x60a01, where run 93's move stood ready).
    Way {
        key: 0x01c6_75fb,
        name: "Pegassi Penthouse",
        mark: [-28.60, -939.30, 9.70],
        interior: [0.47, -943.63, 183.33],
        made: Some(([-28.60, -939.30, 10.20, 0.0], [-6.43, -966.41, 186.0, 200.0])),
    },
    // The other eight places with no name of their own made into homes
    // (2026-12-11, lead's task). Interiors and the places inside: run 96's
    // scout (the interior's own place, 1 m up; the player stood there on a
    // floor, frames look96\frames). Doors: run 99's probe (open sky at the
    // floor's height next to the room; the player stood outside there,
    // look99\frames); Bayside's and the trailer's are the game's own markers;
    // Vice Seven's is on the street-side walkway 25 m west, 30 m below (run
    // 102's probe at street height; the condo is a lounge on an upper floor,
    // reached as by a lift; a point 7 m north was still inside it, run 100). A door of [0; 4] would be found at run time
    // (`find_door`).
    Way {
        key: 0x16aa_abe0,
        name: "Port Gellhorn Motel Room",
        mark: [-5369.73, 3486.51, 65.80],
        interior: [-5369.73, 3486.51, 65.80],
        made: Some(([-5374.71, 3483.87, 66.17, 120.0], [-5369.95, 3486.62, 66.3, 0.0])),
    },
    Way {
        key: 0x242f_09fb,
        name: "Bayside Apartment",
        mark: [-466.60, 1231.90, 3.80],
        interior: [-475.00, 1232.06, 11.10],
        made: Some(([-466.60, 1231.90, 4.30, 270.0], [-474.82, 1232.91, 7.9, 90.0])),
    },
    Way {
        key: 0x2bfc_1c7d,
        name: "Key Lento House",
        mark: [-2349.05, -5566.81, 3.43],
        interior: [-2349.05, -5566.81, 3.43],
        made: Some(([-2347.99, -5564.83, 3.06, 330.0], [-2348.99, -5566.56, 4.2, 0.0])),
    },
    Way {
        key: 0x398a_64a7,
        name: "Watson Bay House",
        mark: [-4580.71, -2932.35, 5.23],
        interior: [-4580.71, -2932.35, 5.23],
        made: Some(([-4590.25, -2926.61, 5.73, 60.0], [-4580.72, -2932.11, 5.9, 0.0])),
    },
    Way {
        key: 0x3bbf_01dd,
        name: "Leonida Keys Trailer",
        mark: [-2675.45, -6052.9, 3.24],
        interior: [-2682.05, -6051.96, 2.93],
        made: Some(([-2675.45, -6052.9, 3.74, 270.0], [-2681.99, -6051.73, 3.8, 90.0])),
    },
    Way {
        key: 0x5c9c_70e7,
        name: "Vice Seven Condo",
        mark: [-1025.28, -1013.21, 35.51],
        interior: [-1025.28, -1013.21, 35.51],
        made: Some(([-1050.33, -1012.98, 6.39, 90.0], [-1025.33, -1012.98, 36.2, 0.0])),
    },
    Way {
        key: 0x85e7_36e9,
        name: "Port Gellhorn Motel Suite",
        mark: [-5364.48, 3477.03, 65.80],
        interior: [-5364.48, 3477.03, 65.80],
        made: Some(([-5369.45, 3474.41, 66.18, 120.0], [-5364.69, 3477.16, 66.3, 0.0])),
    },
    // Run 98: a furnished living room (sofas, ceiling fan) 30 m east of the
    // game's "Jason's Keys House" blip; it may be that story home's own room.
    // (The Manatee Motel room of run 96/97 is a Kingfishers operation set.)
    Way {
        key: 0xcb30_8c9e,
        name: "Key Lento Beach House",
        mark: [-2321.70, -5526.19, 5.64],
        interior: [-2321.70, -5526.19, 5.64],
        made: Some(([-2316.04, -5520.29, 6.14, 315.0], [-2321.70, -5525.95, 6.2, 0.0])),
    },
    // Not a home: the strip club bought as a business (business.rs). Its
    // owner gets the mod's door line at any hour as well as the game's own
    // double door (run 551: prop_am_door_comind_08a_l/_r either side of
    // -6361.60 3588.82; the street east of it, the entrance hall west).
    Way {
        key: crate::shop::joaat(b"larp_business_delights_cabaret"),
        name: "Delights Cabaret",
        mark: [-6361.60, 3588.82, 6.69],
        interior: [-6373.51, 3575.68, 6.69],
        made: Some(([-6359.60, 3588.82, 7.69, 270.0], [-6363.20, 3588.80, 7.72, 90.0])),
    },
    // Appended because saved pack and main-home action keys use the way index.
    Way {
        key: BELVILLE,
        name: "RASPUTIN's vacation home",
        mark: [-1444.20, 2988.01, 14.24],
        interior: [-1443.49, 2993.86, 14.24],
        made: Some(([-1444.20, 2986.36, 15.19, 180.0], [-1444.20, 2990.02, 15.24, 0.0])),
    },
];

// The property at tw5_02_hse_2_gfa_bespoke has no purchasable item
// in the title's database. Keep its deed with the player's mod save.
pub(crate) const BELVILLE: u32 = 0x504d_4801;
static DEED: AtomicBool = AtomicBool::new(false);

pub(crate) fn save_deed() -> Option<String> {
    DEED.load(Ordering::Acquire).then(|| format!("h {BELVILLE:08x}"))
}

fn has_deed(lines: &[String]) -> bool {
    crate::modsave::tagged(lines, "h")
        .any(|fields| fields.len() == 1 && u32::from_str_radix(fields[0], 16) == Ok(BELVILLE))
}

pub(crate) fn restore_deed(lines: &[String]) {
    WALKED_IN.store(false, Ordering::Release);
    DEED.store(has_deed(lines), Ordering::Release);
    NEW_DEED.store(true, Ordering::Release);
}

/// JuiceMarket: the vacation home sold (homerent.rs): its deed goes.
pub(crate) fn sell_belville() {
    if DEED.swap(false, Ordering::AcqRel) {
        NEW_DEED.store(true, Ordering::Release);
        tracing::info!("shop house: RASPUTIN's vacation home sold: mod deed {BELVILLE:08x} gone");
    }
}

pub(crate) fn buy_belville(price: u32) {
    if !DEED.swap(true, Ordering::AcqRel) {
        crate::shoprooms::home_bought(BELVILLE);
        let paid = crate::shopmoney::money(i64::from(price));
        tracing::info!("shop house: done: RASPUTIN's vacation home: bought for {paid}, mod deed {BELVILLE:08x}");
        larp_hle::settings::shop::status(format!("La maison de vacances de RASPUTIN est à toi, pour {paid}."));
    }
}

/// Whether way `w` is one of the mod's homes (a made way that is not a
/// business's door).
pub(crate) fn is_home(w: &Way) -> bool {
    w.made.is_some() && !crate::business::is_business(w.key)
}

/// The title's text label for a mod-made home's blip: the label of the
/// title's own blip at that building where there is one (run 91), else 0
/// (the safehouse sprite's own name).
fn home_label(key: u32) -> u32 {
    match key {
        // "Pegassi Residences"
        0x01c6_75fb => 0xe8e1_9f36,
        // "Bayside Apartment"
        0x242f_09fb => 0x33d5_374f,
        // "Port Gellhorn Motel"
        0x16aa_abe0 | 0x85e7_36e9 => 0x25da_b739,
        _ => 0,
    }
}

/// `LARP_SHOP_DOORPROBE=1` (a test): once the player is within 30 m of a
/// made way's place inside, 3 s later, the nearest place with open sky at
/// the room's floor height is looked for around it (the first surface below
/// a point 40 m up is within 1.2 m of the floor: no roof there) and the
/// player is put there; logged, to be written into the table.
///
/// # Safety
/// As `call`.
unsafe fn probe_door(image: usize, w: &Way) -> Option<[f32; 4]> {
    let inside = w.inside();
    // LARP_SHOP_DOORPROBE_AT=<name prefix>:<floor z>:<metres>: that way's
    // door at another height (a street below an upper-floor home), farther.
    let over = std::env::var("LARP_SHOP_DOORPROBE_AT").ok().and_then(|v| {
        let mut it = v.split(':');
        let (n, z, r) = (it.next()?, it.next()?.parse::<f32>().ok()?, it.next()?.parse::<f32>().ok()?);
        w.name.to_ascii_lowercase().starts_with(&n.to_ascii_lowercase()).then_some((z, r))
    });
    let floor = over.map_or(inside[2] - 0.5, |o| o.0);
    let steps = over.map_or(30, |o| ((o.1 - 2.0) / 0.5) as usize);
    let mut best: Option<(f32, f32, f32, f32)> = None;
    for step in 0..steps {
        let r = 2.0 + step as f32 * 0.5;
        for d in 0..24 {
            let a = d as f32 * std::f32::consts::TAU / 24.0;
            let (dx, dy) = (a.sin(), a.cos());
            let (x, y) = (inside[0] + dx * r, inside[1] + dy * r);
            let p = place([x, y, floor + 40.0, 0.0]);
            let mut ground = [0u64; 4];
            let mut normal = [0u64; 4];
            // SAFETY: by contract; the native writes a place into each buffer.
            let ok = unsafe { call(image + GROUND_Z, &[p[0], p[1], ground.as_mut_ptr() as u64, normal.as_mut_ptr() as u64]) }[0] & 0xff != 0;
            // One float at the first pointer [D: FUN_1419afe80 writes
            // *param_2 = z], not a place.
            let gz = f32::from_bits(ground[0] as u32);
            if ok && gz.is_finite() && (gz - floor).abs() < if over.is_some() { 2.0 } else { 1.2 } {
                best = Some((r, dx, dy, gz));
                break;
            }
        }
        if best.is_some() {
            break;
        }
    }
    let Some((r, dx, dy, gz)) = best else {
        tracing::info!("shop entry: probe {}: no open sky at the floor's height within 16.5 m", w.name);
        return None;
    };
    let door = [inside[0] + dx * r, inside[1] + dy * r, gz + 0.5, heading(dx, dy)];
    tracing::info!("shop entry: probe {}: door measured at ({:.2}, {:.2}, {:.2}, {:.0}), {r:.1} m from inside, ground {gz:.2}", w.name, door[0], door[1], door[2], door[3]);
    Some(door)
}

/// Doors found at run time (`find_door`): property key, door.
static FOUND: Mutex<Vec<(u32, [f32; 4])>> = Mutex::new(Vec::new());

/// A door for way `w` whose table gives none: from its place inside, in 16
/// directions, the first point (0.5 m steps, 3 to 24 m) that is in no
/// interior (GET_INTERIOR_AT_COORDS 0) at the place's height; the nearest of
/// them, 1 m further out, facing away. Logged with every direction's distance.
///
/// # Safety
/// As `call`.
unsafe fn find_door(image: usize, w: &Way) -> Option<[f32; 4]> {
    let inside = w.inside();
    let mut best: Option<(f32, f32, f32)> = None;
    let mut seen = Vec::new();
    for d in 0..16 {
        let a = d as f32 * std::f32::consts::TAU / 16.0;
        let (dx, dy) = (a.sin(), a.cos());
        let mut r = 3.0f32;
        let mut hit = None;
        while r <= 24.0 {
            let p = place([inside[0] + dx * r, inside[1] + dy * r, inside[2], 0.0]);
            // SAFETY: by contract.
            if unsafe { call(image + GET_INTERIOR_AT_COORDS, &[p[0], p[1]]) }[0] as i32 == 0 {
                hit = Some(r);
                break;
            }
            r += 0.5;
        }
        seen.push(hit.map_or_else(|| "-".to_owned(), |r| format!("{r:.1}")));
        if let Some(r) = hit {
            if best.is_none_or(|b| r < b.0) {
                best = Some((r, dx, dy));
            }
        }
    }
    tracing::info!("shop entry: {}: first place in no interior by direction (0 = north, clockwise 22.5 each): {}", w.name, seen.join(" "));
    let (r, dx, dy) = best?;
    let door = [inside[0] + dx * (r + 1.0), inside[1] + dy * (r + 1.0), inside[2], heading(dx, dy)];
    tracing::info!("shop entry: {}: door found at ({:.2} {:.2} {:.2}) heading {:.0}, {:.1} m out", w.name, door[0], door[1], door[2], door[3], r + 1.0);
    Some(door)
}

/// How near (metres, flat) the door or the place inside must be.
const NEAR: f32 = 2.5;
/// How long the interior may take to be ready before the move anyway (run
/// 97: 3 s was too short for the Keys house; the player stood on its patio).
const READY_WAIT_MS: u64 = 8000;

enum Where {
    Outside,
    /// The key was pressed at way `i`'s door; the interior is pinned.
    Entering { i: usize, since: u64, interior: i32, from: [f32; 4] },
    Inside { i: usize, interior: i32, from: [f32; 4], since: u64 },
    /// Y was held to leave way `i`: the door area loads, then he is put there.
    Leaving { i: usize, since: u64, from: [f32; 4], scene: bool },
}

struct State {
    at: Where,
    /// Frames to ask for (ms since the first call), with `LARP_CAPTURE`.
    shots: Vec<u64>,
    /// Per way: owned (refreshed every few seconds).
    owned: Vec<bool>,
    owned_at: u64,
    /// The way whose interior was pinned because the player came near.
    pinned: Option<(usize, i32)>,
    /// The doors of the table that are found at run time were looked for.
    doors_found: bool,
    /// `LARP_SHOP_DOORPROBE`: the way being probed and since when; done ones.
    probing: Option<(usize, u64)>,
    probed: Vec<usize>,
    session: (u64, [u64; 2]),
    access: doors::Access,
}

static STATE: Mutex<Option<State>> = Mutex::new(None);
static OFF: AtomicBool = AtomicBool::new(false);
static BUSY: AtomicBool = AtomicBool::new(false);
static NEXT_MS: AtomicU64 = AtomicU64::new(0);
static STARTED: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();

fn place(v: [f32; 4]) -> [u64; 2] {
    [u64::from(v[0].to_bits()) | u64::from(v[1].to_bits()) << 32, u64::from(v[2].to_bits())]
}

fn nearby_owner(pos: [f32; 3], owned: &[bool], ready: bool) -> Option<usize> {
    let key = doors::nearby(pos)?;
    WAYS.iter().position(|w| w.key == key).filter(|&i| ready && owned.get(i) == Some(&true))
}

fn flat(a: [f32; 3], b: [f32; 4]) -> f32 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2)).sqrt()
}

// A player can walk in from the driveway or pool without using our front
// door. Verify the title's actual interior before enabling the house packs.
static WALKED_IN: AtomicBool = AtomicBool::new(false);
static NEW_DEED: AtomicBool = AtomicBool::new(false);

fn within_belville(pos: [f32; 3]) -> bool {
    (-1456.0..=-1431.5).contains(&pos[0]) && (2988.10..=2999.50).contains(&pos[1])
        && (14.0..=16.85).contains(&pos[2])
}

/// The home occupied via a mod door, or via a physical entrance in Belville.
pub(crate) fn inside_home() -> Option<u32> {
    // JuiceMarket: a rented home is not the player's to live in.
    inside_home_any().filter(|k| !crate::homerent::rented(*k))
}

fn inside_home_any() -> Option<u32> {
    match STATE.lock().unwrap_or_else(|e| e.into_inner()).as_ref().map(|s| &s.at) {
        // (Still in while the door area loads: the room's things stay until he goes.)
        Some(Where::Inside { i, .. } | Where::Leaving { i, .. }) if WAYS[*i].key == BELVILLE => owned(BELVILLE).then_some(BELVILLE),
        Some(Where::Inside { i, .. } | Where::Leaving { i, .. }) => Some(WAYS[*i].key),
        Some(Where::Outside) if WALKED_IN.load(Ordering::Acquire) && owned(BELVILLE) => Some(BELVILLE),
        _ => None,
    }
}

/// The home whose door the player is going through now (its room is being
/// made; he is still outside).
pub(crate) fn entering_home() -> Option<u32> {
    match STATE.lock().unwrap_or_else(|e| e.into_inner()).as_ref().map(|s| &s.at) {
        Some(Where::Entering { i, .. }) => Some(WAYS[*i].key),
        _ => None,
    }
}

/// Whether the player owns the way with this property key (as last read).
pub(crate) fn owned(key: u32) -> bool {
    if key == BELVILLE {
        return crate::modsave::ready() && DEED.load(Ordering::Acquire);
    }
    let Some(i) = WAYS.iter().position(|w| w.key == key) else { return false };
    STATE.lock().unwrap_or_else(|e| e.into_inner()).as_ref().is_some_and(|s| s.owned.get(i).copied().unwrap_or(false))
}

/// The door of the way with this property key (where a save made inside
/// its furnished room resumes, shoprooms.rs).
pub(crate) fn door_of(key: u32) -> Option<[f32; 4]> {
    WAYS.iter().find(|w| w.key == key).map(Way::door)
}

/// On every call of the shop's hook (a script thread, inside a native call).
pub(crate) fn tick(image: usize, handler: usize) {
    if OFF.load(Ordering::Relaxed) || image == 0 || handler == 0 {
        return;
    }
    let now = STARTED.get_or_init(Instant::now).elapsed().as_millis() as u64;
    if now < NEXT_MS.load(Ordering::Relaxed) || BUSY.swap(true, Ordering::Acquire) {
        return;
    }
    NEXT_MS.store(now + 150, Ordering::Relaxed);
    let mut guard = STATE.lock().unwrap_or_else(|e| e.into_inner());
    if guard.is_none() {
        if std::env::var("LARP_SHOP_ENTRY").as_deref() == Ok("0") || WAYS.is_empty() {
            OFF.store(true, Ordering::Relaxed);
            drop(guard);
            BUSY.store(false, Ordering::Release);
            return;
        }
        tracing::info!("shop entry: on, {} ways in", WAYS.len());
        *guard = Some(State {
            at: Where::Outside, shots: Vec::new(), owned: vec![false; WAYS.len()], owned_at: 0, pinned: None, doors_found: false, probing: None, probed: Vec::new(),
            session: (0, [0; 2]), access: doors::Access::default(),
        });
    }
    if let Some(s) = guard.as_mut() {
        // SAFETY: on the hook's script thread inside a native call; the
        // natives are this build's and take these cells.
        unsafe { step(image, handler, s, now) };
    }
    drop(guard);
    BUSY.store(false, Ordering::Release);
}

/// Puts the ped at `to` facing `to[3]`.
///
/// # Safety
/// As `call`.
unsafe fn put(image: usize, me: [u64; 2], to: [f32; 4]) {
    let p = place(to);
    // SAFETY: by contract; SET_ENTITY_COORDS with its nine cells (handler
    // 0x143c13760: entity, place, three axis flags, clear area, a float).
    unsafe {
        call(image + REQUEST_COLLISION_AT_COORD, &[p[0], p[1]]);
        call(image + SET_ENTITY_COORDS, &[me[0], me[1], p[0], p[1], 0, 0, 0, 0, 0]);
        call(image + SET_ENTITY_HEADING, &[me[0], me[1], u64::from(to[3].to_bits())]);
    }
    // (A door's put is a jump: the game's actions that come with it are not
    // ones at a fixture; a home's inside can be a few metres from its door.)
    crate::shophud::note_jump();
}

/// # Safety
/// As `call`.
unsafe fn step(image: usize, handler: usize, s: &mut State, now: u64) {
    // SAFETY: by contract, throughout.
    unsafe {
        let me = call(handler, &[]);
        if me[0] == 0 && me[1] == 0 {
            return;
        }
        let me = [me[0], me[1]];
        // The interiors' bounds are there a while after the world begins.
        if !s.doors_found && now >= 20_000 {
            s.doors_found = true;
            for w in WAYS.iter().filter(|w| w.made.is_some_and(|m| m.0 == [0.0; 4])) {
                if let Some(door) = find_door(image, w) {
                    FOUND.lock().unwrap_or_else(|e| e.into_inner()).push((w.key, door));
                }
            }
        }
        let r = call(image + GET_ENTITY_COORDS, &[me[0], me[1], 1]);
        let pos = [f32::from_bits(r[0] as u32), f32::from_bits((r[0] >> 32) as u32), f32::from_bits(r[1] as u32)];
        // A restored save can start in a different house. Never carry an
        // entry, an exit destination, or cached access across that load.
        if NEW_DEED.swap(false, Ordering::AcqRel) {
            s.owned_at = 0;
            if matches!(s.at, Where::Inside { i, .. } | Where::Entering { i, .. } | Where::Leaving { i, .. } if WAYS[i].key == BELVILLE) {
                s.at = Where::Outside;
            }
        }
        let walked_in = within_belville(pos) && owned(BELVILLE) && !crate::homerent::rented(BELVILLE) && {
            let p = place([-1443.49, 2993.86, 15.24, 0.0]);
            let home = call(image + GET_INTERIOR_AT_COORDS, &[p[0], p[1]])[0] as u32;
            home != 0 && call(image + GET_INTERIOR_FROM_ENTITY, &me)[0] as u32 == home
        };
        if WALKED_IN.swap(walked_in, Ordering::AcqRel) != walked_in {
            tracing::info!("shop entry: Belville interior {walked_in} at {:.2} {:.2} {:.2}", pos[0], pos[1], pos[2]);
        }
        // LARP_SHOP_DOORPROBE=1 (every made way) or =<name prefix> (that one).
        let probe = std::env::var("LARP_SHOP_DOORPROBE").ok().filter(|v| !v.is_empty());
        if let Some(only) = probe {
            match s.probing {
                None => {
                    let next = (0..WAYS.len())
                        .filter(|i| WAYS[*i].made.is_some() && (only == "1" || WAYS[*i].name.to_ascii_lowercase().starts_with(&only.to_ascii_lowercase())) && !s.probed.contains(i) && flat(pos, WAYS[*i].inside()) < 30.0)
                        .min_by(|a, b| flat(pos, WAYS[*a].inside()).total_cmp(&flat(pos, WAYS[*b].inside())));
                    if let Some(i) = next {
                        s.probing = Some((i, now));
                    }
                }
                Some((i, since)) if now >= since + 3000 => {
                    s.probing = None;
                    s.probed.push(i);
                    if let Some(door) = probe_door(image, &WAYS[i]) {
                        put(image, me, [door[0], door[1], door[2], door[3]]);
                        s.shots.push(now + 4000);
                    }
                }
                _ => {}
            }
        }
        let generation = crate::modsave::generation();
        if s.session != (generation, me) {
            // Never reuse a panel handle or an in-progress terrace move in
            // another world, or a character's deed on the next character.
            if s.session.0 != generation {
                s.access = doors::Access::default();
            } else {
                s.access.reset_player();
            }
            s.session = (generation, me);
            s.owned_at = 0;
            if matches!(s.at, Where::Inside { i, .. } | Where::Entering { i, .. } | Where::Leaving { i, .. } if matches!(WAYS[i].key, PENTHOUSE | BELVILLE)) {
                s.at = Where::Outside;
            }
        }
        if now >= s.owned_at {
            s.owned_at = now + 4000;
            let inventory = call(image + INVENTORY_ID_FROM_PED, &[me[0], me[1]])[0] as u32;
            for (i, w) in WAYS.iter().enumerate() {
                let owned = if w.key == BELVILLE {
                    owned(BELVILLE)
                } else {
                    call(image + COUNT_WITH_ITEMID, &[u64::from(inventory), u64::from(w.key), 0])[0] as i64 > 0 || crate::business::owns(w.key)
                };
                if owned != s.owned[i] {
                    tracing::info!("shop entry: {} ({:08x}) owned {owned}", w.name, w.key);
                }
                s.owned[i] = owned;
            }
            // The mod's own homes get a map blip at their door while owned
            // (the title marks the garages itself).
            let homes = (0..WAYS.len())
                .filter(|&i| s.owned[i] && is_home(&WAYS[i]))
                .map(|i| {
                    let d = WAYS[i].door();
                    crate::shopmap::Want { key: WAYS[i].key, at: [d[0], d[1], d[2] - 0.5], sprite: crate::shopmap::HOME_SPRITE, label: home_label(WAYS[i].key) }
                })
                .collect();
            crate::shopmap::set_homes(homes);
        }
        if let Some(p) = s.shots.iter().position(|&t| now >= t) {
            s.shots.remove(p);
            if let Ok(dir) = std::env::var("LARP_CAPTURE") {
                let _ = std::fs::write(std::path::Path::new(&dir).join("now"), b"");
                tracing::info!("shop entry: frame asked for");
            }
        }
        // The line goes through the prompt arbiter (shopprompt.rs: the
        // nearest spot's line shows); the press is taken before it is offered.
        // (No door move in the middle of a set at one of the mod's gym
        // pieces: shoprooms::gym_set_live.)
        let pressed = crate::shopprompt::pressed(Source::Door) && crate::shoprooms::gym_set_live().is_none();
        let ready = crate::modsave::ready();
        let owner = nearby_owner(pos, &s.owned, ready);
        if ready {
            s.access.tick(image, now, owner.map(|i| WAYS[i].key), pos);
        } else {
            s.access = doors::Access::default();
        }
        if matches!(s.at, Where::Inside { i, .. } | Where::Entering { i, .. } if matches!(WAYS[i].key, PENTHOUSE | BELVILLE) && (!ready || !s.owned[i])) {
            s.at = Where::Outside;
        }
        if let Some(i) = owner.filter(|&i| WAYS[i].key == PENTHOUSE && !crate::homerent::rented(PENTHOUSE) && (matches!(s.at, Where::Outside) || matches!(s.at, Where::Inside { i: j, .. } if i == j))) {
            let w = &WAYS[i];
            let on_foot = call(image + IN_ANY_VEHICLE, &[me[0], me[1], 0, 0, 0])[0] & 0xff == 0;
            let p = place(w.inside());
            let shell = call(image + GET_INTERIOR_AT_COORDS, &[p[0], p[1]])[0] as i32;
            if on_foot && doors::terrace(pos) {
                // A story load can leave the owner outside the glass and
                // outside the room radius. Keep a manual way in even when
                // this build has no registered door there. The next Leave
                // must lead to the street, never back onto the balcony.
                crate::shopprompt::offer(Source::Door, Some((0.0, format!("Hold Y   Entrer dans {}", w.name))));
                if pressed {
                    if s.pinned != Some((i, shell)) {
                        if let Some((_, old)) = s.pinned.take().filter(|p| p.1 != 0) {
                            call(image + UNPIN_INTERIOR, &[old as u32 as u64]);
                        }
                        if shell != 0 {
                            call(image + PIN_INTERIOR, &[shell as u32 as u64]);
                        }
                        s.pinned = Some((i, shell));
                    }
                    tracing::info!("shop penthouse: terrace entry requested at {:.2} {:.2} {:.2}", pos[0], pos[1], pos[2]);
                    crate::shoprooms::prepare(w.key);
                    s.at = Where::Entering { i, since: now, interior: shell, from: w.door() };
                }
                return;
            }
            // Walked in through the actual panel or resumed in the room.
            // Adopt the visit in place so the normal gym exit works.
            if on_foot && matches!(s.at, Where::Outside) && pos[2] < 187.9 && shell != 0 && call(image + GET_INTERIOR_FROM_ENTITY, &[me[0], me[1]])[0] as i32 == shell {
                crate::shoprooms::prepare(w.key);
                s.at = Where::Inside { i, interior: shell, from: w.door(), since: now };
                tracing::info!("shop penthouse: resumed inside at {:.2} {:.2} {:.2}", pos[0], pos[1], pos[2]);
            }
        }
        match s.at {
            Where::Outside => {
                let in_vehicle = call(image + IN_ANY_VEHICLE, &[me[0], me[1], 0, 0, 0])[0] & 0xff != 0;
                let at_door = (0..WAYS.len())
                    .filter(|i| !in_vehicle && s.owned[*i] && !crate::homerent::rented(WAYS[*i].key) && flat(pos, WAYS[*i].door()) < NEAR && (pos[2] - WAYS[*i].door()[2]).abs() < 3.0)
                    .min_by(|a, b| flat(pos, WAYS[*a].door()).total_cmp(&flat(pos, WAYS[*b].door())));
                // The interior is pinned once the player is within 40 m.
                // The nearest one (run 100: two motel rooms 10 m apart; the
                // first in the table was pinned for the other's door).
                let near = (0..WAYS.len()).filter(|i| s.owned[*i] && flat(pos, WAYS[*i].door()) < 40.0).min_by(|a, b| flat(pos, WAYS[*a].door()).total_cmp(&flat(pos, WAYS[*b].door())));
                // The interior of the owned way within 40 m is pinned; the
                // one pinned before is let go when that changes (a move from
                // one way to another, run 94).
                if near != s.pinned.map(|p| p.0) {
                    if let Some((i, interior)) = s.pinned.take() {
                        if interior != 0 {
                            call(image + UNPIN_INTERIOR, &[interior as u32 as u64]);
                        }
                        tracing::info!("shop entry: away from {}: its interior {interior:#x} unpinned", WAYS[i].name);
                    }
                    if let Some(i) = near {
                        let p = place(WAYS[i].inside());
                        let interior = call(image + GET_INTERIOR_AT_COORDS, &[p[0], p[1]])[0] as i32;
                        if interior != 0 {
                            call(image + PIN_INTERIOR, &[interior as u32 as u64]);
                        }
                        tracing::info!("shop entry: near {}: its interior {interior:#x} pinned", WAYS[i].name);
                        s.pinned = Some((i, interior));
                    }
                }
                match at_door {
                    Some(i) => {
                        crate::shopprompt::offer(Source::Door, Some((flat(pos, WAYS[i].door()), format!("Hold Y   Entrer dans {}", WAYS[i].name))));
                        if pressed {
                            let mut interior = s.pinned.filter(|p| p.0 == i).map_or(0, |p| p.1);
                            if interior == 0 {
                                let p = place(WAYS[i].inside());
                                interior = call(image + GET_INTERIOR_AT_COORDS, &[p[0], p[1]])[0] as i32;
                                if interior != 0 {
                                    call(image + PIN_INTERIOR, &[interior as u32 as u64]);
                                }
                            }
                            tracing::info!("shop entry: Y at the door of {}: entering (interior {interior:#x})", WAYS[i].name);
                            // Its props (if the mod furnishes it) are made first.
                            crate::shoprooms::prepare(WAYS[i].key);
                            // Where he stands now is where he goes back to.
                            let from = [pos[0], pos[1], pos[2] - 0.7, WAYS[i].door()[3]];
                            s.at = Where::Entering { i, since: now, interior, from };
                        }
                    }
                    None => crate::shopprompt::offer(Source::Door, None),
                }
            }
            Where::Entering { i, since, interior, from } => {
                crate::shopprompt::offer(Source::Door, Some((0.0, format!("Entrée dans {}.", WAYS[i].name))));
                let ready = interior != 0 && call(image + IS_INTERIOR_READY, &[interior as u32 as u64])[0] & 0xff != 0;
                let furnished = crate::shoprooms::prepared(WAYS[i].key);
                if ready && furnished || now >= since + READY_WAIT_MS {
                    put(image, me, WAYS[i].inside());
                    tracing::info!("shop entry: {} entered after {} ms (interior ready {ready})", WAYS[i].name, now - since);
                    s.shots.extend([now + 3000, now + 8000]);
                    crate::shopprompt::offer(Source::Door, Some((0.0, format!("Hold Y   Sortir de {}", WAYS[i].name))));
                    s.at = Where::Inside { i, interior, from, since: now };
                }
            }
            Where::Inside { i, interior, from, since } => {
                let w = &WAYS[i];
                let here = call(image + GET_INTERIOR_FROM_ENTITY, &[me[0], me[1]])[0] as i32;
                // While one of the game's own prompts shows (a kettlebell, a
                // fridge of the game's) the Leave line reaches 1 m only: in a
                // small home the bed and kettlebell stand within 2.5 m of where
                // he came in, and a hold meant for them left the home (run 514).
                // (Any of the game's prompts, the standing ones and a locked
                // kettlebell's included: run 552's hold beside one left.)
                let reach = if crate::shophome::any_game_prompt_now(image) { 1.0 } else { NEAR };
                if flat(pos, w.inside()) < reach && (pos[2] - w.inside()[2]).abs() < 3.0 {
                    crate::shopprompt::offer(Source::Door, Some((flat(pos, w.inside()), format!("Hold Y   Sortir de {}", w.name))));
                    if pressed {
                        let p = place(from);
                        call(image + REQUEST_COLLISION_AT_COORD, &[p[0], p[1]]);
                        let scene = call(image + LOAD_SCENE_SPHERE, &[p[0], p[1], u64::from(50f32.to_bits()), 0])[0] & 0xff != 0;
                        tracing::info!("shop entry: Y inside {}: the door area is loaded first (load scene started {scene})", w.name);
                        crate::shopprompt::offer(Source::Door, Some((0.0, format!("Sortie de {}.", w.name))));
                        s.at = Where::Leaving { i, since: now, from, scene };
                    }
                } else {
                    crate::shopprompt::offer(Source::Door, None);
                    // Out another way: 60 m off, or outdoors at another owned
                    // home's door (run 177: the motel suite's door, 12 m from
                    // the motel room, offered nothing while he still counted
                    // as in the room; a pool terrace is outdoors too, so being
                    // outdoors alone is not enough).
                    let d = flat(pos, w.inside());
                    let at_other_door = (0..WAYS.len()).any(|j| j != i && s.owned[j] && flat(pos, WAYS[j].door()) < NEAR && (pos[2] - WAYS[j].door()[2]).abs() < 3.0);
                    if (here == 0 && at_other_door && now > since + 4000) || (d > 60.0 && here != interior) || (w.key == PENTHOUSE && pos[2] < 170.0) {
                        tracing::info!("shop entry: the player left {} another way ({d:.0} m off, interior {here:#x})", w.name);
                        s.at = Where::Outside;
                    }
                }
            }
            Where::Leaving { i, since, from, scene } => {
                let loaded = scene && call(image + IS_LOAD_SCENE_LOADED, &[])[0] & 0xff != 0;
                if loaded || !scene || now >= since + LEAVE_WAIT_MS {
                    put(image, me, from);
                    if scene {
                        call(image + LOAD_SCENE_STOP, &[]);
                    }
                    tracing::info!("shop entry: left {} after {} ms (door area loaded {loaded}) to where he came in ({:.2} {:.2} {:.2})", WAYS[i].name, now - since, from[0], from[1], from[2]);
                    s.shots.extend([now + 3000, now + 8000]);
                    crate::shopprompt::offer(Source::Door, None);
                    s.at = Where::Outside;
                } else {
                    crate::shopprompt::offer(Source::Door, Some((0.0, format!("Sortie de {}.", WAYS[i].name))));
                }
            }
        }
    }
}

#[cfg(test)]
mod penthouse_tests {
    use super::*;

    #[test]
    fn only_a_loaded_matching_owner_can_reenter_from_the_pool() {
        let i = WAYS.iter().position(|w| w.key == PENTHOUSE).unwrap();
        let at = [-4.71, -912.51, 184.05];
        let mut owned = vec![true; WAYS.len()];
        owned[i] = false;
        assert_eq!(nearby_owner(at, &owned, true), None);
        owned[i] = true;
        assert_eq!(nearby_owner(at, &owned, false), None);
        assert_eq!(nearby_owner(at, &owned, true), Some(i));
        assert_eq!(WAYS[i].door(), [-28.60, -939.30, 10.20, 0.0]);
        assert!(!doors::terrace(WAYS[i].interior));
        assert_eq!(nearby_owner([-28.60, -939.30, 10.20], &owned, true), None);
    }
}

#[cfg(test)]
mod belville_tests {
    use super::*;

    #[test]
    fn belville_footprint_includes_the_hall_and_garage_but_not_the_driveway_or_roof() {
        assert!(within_belville([-1437.00, 2998.15, 15.2]));
        assert!(within_belville([-1436.95, 2989.72, 15.2]));
        assert!(!within_belville([-1435.24, 2987.05, 15.2]));
        assert!(!within_belville([-1436.95, 2989.72, 18.2]));
    }

    #[test]
    fn only_an_explicit_saved_deed_confers_ownership() {
        assert!(!has_deed(&[]));
        assert!(!has_deed(&["f 504d4801 1".into(), "h 398a64a7".into(), "h 504d4801 invalid".into()]));
        assert!(has_deed(&["h 504d4801".into()]));
        assert!(has_deed(&["h 504d4801".into(), "h 504d4801".into()]));
    }

    #[test]
    fn belville_is_one_priced_home_outside_the_native_inventory() {
        let way = &WAYS[28];
        assert_eq!(way.key, BELVILLE);
        assert_eq!(way.name, "RASPUTIN's vacation home");
        assert!(is_home(way));
        assert_eq!(WAYS.iter().filter(|w| w.key == BELVILLE).count(), 1);
        assert!(!crate::shop::HOUSES.contains(&BELVILLE));
        assert!(!crate::shop::HOMES.contains(&BELVILLE));
        assert_eq!(crate::shop::home_price(BELVILLE), Some(475_000));
    }
}
