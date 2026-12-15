//! Fixtures a home's owner buys in PandaMart (the owner, 2026-12-11: "make
//! them buy a fridge and workout stuff"; phone-mod\design\UPGRADES.md).
//!
//! A pack is one of the home's switchable fixture groups (shoprooms.rs
//! FIXTURE_GROUPS: a prop line of the home's table with `group <name>`), so
//! a pack is a named group with a price and a line of text: the designer's
//! later packs need only their `group` lines and a row in [`PACKS`]. An
//! owned home's page has a "Aménager" button (a catalogue row whose parent
//! is the home) that opens the home's packs: each pack a row whose parent is
//! that Customize row, with its line of text, price and state. The rows are
//! listed only while the home is owned. Buying charges through shopmoney,
//! then `shoprooms::set_fixture` turns the group on: the props appear at
//! once if he is inside, the per-save state keeps them.
//!
//! A garage whose table has groups (Domestic Timbers Garage, design\
//! ba1ca319-domestic-timbers-garage.txt) gets the same Customize page: its
//! packs are the garage:* groups, and its free decor is a poster.

use std::sync::Mutex;

use larp_hle::settings::shop as menu;

use crate::shopconfig::K;
use crate::shopmoney::{Ask, money};

/// The packs' catalogue keys: 0x5041_0000 | home's way index << 8 | the
/// group's bit (no item of the title's database has these: the shop's own
/// ranges are 0xe3e0_0000 for the empire and 0x5354_4100 for the stash).
const KEY_BASE: u32 = 0x5041_0000;
const KEY_MASK: u32 = 0xffff_0000;

/// Home classes for the prices (UPGRADES.md "Prices"): the title charges
/// nothing for eight of the nine homes, so a share of the home's price would
/// be $0.
#[derive(Clone, Copy, PartialEq)]
enum Class {
    Budget,
    Mid,
    Upper,
    Luxury,
}

fn class_of(home: u32) -> Class {
    match home {
        0x3bbf_01dd | 0x16aa_abe0 | 0x85e7_36e9 => Class::Budget,
        0x2bfc_1c7d | 0x242f_09fb | 0x398a_64a7 | crate::shopentry::BELVILLE => Class::Mid,
        0x5c9c_70e7 | 0xcb30_8c9e => Class::Upper,
        _ => Class::Luxury,
    }
}

/// A pack: its group, its name in the app, one line of fact, the price by
/// class (budget, mid, upper, luxury), the group it needs first, and the
/// group it replaces in a home where both use one corner.
struct Pack {
    group: &'static str,
    name: &'static str,
    about: &'static str,
    /// shopconfig's keys by class; none: no charge (the decor).
    prices: Option<[K; 4]>,
    needs: Option<&'static str>,
}

