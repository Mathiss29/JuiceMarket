//! The two transport services share a booking. It belongs to the player
//! and save who requested it. The maker thread owns all spawned entities.
use super::{
    DOES_ENTITY_EXIST, GET_ENTITY_COORDS, GET_ENTITY_MODEL, GET_INTERIOR_FROM_ENTITY, SET_ENTITY_AS_MISSION_ENTITY, THREAD_ID, air, call, lottest, mm3, place, unplace,
};
use crate::modaddr::Addr;
use crate::shopprompt::{self, Source};
use larp_hle::settings::shop as menu;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

type Pos = [f32; 3];
type Entity = [u64; 2];
const CAR: u32 = 0x5254_0001;
const AIR: u32 = 0x5254_0002;
const MODEL: &str = "schafter3";
const DRIVER: &str = "s_m_x_aa_barstaffformal_00";
const MARKED: Addr = Addr(0x44c_0de0);
const MARKER: Addr = Addr(0x44b_e440);
const ROAD: Addr = Addr(0x445_dbe0);
const DRIVE: Addr = Addr(0x44c_9120);
const REQUEST: Addr = Addr(0x446_1060);
const READY: Addr = Addr(0x446_95e0);
const RELEASE: Addr = Addr(0x446_0770);
const ENGINE: Addr = Addr(0x4a9_3160);
const GROUND: Addr = Addr(0x4a9_4020);
const SEAT: Addr = Addr(0x4bf_8ea0);
const IN_CAR: Addr = Addr(0x4bf_5fa0);
const IN_ANY: Addr = Addr(0x4bf_5e90);
const OCCUPANT: Addr = Addr(0x4a8_5110);
const FREE: Addr = Addr(0x4a8_a720);
const LEAVE: Addr = Addr(0x44c_7440);
const BLOCK: Addr = Addr(0x4bd_5cb0);
const RELEASE_PED: Addr = Addr(0x3c1_2f70);
const RELEASE_CAR: Addr = Addr(0x3c1_3060);
const DEAD: Addr = Addr(0x4bd_0030);
const SPEED: Addr = Addr(0x3c0_a900);
const CLEAR: Addr = Addr(0x44b_d630);
const RESUME: Addr = Addr(0x4a9_58c0);
const AT_LIGHTS: Addr = Addr(0x4a8_a900);
const HANDBRAKE: Addr = Addr(0x4a9_3540);
const HALT: Addr = Addr(0x4a7_f340);
const FRONT: u64 = u32::MAX as u64;
const NONE: Entity = [0; 2];

#[derive(Clone, Copy, Debug)]
pub(super) enum Command {
    Start(Pos),
    Cancel,
}
static CAR_ACTIVE: AtomicBool = AtomicBool::new(false);
static REQUESTED: Mutex<Option<(u32, u64, bool)>> = Mutex::new(None);
static TRIP: Mutex<Option<Trip>> = Mutex::new(None);

pub(crate) fn is_ours(key: u32) -> bool {
    matches!(key, CAR | AIR)
}
pub(crate) fn rows() -> Vec<menu::Entry> {
    vec![
        menu::Entry {
            key: CAR,
            name: "Chauffeur".into(),
        },
        menu::Entry {
            key: AIR,
            name: "Helicopter pickup".into(),
        },
    ]
}

pub(crate) fn detail(key: u32) -> Option<(&'static str, &'static str)> {
    match key {
        CAR => Some((
            "The driver leaves the conversation to you. Set a waypoint, then call from the roadside. Hold Y by the car to get in.",
            MODEL,
        )),
        AIR => Some((
            "A shorter trip, weather permitting. Set a waypoint at least 100 m away. Call from open ground. Hold Y within 15 m after landing.",
            "swift",
        )),
        _ => None,
    }
}

fn current() -> Option<u32> {
    if air::active() {
        Some(AIR)
    } else if CAR_ACTIVE.load(Ordering::Acquire) {
        Some(CAR)
    } else {
        None
    }
}