/// UPGRADES.md's table; the 53 lb kettlebell is a second purchase (lead,
/// 2026-12-12) at two thirds of the pair's price; the shower at the fridge's.
/// The garage packs: UPGRADES.md's garage table (one price in every class;
/// texts of revision 2.1, 2026-12-12).
const PACKS: [Pack; 16] = [
    Pack { group: "fridge", name: "Frigo", about: "Un frigo rempli. Maintiens Y devant pour manger : {meal} passent et ta santé remonte au maximum.", prices: Some([K::FRIDGE_BUDGET, K::FRIDGE_MID, K::FRIDGE_UPPER, K::FRIDGE_LUXURY]), needs: None },
    Pack { group: "shower", name: "Douche", about: "Une douche. Maintiens Y dedans pour te laver : {shower} passent.", prices: Some([K::SHOWER_BUDGET, K::SHOWER_MID, K::SHOWER_UPPER, K::SHOWER_LUXURY]), needs: None },
    Pack { group: "workout:kettlebell", name: "Kettlebell", about: "Un kettlebell de 16 kg. Appuie sur Y devant pour faire des swings.", prices: Some([K::KETTLEBELL_BUDGET, K::KETTLEBELL_MID, K::KETTLEBELL_UPPER, K::KETTLEBELL_LUXURY]), needs: None },
    Pack { group: "workout:kettlebell2", name: "53 lb kettlebell", about: "Un kettlebell de 24 kg à côté du premier. Appuie sur Y devant pour des swings plus lourds.", prices: Some([K::KETTLEBELL2_BUDGET, K::KETTLEBELL2_MID, K::KETTLEBELL2_UPPER, K::KETTLEBELL2_LUXURY]), needs: Some("workout:kettlebell") },
    Pack { group: "workout:treadmill", name: "Tapis de course", about: "Un tapis de course. Appuie sur Y devant pour courir.", prices: Some([K::TREADMILL_BUDGET, K::TREADMILL_MID, K::TREADMILL_UPPER, K::TREADMILL_LUXURY]), needs: None },
    Pack { group: "workout:bench", name: "Banc de musculation", about: "Un banc avec une barre. Appuie sur Y devant pour faire du développé couché.", prices: Some([K::BENCH_BUDGET, K::BENCH_MID, K::BENCH_UPPER, K::BENCH_LUXURY]), needs: None },
    Pack { group: "snacks", name: "Distributeur de snacks", about: "Le distributeur WORK BAR de la salle de sport, avec le menu du jeu.", prices: Some([K::SNACKS_BUDGET, K::SNACKS_MID, K::SNACKS_UPPER, K::SNACKS_LUXURY]), needs: None },
    Pack { group: "tv", name: "TV", about: "Une télé sur un meuble.", prices: Some([K::TV_BUDGET, K::TV_MID, K::TV_UPPER, K::TV_LUXURY]), needs: None },
    Pack { group: "wardrobe", name: "Armoire", about: "Une armoire pour la chambre.", prices: Some([K::WARDROBE_BUDGET, K::WARDROBE_MID, K::WARDROBE_UPPER, K::WARDROBE_LUXURY]), needs: None },
    Pack { group: "decor", name: "Tapis et plantes", about: "Des tapis et des plantes pour les pièces. Gratuit.", prices: None, needs: None },
    Pack { group: "garage:storage", name: "Étagère en acier", about: "Une étagère en acier à cinq niveaux dans le coin. Range les cartons et les caisses à outils.", prices: Some([K::GARAGE_SHELF; 4]), needs: None },
    Pack { group: "garage:tools", name: "Servante d'atelier", about: "Une servante rouge avec un jeu de douilles, un panneau d'outils et un cric rouleur.", prices: Some([K::GARAGE_TOOLS; 4]), needs: None },
    Pack { group: "garage:bench", name: "Étau et touret", about: "Un étau et un touret à meuler sur l'établi.", prices: Some([K::GARAGE_BENCH; 4]), needs: None },
    Pack { group: "staff", name: "Femme de ménage", about: "Une femme de ménage, présente quand tu es chez toi. Maintiens Y à côté d'elle pour un repas : {meal} passent et ta santé remonte au maximum.", prices: Some([K::HOUSEKEEPER_MID, K::HOUSEKEEPER_MID, K::HOUSEKEEPER_UPPER, K::HOUSEKEEPER_LUXURY]), needs: None },
    Pack { group: "staff:cook", name: "Cuisinier", about: "Un cuisinier, en cuisine quand tu es chez toi. Maintiens Y à côté de lui pour un repas : {meal} passent et ta santé remonte au maximum.", prices: Some([K::COOK; 4]), needs: None },
    Pack { group: "staff:butler", name: "Majordome", about: "Maintiens Y à côté de lui dans la salle de sport pour un repas et un brin de toilette. En {meal}, ta santé et ton endurance remontent au maximum et il t'annonce les recettes à récupérer.", prices: Some([K::BUTLER; 4]), needs: None },
];

/// A garage's free decor (UPGRADES.md: the garage poster).
const GARAGE_DECOR: Pack = Pack { group: "decor", name: "Affiche de garage", about: "Une affiche au-dessus du coin étagère. Gratuit.", prices: None, needs: None };

/// The motels' staff: room service (design\STAFF.md), at a budget price.
const ROOM_SERVICE: Pack = Pack { group: "staff", name: "Service en chambre", about: "Le service en chambre, apporté par une femme de ménage quand tu es là. Maintiens Y à côté d'elle pour un repas : {meal} passent et ta santé remonte au maximum.", prices: Some([K::ROOM_SERVICE; 4]), needs: None };

/// The housekeeper's text while the home's cook is hired (STAFF.md: the meal
/// is his, she keeps the rooms tidy).
const TIDY_ABOUT: &str = "Une femme de ménage qui garde les pièces en ordre quand tu es chez toi.";

/// The two motel rooms: room service instead of a housekeeper.
fn motel(home: u32) -> bool {
    matches!(home, 0x16aa_abe0 | 0x85e7_36e9)
}

/// Groups that share one corner of a home: buying one turns the other off
/// (the condo's window corner, design\all-homes.txt revision 2).
const SHARED: [(u32, &str, &str); 1] = [(0x5c9c_70e7, "workout:kettlebell", "workout:treadmill")];

/// A pack's name inside a sentence: its first letter small, unless its first
/// word is all capitals ("TV").
fn lower(name: &str) -> String {
    let first = name.split(' ').next().unwrap_or("");
    if first.len() > 1 && first.chars().all(|c| c.is_ascii_uppercase()) {
        return name.to_owned();
    }
    let mut c = name.chars();
    c.next().map_or_else(String::new, |f| f.to_lowercase().collect::<String>() + c.as_str())
}

fn pack(group: &str) -> Option<&'static Pack> {
    PACKS.iter().find(|p| p.group == group)
}

/// The pack of `group` as `home` sells it (a garage's decor is its poster).
fn pack_in(home: u32, group: &str) -> Option<&'static Pack> {
    if group == "staff:butler" && !crate::shoprooms::staff::has_place(home, group) {
        return None;
    }
    if group == "decor" && is_garage(home) {
        return Some(&GARAGE_DECOR);
    }
    if group == "staff" && motel(home) {
        return Some(&ROOM_SERVICE);
    }
    pack(group)
}

/// A garage (no mod-made home) whose room table has groups.
fn is_garage(key: u32) -> bool {
    crate::shopentry::WAYS.iter().any(|w| w.key == key && !crate::shopentry::is_home(w))
}

/// A way whose packs are sold: a mod-made home, or a garage with groups.
fn sells(w: &crate::shopentry::Way) -> bool {
    crate::shopentry::is_home(w) || (!crate::business::is_business(w.key) && !crate::shoprooms::fixture_groups_of(w.key).is_empty())
}

fn way(i: usize) -> Option<&'static crate::shopentry::Way> {
    crate::shopentry::WAYS.get(i).filter(|w| sells(w))
}

fn key(way: usize, bit: u8) -> u32 {
    KEY_BASE | (way as u32) << 8 | u32::from(bit)
}

/// The low byte of a home's Customize row.
const CUSTOMIZE: u8 = 0xff;

/// Whether `key` is a home's Customize row (a page of its own).
pub(crate) fn is_customize(key: u32) -> bool {
    customize_home(key).is_some()
}

/// The home of a Customize row's key.
fn customize_home(key: u32) -> Option<&'static crate::shopentry::Way> {
    (is_ours(key) && key & 0xff == u32::from(CUSTOMIZE)).then(|| way((key >> 8 & 0xff) as usize)).flatten()
}

/// Whether row `key` (a Customize row or a pack) belongs to a garage: the
/// phone then shows it under Garages, not Homes (run 716: a garage's
/// Customize page was headed "Maisons").
pub(crate) fn of_garage(key: u32) -> bool {
    customize_home(key).or_else(|| parts(key).map(|p| p.1)).is_some_and(|w| is_garage(w.key))
}

/// The home and group of a pack's key (none for another module's key: run
/// 707, the bodyguards' tier rows 0x4247_0001..3 were read as packs of the
/// first home and vanished from the phone's Bodyguards list).
fn parts(key: u32) -> Option<(usize, &'static crate::shopentry::Way, &'static str)> {
    if !is_ours(key) {
        return None;
    }
    let i = (key >> 8 & 0xff) as usize;
    let w = way(i)?;
    let group = crate::shoprooms::FIXTURE_GROUPS.get((key & 0xff) as usize)?;
    Some((i, w, group))
}