pub(crate) fn live() -> Vec<(u32, menu::Live)> {
    let busy = current();
    [CAR, AIR]
        .map(|key| {
            let cancel = busy == Some(key);
            let button = if cancel {
                "Cancel ride"
            } else if busy.is_some() {
                "Ride in progress"
            } else if key == AIR {
                "Call helicopter"
            } else {
                "Call chauffeur"
            };
            (
                key,
                menu::Live {
                    button: Some(button.into()),
                    price: Some("Gratuit".into()),
                    disabled: !crate::modsave::ready() || (busy.is_some() && !cancel),
                    ..Default::default()
                },
            )
        })
        .into()
}

pub(crate) fn ask(key: u32) {
    if !is_ours(key) || !crate::modsave::ready() {
        menu::status("Wait until your game has loaded.");
        return;
    }
    let busy = current();
    if busy.is_some_and(|k| k != key) {
        menu::status("Finish your current ride first.");
        return;
    }
    let mut request = REQUESTED.lock().unwrap_or_else(|e| e.into_inner());
    if request.is_none() {
        *request = Some((key, crate::modsave::generation(), busy.is_some()));
    }
}

fn dist(a: Pos, b: Pos) -> f32 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}
fn valid(p: Pos) -> bool {
    p.iter().all(|v| v.is_finite() && v.abs() < 100_000.0)
}
fn f(x: f32) -> u64 {
    u64::from(x.to_bits())
}