pub(crate) fn is_ours(key: u32) -> bool {
    key & KEY_MASK == KEY_BASE
}

/// The packs of every mod-made home whose table has them (a group with
/// nothing to offer in a home is left out), for the catalogue.
pub(crate) fn rows() -> Vec<menu::Entry> {
    let mut v = Vec::new();
    for (i, w) in crate::shopentry::WAYS.iter().enumerate().filter(|(_, w)| sells(w)) {
        let groups: Vec<&str> = crate::shoprooms::fixture_groups_of(w.key).into_iter().filter(|g| pack_in(w.key, g).is_some()).collect();
        if groups.is_empty() {
            continue;
        }
        v.push(menu::Entry { key: key(i, CUSTOMIZE), name: format!("  {} : aménager", w.name) });
        for group in groups {
            if let (Some(p), Some(bit)) = (pack_in(w.key, group), crate::shoprooms::FIXTURE_GROUPS.iter().position(|g| *g == group)) {
                v.push(menu::Entry { key: key(i, bit as u8), name: format!("  {}: {} {}", w.name, lower(p.name), money(i64::from(price(w.key, p)))) });
            }
        }
    }
    v
}

fn price(home: u32, p: &Pack) -> u32 {
    p.prices.map_or(0, |k| crate::shopconfig::money(k[class_of(home) as usize]))
}

/// The phone app's description of row `key`: the page it is a button of
/// (a Customize row: its home's; a pack: its home's Customize row), its
/// name and its text.
pub(crate) fn detail(key: u32) -> Option<(u32, String, String)> {
    if let Some(w) = customize_home(key) {
        let what = if is_garage(w.key) { "garage" } else { "home" };
        return Some((w.key, "Aménager".to_owned(), format!("Équipe {}. Ce que tu achètes est installé tout de suite si tu es à l'intérieur, et reste avec la propriété.", w.name)));
    }
    let (i, w, group) = parts(key)?;
    let p = pack_in(w.key, group)?;
    // Two packs that share a corner say so in their text.
    let about = match replaces(w.key, group).and_then(pack) {
        Some(o) => format!("{} Il prend la place de cet équipement ({}) : l'acheter retire « {} ».", crate::shopconfig::fill(p.about), lower(o.name), lower(o.name)),
        None if group == "staff" && crate::shoprooms::staff::cook_hired(w.key) => TIDY_ABOUT.to_owned(),
        None => crate::shopconfig::fill(p.about),
    };
    Some((self::key(i, CUSTOMIZE), p.name.to_owned(), about))
}

/// What blocks buying `group` in `home` now, for the row: none, or the
/// reason.
fn blocked(home: u32, p: &Pack) -> Option<String> {
    if let Some(n) = p.needs
        && !crate::shoprooms::has_fixture(home, n)
    {
        return Some(format!("Achète d'abord : {}", lower(pack(n).map_or(n, |x| x.name))));
    }
    None
}

/// The group `group` replaces in `home`, if the two share a corner.
fn replaces(home: u32, group: &str) -> Option<&'static str> {
    SHARED.iter().find(|s| s.0 == home && (s.1 == group || s.2 == group)).map(|s| if s.1 == group { s.2 } else { s.1 })
}

/// The rows' live state (buttons on the home's pages) and the keys to hide
/// (packs of homes not owned).
pub(crate) fn live() -> (Vec<(u32, menu::Live)>, Vec<u32>) {
    let mut live = Vec::new();
    let mut hidden = Vec::new();
    for e in rows() {
        if let Some(w) = customize_home(e.key) {
            if !crate::shopentry::owned(w.key) {
                hidden.push(e.key);
                continue;
            }
            let groups = crate::shoprooms::fixture_groups_of(w.key);
            let all = groups.iter().filter(|g| pack_in(w.key, g).is_some()).count();
            let have = groups.iter().filter(|g| pack_in(w.key, g).is_some() && crate::shoprooms::has_fixture(w.key, g)).count();
            live.push((e.key, menu::Live { button: Some("Aménager".into()), price: Some(format!("{have} sur {all} installés")), ..Default::default() }));
            continue;
        }
        let Some((_, w, group)) = parts(e.key) else { continue };
        let Some(p) = pack_in(w.key, group) else { continue };
        if !crate::shopentry::owned(w.key) {
            hidden.push(e.key);
            continue;
        }
        let butler = group == "staff:butler";
        let l = if crate::shoprooms::has_fixture(w.key, group) {
            menu::Live { button: Some(p.name.to_owned()), tag: Some(if butler { "Embauché" } else { "Installé" }.into()), disabled: true, ..Default::default() }
        } else if let Some(why) = blocked(w.key, p) {
            menu::Live { button: Some(format!("{}: {why}", p.name)), tag: Some(money(i64::from(price(w.key, p)))), disabled: true, ..Default::default() }
        } else {
            match price(w.key, p) {
                0 => menu::Live { button: Some(if butler { "Embaucher le majordome".to_owned() } else { format!("Ajouter {}", lower(p.name)) }), price: Some("Gratuit".into()), ..Default::default() },
                c => menu::Live { button: Some(if butler { "Embaucher le majordome".to_owned() } else { format!("Acheter {}", lower(p.name)) }), price: Some(money(i64::from(c))), ..Default::default() },
            }
        };
        live.push((e.key, l));
    }
    (live, hidden)
}

/// A purchase asked for (by the app or the panel) and not yet started, and
/// one in progress (its money ticket).
struct State {
    asked: Option<u32>,
    job: Option<(u64, u32, u32)>,
}

static STATE: Mutex<State> = Mutex::new(State { asked: None, job: None });

/// The shop's menu asked for pack `key`: checked, then charged on the next
/// tick of the script thread.
pub(crate) fn ask(key: u32) {
    // The text panel's Customize row: what the home has and what it costs.
    if let Some(w) = customize_home(key) {
        let list: Vec<String> = crate::shoprooms::fixture_groups_of(w.key)
            .into_iter()
            .filter_map(|g| pack_in(w.key, g).map(|p| (g, p)))
            .map(|(g, p)| if crate::shoprooms::has_fixture(w.key, g) { format!("{} installé", lower(p.name)) } else { format!("{} {}", lower(p.name), money(i64::from(price(w.key, p)))) })
            .collect();
        menu::status(format!("{}: {}.", w.name, list.join(", ")));
        return;
    }
    let Some((_, w, group)) = parts(key) else { return };
    let Some(p) = pack_in(w.key, group) else { return };
    let text = if !crate::shopentry::owned(w.key) {
        Some(format!("Achète d'abord {}.", w.name))
    } else if crate::shoprooms::has_fixture(w.key, group) {
        Some(format!("« {} » est déjà dans {}.", lower(p.name), w.name))
    } else if let Some(why) = blocked(w.key, p) {
        Some(format!("Non acheté. {why}."))
    } else {
        None
    };
    if let Some(t) = text {
        menu::status(t);
        return;
    }
    let mut s = STATE.lock().unwrap_or_else(|e| e.into_inner());
    if s.asked.is_some() || s.job.is_some() {
        menu::status("Un autre achat est en cours. Réessaie dans un instant.");
        return;
    }
    s.asked = Some(key);
    if price(w.key, p) > 0 {
        menu::status(format!("Paiement de {} pour « {} » dans {}.", money(i64::from(price(w.key, p))), lower(p.name), w.name));
    }
}

/// INVENTORY_ID_FROM_PED (ped 2 cells) -> the player's inventory.
const INVENTORY_ID_FROM_PED: crate::modaddr::Addr = crate::modaddr::Addr(0x3e8_a2d0);