/// Called only on the room maker's script thread, with the current native module.
pub(super) unsafe fn tick(image: usize, native: usize, me: Entity, now: u64) {
    let request = REQUESTED.try_lock().ok().and_then(|mut q| q.take());
    if request.is_none() && current().is_none() {
        return;
    }
    // SAFETY: the caller supplies the live game and script for this tick.
    unsafe {
        let mut car = None;
        let mut flight = None;
        if let Some((key, generation, cancel)) = request.filter(|r| r.1 == crate::modsave::generation()) {
            let command = if cancel && current() == Some(key) {
                Some(Command::Cancel)
            } else if cancel || current().is_some() || generation != crate::modsave::generation() {
                None
            } else if call(image + MARKED, &[])[0] & 255 == 0 {
                menu::status("Set a waypoint on the map first.");
                None
            } else {
                let to = unplace(&call(image + MARKER, &[]));
                if valid(to) {
                    Some(Command::Start(to))
                } else {
                    menu::status("Set a new waypoint on the map.");
                    None
                }
            };
            tracing::info!("transport: {key:08x} {command:?}");
            if key == AIR {
                flight = command;
            } else {
                car = command;
            }
        }
        air::tick(image, native, me, now, flight);
        if CAR_ACTIVE.load(Ordering::Acquire) || car.is_some() {
            road_tick(image, native, me, now, car);
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Phase {
    Loading,
    Vehicle,
    Driver,
    Seating,
    Approach,
    Waiting,
    Boarding,
    Driving,
    Stopping,
    Exit,
}
struct Trip {
    client: Entity,
    car: Entity,
    driver: Entity,
    owner: u32,
    generation: u64,
    phase: Phase,
    since: u64,
    last: u64,
    pickup: Pos,
    goal: Pos,
    road_goal: bool,
    models: bool,
    task: Option<(usize, [u64; 4])>,
    cancelled: bool,
    last_move: u64,
    progress: Pos,
    retries: u8,
}
impl Trip {
    fn change(&mut self, phase: Phase, now: u64) {
        self.phase = phase;
        self.since = now;
        self.last_move = now;
        self.retries = 0;
        tracing::info!("chauffeur: {phase:?}");
    }
}

pub(super) unsafe fn node(image: usize, p: Pos) -> Option<(Pos, f32)> {
    let q = place(p);
    let mut out = [0u64; 4];
    let mut heading = [0.0f32; 4];
    // SAFETY: output buffers and vector packing match the road query in shopbribes.
    let ok = unsafe { call(image + ROAD, &[q[0], q[1], out.as_mut_ptr() as u64, heading.as_mut_ptr() as u64, 1])[0] & 255 != 0 };
    let v = unplace(&out);
    (ok && valid(v) && heading[0].is_finite()).then_some((v, heading[0].to_degrees()))
}

unsafe fn belongs(image: usize, h: Entity, model: &str) -> bool {
    // SAFETY: re-check each handle after asynchronous work and before cleanup.
    unsafe { h != NONE && call(image + DOES_ENTITY_EXIST, &h)[0] & 255 != 0 && call(image + GET_ENTITY_MODEL, &h)[0] == mm3(model) }
}

unsafe fn release_models(image: usize, t: &mut Trip) {
    if std::mem::take(&mut t.models) {
        for model in [MODEL, DRIVER] {
            unsafe {
                call(image + RELEASE, &[mm3(model)]);
            }
        }
    }
}

unsafe fn finish(image: usize, t: &mut Trip) {
    // Vehicles with passengers are always handed back to traffic intact.
    unsafe {
        release_models(image, t);
        if belongs(image, t.driver, DRIVER) {
            call(image + BLOCK, &[t.driver[0], t.driver[1], 0]);
            call(image + RELEASE_PED, &[t.driver.as_mut_ptr() as u64]);
        }
        if belongs(image, t.car, MODEL) {
            call(image + RELEASE_CAR, &[t.car.as_mut_ptr() as u64]);
        }
    }
}

unsafe fn drive(image: usize, t: &Trip, target: Pos, speed: f32) {
    let [d, e] = t.driver;
    let [v, w] = t.car;
    let q = place(target);
    // TASK_VEHICLE_DRIVE_TO_COORD uses two cells each for ped, car and target.
    // Cell 8 is retained for the legacy model parameter.
    unsafe {
        // HALT can outlive the pickup. Release the car before assigning the next leg.
        call(image + RESUME, &[v, w]);
        call(image + HANDBRAKE, &[v, w, 0]);
        call(image + ENGINE, &[v, w, 1, 1, 0]);
        // When the current lane stays blocked, retry with the game's
        // lane-changing style while keeping traffic lights and pedestrian stops.
        let style = if t.phase == Phase::Driving { 0x0010_4083 } else { 786603 };
        call(image + DRIVE, &[d, e, v, w, q[0], q[1], f(speed), 0, mm3(MODEL), style, f(4.0), f(3.0)]);
    }
}

unsafe fn stop(image: usize, t: &Trip) {
    unsafe {
        call(image + CLEAR, &[t.driver[0], t.driver[1], 1, 0]);
        call(image + HALT, &[t.car[0], t.car[1], f(5.0), 2500, 0, 0]);
    }
}

fn pickup_ok(person: Pos, road: Pos) -> bool {
    valid(person) && valid(road) && dist(person, road) < 25.0 && (person[2] - road[2]).abs() < 5.0
}

unsafe fn begin(image: usize, me: Entity, now: u64, to: Pos) -> Result<Trip, &'static str> {
    unsafe {
        if !crate::modsave::ready() || !super::spawn_allowed(image) || image + DRIVE == 0 || image + super::TASK_PIN == 0 || image + super::TASK_UNPIN == 0 {
            return Err("No driver is available.");
        }
        if call(image + GET_INTERIOR_FROM_ENTITY, &me)[0] as u32 != 0 || call(image + IN_ANY, &[me[0], me[1], 0, 0, 0])[0] & 255 != 0 {
            return Err("Go outside on foot to call a driver.");
        }
        let from = unplace(&call(image + GET_ENTITY_COORDS, &[me[0], me[1], 1]));
        let Some((pickup, _)) = node(image, from).filter(|(p, _)| pickup_ok(from, *p)) else {
            return Err("Move closer to a road.");
        };
        if !(50.0..=25_000.0).contains(&dist(pickup, to)) {
            return Err("Set a waypoint at least 50 m away.");
        }
        for m in [MODEL, DRIVER] {
            call(image + REQUEST, &[mm3(m)]);
        }
        Ok(Trip {
            client: me,
            car: NONE,
            driver: NONE,
            owner: call(image + THREAD_ID, &[])[0] as u32,
            generation: crate::modsave::generation(),
            phase: Phase::Loading,
            since: now,
            last: now,
            pickup,
            goal: to,
            road_goal: false,
            models: true,
            task: None,
            cancelled: false,
            last_move: now,
            progress: pickup,
            retries: 0,
        })
    }
}

/// A clear lane on the same street. A missing vehicle census rejects a spawn.
unsafe fn approach(image: usize, pickup: Pos) -> Option<[f32; 4]> {
    // Some streets return a zero heading. Use the road positions themselves.
    for radius in [16.0, 28.0, 42.0] {
        for i in 0..8 {
            let a = i as f32 * std::f32::consts::FRAC_PI_4;
            let q = [pickup[0] + radius * a.cos(), pickup[1] + radius * a.sin(), pickup[2]];
            let Some((p, _)) = (unsafe { node(image, q) }) else { continue };
            if !(12.0..55.0).contains(&dist(p, pickup)) || (p[2] - pickup[2]).abs() > 5.0 || super::vehicle_within(image, p, 5.0) != Some(false) {
                continue;
            }
            let h = (p[0] - pickup[0]).atan2(pickup[1] - p[1]).to_degrees();
            return Some([p[0], p[1], p[2], h]);
        }
    }
    None
}

unsafe fn step(image: usize, native: usize, t: &mut Trip, now: u64) -> Option<&'static str> {
    let [m, n] = t.client;
    let elapsed = now.saturating_sub(t.since);
    // SAFETY: only the maker polls and releases its pinned creation tasks.
    unsafe {
        if let Some((task, holder)) = t.task.as_mut() {
            let Some((e, _)) = lottest::poll(image, *task, holder, t.since, now) else {
                return (elapsed > 31_000).then_some("Pickup timed out.");
            };
            t.task = None;
            if e == NONE {
                return Some("The driver is unavailable.");
            }
            if t.phase == Phase::Vehicle {
                t.car = e;
            } else {
                t.driver = e;
            }
            if t.cancelled {
                return Some("Pickup cancelled.");
            }
            if t.phase == Phase::Vehicle {
                if !belongs(image, e, MODEL) {
                    return Some("The requested car is unavailable.");
                }
                call(image + SET_ENTITY_AS_MISSION_ENTITY, &[e[0], e[1], 1, 1]);
                call(image + GROUND, &[e[0], e[1], 0, 0, 0]);
                let pos = unplace(&call(image + GET_ENTITY_COORDS, &[e[0], e[1], 1]));
                t.task = air::start_driver(image, native, mm3(DRIVER), pos, 0.0);
                if t.task.is_none() {
                    return Some("No driver is available.");
                }
                t.change(Phase::Driver, now);
            } else {
                release_models(image, t);
                let [v, w] = t.car;
                if !belongs(image, e, DRIVER) || !belongs(image, t.car, MODEL) || call(image + FREE, &[v, w, FRONT])[0] & 255 == 0 {
                    return Some("The car is unavailable.");
                }
                call(image + BLOCK, &[e[0], e[1], 1]);
                call(image + SEAT, &[e[0], e[1], v, w, FRONT]);
                call(image + ENGINE, &[v, w, 1, 1, 0]);
                t.change(Phase::Seating, now);
            }
            return None;
        }
        if t.phase == Phase::Loading {
            if t.cancelled {
                return Some("Pickup cancelled.");
            }
            if elapsed > 15000 {
                return Some("No car is available.");
            }
            if [MODEL, DRIVER].iter().any(|m| call(image + READY, &[mm3(m)])[0] & 255 == 0) {
                return None;
            }
            let Some(at) = approach(image, t.pickup) else {
                return Some("No clear lane. Try another street.");
            };
            t.task = lottest::start_vehicle(image, native, mm3(MODEL), at);
            if t.task.is_none() {
                return Some("No car is available.");
            }
            t.change(Phase::Vehicle, now);
            return None;
        }
        if !belongs(image, t.car, MODEL) || !belongs(image, t.driver, DRIVER) || call(image + DEAD, &[t.driver[0], t.driver[1], 1])[0] & 255 != 0 {
            return Some("The driver is unavailable.");
        }
        let [v, w] = t.car;
        let driver = call(image + OCCUPANT, &[v, w, FRONT]);
        if [driver[0], driver[1]] != t.driver {
            return if t.phase == Phase::Seating && elapsed < 3000 {
                None
            } else {
                Some("The driver left the car.")
            };
        }
        let seated = call(image + IN_CAR, &[m, n, v, w, 0, 0, 0])[0] & 255 != 0;
        if t.cancelled && !matches!(t.phase, Phase::Stopping | Phase::Exit) {
            stop(image, t);
            if !seated {
                return Some("Pickup cancelled.");
            }
            t.change(Phase::Stopping, now);
            return None;
        }
        let pos = unplace(&call(image + GET_ENTITY_COORDS, &[v, w, 1]));
        let player = unplace(&call(image + GET_ENTITY_COORDS, &[m, n, 1]));
        let speed = f32::from_bits(call(image + SPEED, &[v, w])[0] as u32);
        let line = |s: String| shopprompt::offer(Source::Chauffeur, Some((0.0, s)));
        if elapsed / 2000 != elapsed.saturating_sub(50) / 2000 && std::env::var_os("LARP_SHOP_WHERE").is_some() {
            tracing::info!("chauffeur: {:?} at {pos:.2?}, speed {speed:.1}, passenger {:.1} m away", t.phase, dist(player, pos));
        }
        match t.phase {
            Phase::Seating => {
                drive(image, t, t.pickup, 8.0);
                t.progress = pos;
                t.change(Phase::Approach, now);
            }
            Phase::Approach | Phase::Driving => {
                let driving = t.phase == Phase::Driving;
                if driving && !seated {
                    stop(image, t);
                    return Some("You left the car.");
                }
                if driving && !t.road_goal && dist(pos, t.goal) < 180.0 {
                    if let Some((end, _)) = node(image, t.goal).filter(|(p, _)| dist(*p, t.goal) < 70.0) {
                        let reroute = dist(end, t.goal) > 3.0 || (end[2] - t.goal[2]).abs() > 3.0;
                        t.goal = end;
                        t.road_goal = true;
                        if reroute {
                            drive(image, t, end, 12.0);
                        }
                    }
                }
                let goal = if driving { t.goal } else { t.pickup };
                let left = dist(pos, goal);
                if left < (if driving { 12.0 } else { 7.0 }) && (pos[2] - goal[2]).abs() < 5.0 {
                    stop(image, t);
                    t.change(if driving { Phase::Stopping } else { Phase::Waiting }, now);
                } else {
                    line(format!("{}   {:.0} m", if driving { "Destination" } else { "Chauffeur" }, left));
                    if dist(pos, t.progress) > 3.0 {
                        t.last_move = now;
                        t.progress = pos;
                        t.retries = 0;
                    }
                    let still = now.saturating_sub(t.last_move);
                    if still > 12_000 && (still > 40_000 || call(image + AT_LIGHTS, &[v, w])[0] & 255 == 0) {
                        if t.retries >= 2 {
                            stop(image, t);
                            if !driving {
                                return Some("The driver cannot reach you. Try another street.");
                            }
                            t.cancelled = true;
                            t.change(Phase::Stopping, now);
                            menu::status("The driver cannot reach your waypoint.");
                        } else {
                            drive(image, t, goal, if driving { 16.0 } else { 7.0 });
                            t.last_move = now;
                            t.retries += 1;
                        }
                    }
                    if !driving && (elapsed > 90_000 || dist(player, t.pickup) > 100.0) {
                        return Some("Pickup expired.");
                    }
                }
            }
            Phase::Waiting => {
                let d = dist(player, pos);
                if seated {
                    t.change(Phase::Boarding, now);
                } else if elapsed > 100_000 || d > 100.0 {
                    return Some("Pickup expired.");
                } else if d <= 10.0 && (player[2] - pos[2]).abs() < 3.0 && speed < 1.0 {
                    line("Hold Y   Ride to your waypoint".into());
                    if shopprompt::pressed(Source::Chauffeur) && call(image + IN_ANY, &[m, n, 0, 0, 0])[0] & 255 == 0 {
                        let Some(seat) = [1, 2, 0].into_iter().find(|&s| call(image + FREE, &[v, w, s])[0] & 255 != 0) else {
                            return Some("No passenger seat is free.");
                        };
                        call(image + SEAT, &[m, n, v, w, seat]);
                        t.change(Phase::Boarding, now);
                    }
                } else {
                    line(format!("Your chauffeur is waiting.   {d:.0} m"));
                }
            }
            Phase::Boarding => {
                if seated {
                    // Road nodes can already be available at boarding, even
                    // when the map marker is below the street. For distant
                    // destinations we check again once the district loads.
                    if let Some((end, _)) = node(image, t.goal).filter(|(p, _)| dist(*p, t.goal) < 70.0 && dist(*p, pos) >= 12.0) {
                        t.goal = end;
                        t.road_goal = true;
                    }
                    drive(image, t, t.goal, 18.0);
                    t.progress = pos;
                    t.change(Phase::Driving, now);
                } else if elapsed > 3000 {
                    t.change(Phase::Waiting, now);
                }
            }
            Phase::Stopping => {
                if !seated {
                    return Some("Ride ended.");
                }
                if speed < 0.8 {
                    call(image + LEAVE, &[m, n, 0, 0]);
                    t.change(Phase::Exit, now);
                } else if elapsed > 10000 {
                    return Some("Ride ended. Get out when the car stops.");
                }
            }
            Phase::Exit => {
                if !seated || elapsed > 6000 {
                    return Some(if t.cancelled { "Ride ended." } else { "You have arrived." });
                }
            }
            _ => {}
        }
        None
    }
}

unsafe fn road_tick(image: usize, native: usize, me: Entity, now: u64, command: Option<Command>) {
    let mut trip = TRIP.lock().unwrap_or_else(|e| e.into_inner());
    if trip.as_ref().is_some_and(|t| t.generation != crate::modsave::generation()) {
        *trip = None;
        CAR_ACTIVE.store(false, Ordering::Release);
        shopprompt::offer(Source::Chauffeur, None);
    }
    // SAFETY: this is the maker thread. Discard old handles on a world change.
    unsafe {
        if let Some(Command::Start(to)) = command {
            match begin(image, me, now, to) {
                Ok(t) => {
                    *trip = Some(t);
                    CAR_ACTIVE.store(true, Ordering::Release);
                    menu::status("Your driver is on the way.");
                }
                Err(reason) => {
                    menu::status(reason);
                    return;
                }
            }
        }
        let Some(t) = trip.as_mut() else { return };
        let delta = now.saturating_sub(t.last);
        t.last = now;
        if matches!(command, Some(Command::Cancel)) {
            t.cancelled = true;
        }
        if !crate::modsave::ready() || crate::shopclock::standing() {
            t.since += delta;
            t.last_move += delta;
            return;
        }
        let left = t.client != me || call(image + DEAD, &[me[0], me[1], 1])[0] & 255 != 0;
        t.cancelled |= left;
        let result = if left && t.task.is_none() {
            Some("Ride ended.")
        } else if t.task.is_some() && t.owner != call(image + THREAD_ID, &[])[0] as u32 {
            Some("Pickup interrupted.")
        } else {
            step(image, native, t, now)
        };
        if let Some(reason) = result {
            tracing::info!("chauffeur: {:?}: {reason}", t.phase);
            finish(image, t);
            *trip = None;
            CAR_ACTIVE.store(false, Ordering::Release);
            shopprompt::offer(Source::Chauffeur, None);
            menu::status(reason);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pickup_excludes_overpasses_and_bad_positions() {
        assert!(pickup_ok([0., 0., 0.], [10., 2., 2.]));
        assert!(!pickup_ok([0., 0., 0.], [0., 0., 20.]));
        assert!(!pickup_ok([0., 0., 0.], [f32::NAN, 0., 0.]));
        assert!(!pickup_ok([0., 0., 0.], [50., 0., 0.]));
    }
    #[test]
    fn transport_rows_match_services() {
        for entry in rows() {
            assert!(is_ours(entry.key));
            assert!(detail(entry.key).is_some());
        }
        assert!(!is_ours(0x5254_0003));
    }
}