/// Starts an asked purchase and settles a finished one (the shop's hook, on
/// a script thread; `original` is PLAYER_PED_ID's handler as it was).
///
/// # Safety
/// As `shop::call`: inside a native call on a script thread of `image`.
pub(crate) unsafe fn tick(image: usize, original: usize) {
    let mut s = STATE.lock().unwrap_or_else(|e| e.into_inner());
    if s.asked.is_none() && s.job.is_none() {
        return;
    }
    // SAFETY: by contract; a native with no argument, then one with the ped.
    let inventory = unsafe {
        let me = crate::shop::call(original, &[]);
        crate::shop::call(image + INVENTORY_ID_FROM_PED, &[me[0], me[1]])[0] as u32
    };
    if let (Some(key), None) = (s.asked, s.job) {
        s.asked = None;
        let Some((_, w, group)) = parts(key) else { return };
        let Some(p) = pack_in(w.key, group) else { return };
        let cost = price(w.key, p);
        // A free pack (rugs and plants): no money moves.
        if cost == 0 {
            crate::shoprooms::set_fixture(w.key, group, true);
            menu::status(if group == "staff:butler" { "Majordome embauché. Il t'attend dans la salle de sport.".to_owned() } else { format!("« {} » ajouté dans {}.", lower(p.name), w.name) });
            return;
        }
        // SAFETY: by contract.
        match unsafe { crate::shopmoney::start(image, inventory, Ask::Charge(cost), "a home's fixture") } {
            Ok(t) => s.job = Some((t, key, cost)),
            Err(e) => menu::status(format!("« {} » non acheté. {e}", lower(p.name))),
        }
        return;
    }
    let Some((ticket, key, cost)) = s.job else { return };
    let Some(o) = crate::shopmoney::take(ticket) else { return };
    s.job = None;
    let Some((_, w, group)) = parts(key) else { return };
    let Some(p) = pack_in(w.key, group) else { return };
    if !o.charged() {
        tracing::warn!("packs: {} for {} not charged: {o:?}", p.name, w.name);
        menu::status(format!("« {} » non acheté. {}.", lower(p.name), o.why()));
        return;
    }
    // The other of a shared corner goes, with what needs it.
    let mut gone = String::new();
    if let Some(other) = replaces(w.key, group).filter(|o| crate::shoprooms::has_fixture(w.key, o)) {
        crate::shoprooms::set_fixture(w.key, other, false);
        for q in PACKS.iter().filter(|q| q.needs == Some(other)) {
            crate::shoprooms::set_fixture(w.key, q.group, false);
        }
        gone = format!(" « {} » a été retiré.", lower(pack(other).map_or(other, |x| x.name)));
    }
    crate::shoprooms::set_fixture(w.key, group, true);
    tracing::info!("packs: {} bought for {} for {} (cash {} -> {})", p.name, w.name, money(i64::from(cost)), money(o.before), money(o.after));
    menu::status(if group == "staff:butler" {
        format!("Majordome embauché pour {}. Il t'attend dans la salle de sport.", money(i64::from(cost)))
    } else {
        format!("« {} » acheté pour {} ({}).{gone}", lower(p.name), w.name, money(i64::from(cost)))
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_butler_has_one_penthouse_customize_row() {
        let all = rows();
        let hires: Vec<_> = all.iter().filter(|row| row.name.contains(": majordome ")).collect();
        assert_eq!(hires.len(), 1);
        let row = hires[0];
        assert_eq!(row.name, "  Pegassi Penthouse: majordome 50 000 $");
        let (parent, name, about) = detail(row.key).unwrap();
        assert_eq!(customize_home(parent).unwrap().key, 0x01c6_75fb);
        assert_eq!(name, "Majordome");
        assert!(about.contains("15 minutes"));
        assert!(pack_in(0x5c9c_70e7, "staff:butler").is_none());
    }

    #[test]
    fn keys_and_prices() {
        assert!(is_ours(key(3, 1)) && !is_ours(0xe3e0_0010) && !is_ours(0x5354_4103));
        // Classes as UPGRADES.md: the condo is upper, the trailer budget.
        assert_eq!(price(0x5c9c_70e7, pack("fridge").unwrap()), 2_500);
        assert_eq!(price(0x3bbf_01dd, pack("workout:kettlebell").unwrap()), 900);
        assert_eq!(replaces(0x5c9c_70e7, "workout:treadmill"), Some("workout:kettlebell"));
        assert_eq!(replaces(0x2bfc_1c7d, "workout:treadmill"), None);
        assert_eq!(price(0x2bfc_1c7d, pack("decor").unwrap()), 0);
        assert_eq!(lower("TV"), "TV");
        assert_eq!(lower("53 lb kettlebell"), "53 lb kettlebell");
        assert_eq!(lower("Distributeur de snacks"), "distributeur de snacks");
        // Every pack's group is one the rooms know.
        for p in &PACKS {
            assert!(crate::shoprooms::FIXTURE_GROUPS.contains(&p.group), "{}", p.group);
        }
        // Domestic Timbers Garage sells its three packs and its poster, at
        // UPGRADES.md's prices; a garage with no groups sells nothing.
        let g = 0xba1c_a319;
        assert!(is_garage(g) && !is_garage(0x5c9c_70e7));
        assert_eq!(pack_in(g, "decor").unwrap().name, "Affiche de garage");
        assert_eq!(pack_in(0x5c9c_70e7, "decor").unwrap().name, "Tapis et plantes");
        assert_eq!([("garage:storage", 800), ("garage:tools", 1_200), ("garage:bench", 900)].map(|(gr, _)| price(g, pack_in(g, gr).unwrap())), [800, 1_200, 900]);
        let names: Vec<String> = rows().into_iter().map(|e| e.name).collect();
        assert!(names.iter().any(|n| n == "  Domestic Timbers Garage : aménager"), "{names:?}");
        // 7th Avenue Garage (the same shell, revision 2) sells the same four; a
        // garage with no groups (Shore Court) sells nothing.
        assert!(names.iter().any(|n| n == "  7th Avenue Garage : aménager"), "{names:?}");
        assert_eq!(price(0xd113_02f8, pack_in(0xd113_02f8, "garage:storage").unwrap()), 800);
        assert!(!names.iter().any(|n| n.starts_with("  Shore Court Garage")));
        // Its Customize row and packs show under Garages; a home's under Homes.
        let is_garage_row = |n: &str| n.starts_with("  Domestic Timbers Garage") || n.starts_with("  7th Avenue Garage");
        let garage_rows: Vec<u32> = rows().into_iter().filter(|e| is_garage_row(&e.name)).map(|e| e.key).collect();
        assert_eq!(garage_rows.len(), 10);
        assert!(garage_rows.iter().all(|&k| of_garage(k)));
        assert!(rows().into_iter().filter(|e| !is_garage_row(&e.name)).all(|e| !of_garage(e.key)));
        // House staff by class (STAFF.md): room service in the motels, the
        // housekeeper by the home's class, cooks where the designer placed them.
        assert_eq!(pack_in(0x16aa_abe0, "staff").unwrap().name, "Service en chambre");
        assert_eq!(price(0x16aa_abe0, pack_in(0x16aa_abe0, "staff").unwrap()), 5_000);
        assert_eq!(price(0x2bfc_1c7d, pack_in(0x2bfc_1c7d, "staff").unwrap()), 20_000);
        assert_eq!(price(0x5c9c_70e7, pack_in(0x5c9c_70e7, "staff").unwrap()), 30_000);
        assert_eq!(price(0x01c6_75fb, pack_in(0x01c6_75fb, "staff").unwrap()), 40_000);
        // (Revision 3, R31: no cook in the beach house either.)
        assert!(!rows().iter().any(|e| e.name.starts_with("  Key Lento Beach House: cuisinier")));
        // (Revision 2, R30: no cook in the penthouse: no row for him there.)
        assert!(!rows().iter().any(|e| e.name.starts_with("  Pegassi Penthouse: cuisinier")));
        let all = rows();
        assert!(all.iter().any(|e| e.name == "  Vice Seven Condo: cuisinier 30 000 $"), "{:?}", all.iter().filter(|e| e.name.contains("cuisinier")).map(|e| &e.name).collect::<Vec<_>>());
        assert!(!all.iter().any(|e| e.name.starts_with("  Leonida Keys Trailer: femme de ménage") || e.name.starts_with("  Watson Bay House: cuisinier")));
        // Another module's rows are not packs (run 707: the bodyguards' tiers).
        for k in [0x4247_0001, 0x4247_0002, 0x4247_0003, 0x4247_00ff, 0x5550_0001, 0xe3e0_0010] {
            assert!(detail(k).is_none() && parts(k).is_none(), "{k:#x}");
        }
    }
}
