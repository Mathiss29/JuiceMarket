//! The phone app's view of the shop (phone-mod\PHONEAPP.md): every row of
//! the catalogue gets a group (vehicles by class, garages, homes,
//! businesses), a line about it and its catalogue photo; the prices are
//! read from the title's cost table. The app itself is
//! `larp_hle::settings::phoneapp`, drawn onto the phone's screen by
//! `larp_gpu::phonescreen`.
//!
//! To add rows (businesses, an empire): offer them in the catalogue as now
//! (`shop::install`) and give them a group here ([`group_of`]); a row whose
//! group is unknown is listed under "Autres". Pictures are looked for as
//! `<LARP_SHOP_PICTURES>\vehicles\<key>.png` or `buildings\<key>.png`
//! (default: the folder `catalog` beside larp.exe).

use crate::modaddr::Addr;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use larp_hle::settings::shop::{self as menu, Detail};

/// joaat("currency_cash").
const CASH: u32 = 0x7c40_7083;

/// The groups in the order the app lists them, with their symbols
/// (Segoe UI Symbol).
const GROUPS: [(&str, char); 15] = [
    ("Voitures", '\u{1F697}'),
    ("Motos et vélos", '\u{1F3CD}'),
    ("Camions, vans et utilitaires", '\u{1F69A}'),
    ("Bateaux", '\u{1F6A4}'),
    ("Hélicoptères", '\u{1F681}'),
    ("Avions", '\u{2708}'),
    ("Garages", '\u{1F17F}'),
    ("Maisons", '\u{1F3E0}'),
    ("Entreprises", '\u{1F3EA}'),
    ("Empire", '\u{1F4BC}'),
    ("Gardes du corps", '\u{1F6E1}'),
    ("Autres", '\u{1F6CD}'),
    // (After "Autres": the groups' numbers above stay as they were.)
    ("Pots-de-vin", '\u{1F46E}'),
    ("Transport privé", ' '),
    // Criminal Empire (ce_phone.rs): its own tile on the home page.
    (crate::ce_phone::GROUP, '\u{1F4BC}'),
];

/// The class of a vehicle model (the catalogue's model names, vehicles.tsv).
fn class_of(model: &str) -> usize {
    const BIKES: &[&str] = &[
        "akane", "avarus", "blazer4", "bmx", "carbonrs", "cliffhanger", "cruiser", "double", "esskey", "fcr", "manchez", "sanchez",
        "scorcher", "tribike", "verus", "zombieb",
    ];
    const SERVICE: &[&str] = &[
        "airbus", "airtug", "ambulance", "benson", "biff", "boxville", "bulldozer", "burrito", "caddy", "coach", "dump", "firetruk",
        "forklift", "hauler", "journey", "mule", "packer", "rhino", "riot", "ripley", "rubble", "rumpo", "speedo", "stockade", "tiptruck",
        "towtruck", "youga2",
    ];
    const BOATS: &[&str] = &["dinghy", "marquis", "seashark", "squalo", "submersible", "yakuruna", "dibnah"];
    const HELIS: &[&str] = &["buzzard", "cargobob", "maverick", "polmav", "seasparrow", "supervolito", "swift", "valkyrie", "volatus"];
    const PLANES: &[&str] = &["dodo", "duster", "jet", "lazer", "mammatus", "nimbus", "shamal"];
    if BIKES.contains(&model) {
        1
    } else if SERVICE.contains(&model) {
        2
    } else if BOATS.contains(&model) {
        3
    } else if HELIS.contains(&model) {
        4
    } else if PLANES.contains(&model) {
        5
    } else {
        0
    }
}

/// The folder of the catalogue's pictures.
fn pictures() -> PathBuf {
    if let Some(dir) = std::env::var_os("LARP_SHOP_PICTURES") {
        return PathBuf::from(dir);
    }
    std::env::current_exe().ok().and_then(|e| e.parent().map(|p| p.join("catalog"))).unwrap_or_default()
}

/// Gives every catalogue row its group, line and picture (once, after the
/// catalogue is offered).
pub(crate) fn install() {
    let dir = pictures();
    let homes: Vec<(u32, &str)> = crate::shopentry::WAYS.iter().filter(|w| crate::shopentry::is_home(w)).map(|w| (w.key, w.name)).collect();
    let mut details = Vec::new();
    for e in menu::catalog() {
        // The empire: its summary and operations listed, each operation's
        // supplies and upgrades as buttons on its page.
        if let Some(car) = crate::shopvalet::vehicle_key(e.key) {
            details.push((0, Detail { key: e.key, group: "Voitures".into(), icon: ' ', about: String::new(), picture: None, parent: Some(car), name: Some("Appeler le voiturier".into()), picture2: None }));
            continue;
        }
        // Criminal Empire: Rapport, Affaires and Caisse listed, the contracts
        // and the cash box's moves as buttons on their pages; no pictures.
        if let Some((parent, name, about)) = crate::ce_phone::detail(e.key) {
            details.push((14, Detail { key: e.key, group: GROUPS[14].0.into(), icon: GROUPS[14].1, about, picture: None, parent, name: Some(name), picture2: None }));
            continue;
        }
        if let Some((about, model)) = crate::shoprooms::rides::detail(e.key) {
            let picture = include_str!("vehicles.tsv").lines().filter_map(|line| line.split_once('\t')).find(|(_, name)| name.trim().eq_ignore_ascii_case(model))
                .and_then(|(key, _)| u32::from_str_radix(key.trim_start_matches("0x"), 16).ok())
                .map(|key| dir.join("vehicles").join(format!("{key:08x}.png"))).filter(|p| p.exists());
            details.push((13, Detail { key: e.key, group: GROUPS[13].0.into(), icon: ' ', about: about.into(), picture, parent: None, name: Some(e.name.clone()), picture2: None }));
            continue;
        }
        let mut parent = None;
        let (group, about, folder) = if crate::shopempire::is_ours(e.key) {
            let (summary, op) = (e.key & 0xfff0 == 0xfff0, (e.key >> 4 & 0xfff) as usize);
            if !summary && e.key & 0xf != 0 {
                parent = Some(e.key & !0xf);
            }
            let about = match crate::shopempire::OPS.get(op) {
                Some(o) if !summary => format!(
                    "Fabrique {} à partir de fournitures au fil du temps de jeu. Charge-les ici et vends-les à un acheteur ; plus il est loin, plus il paie. Les fournitures coûtent {} pièce.",
                    o.product,
                    crate::shopmoney::money(o.supply_cost())
                ),
                _ => "Tes opérations, leur stock, ton chargement et l'argent qu'on te doit.".to_owned(),
            };
            (9, about, "buildings")
        } else if let Some((home, _, about)) = crate::shopstash::detail(e.key) {
            // A home's "En faire ta résidence principale" button (the stash's place).
            parent = Some(home);
            (7, about, "buildings")
        } else if let Some((page, _, about)) = crate::shoppacks::detail(e.key) {
            // A home's Customize button (on the home's page) or one of its
            // packs (on the Customize page). A garage's under Garages.
            parent = Some(page);
            (if crate::shoppacks::of_garage(e.key) { 6 } else { 7 }, about, "buildings")
        } else if crate::shoprooms::cruise::is_ship(e.key) {
            (3, crate::shoprooms::cruise::ABOUT.to_owned(), "vehicles")
        } else if let Some((ship, _, about)) = crate::shoprooms::cruise::pack_detail(e.key).or_else(|| crate::shoprooms::cruise::dest_detail(e.key)) {
            // A cruise ship's pack (a button on its page).
            parent = Some(ship);
            (3, about, "vehicles")
        } else if let Some((yacht, _, about)) = crate::shoprooms::yacht::detail(e.key) {
            // A yacht's Crew button (on the yacht's page) or one of its crew.
            parent = Some(yacht);
            (3, about, "vehicles")
        } else if let Some((home, _, about)) = crate::homerent::detail(e.key) {
            // JuiceMarket: a home's rent switch or sale (buttons on its page).
            parent = Some(home);
            (7, about, "buildings")
        } else if let Some((business, _, about)) = crate::business::privacy_detail(e.key) {
            // A business's privacy switch (a button on its page).
            parent = Some(business);
            (8, about, "buildings")
        } else if let Some((page, _, about, empire)) = crate::business::upgrades::detail(e.key) {
            // A business's or an operation's Upgrades button (on its page)
            // or one of its upgrades (on the Upgrades page).
            parent = Some(page);
            (if empire { 9 } else { 8 }, about, "buildings")
        } else if let Some((_, about)) = crate::shoprooms::bribes::detail(e.key) {
            // Bribes: clear the wanted level, the police look away (shopbribes.rs).
            (12, about, "bribes")
        } else if let Some((page, _, about)) = crate::shoprooms::lot::detail(e.key) {
            // The parking lot, with the garages (shoplot.rs).
            parent = page;
            (6, about, "buildings")
        } else if let Some((page, _, about)) = crate::shoprooms::guards::detail(e.key) {
            // Bodyguards: the summary and the tiers listed, the dismiss rows
            // as buttons on the summary's page (shopguards.rs).
            parent = page;
            (10, about, "guards")
        } else if let Some(b) = crate::business::BUSINESSES.iter().find(|b| b.key == e.key) {
            (
                8,
                format!(
                    "Type : {}. Rapporte {} par jour et se rembourse en {} jours. Les recettes attendent jusqu'à {} ; maintiens Y {} pour les récupérer.{}",
                    b.kind,
                    crate::shopmoney::money(i64::from(b.per_day())),
                    (u64::from(b.price()) + u64::from(b.per_day().max(1)) - 1) / u64::from(b.per_day().max(1)),
                    crate::business::wait_days_text(crate::shopconfig::int(crate::shopconfig::K::TAKINGS_WAIT_DAYS)),
                    crate::business::collect_where(b),
                    if b.privacy { " Une fois à toi, tu peux le rendre privé depuis cette page." } else { "" }
                ),
                "buildings",
            )
        } else if e.key == crate::shopentry::BELVILLE {
            (7, "Une maison meublée avec piscine et jardin clôturé. Maintiens Y devant la porte d'entrée pour entrer. Aménage-la ou fais-en ta résidence principale. Pas de place de garage.".to_owned(), "buildings")
        } else if homes.iter().any(|h| h.0 == e.key) {
            (7, "Une maison avec son icône sur la carte. Maintiens Y devant sa porte pour entrer.".to_owned(), "buildings")
        } else if crate::shop::HOUSES.contains(&e.key) {
            (6, "Un garage avec son icône sur la carte et sa porte roulante. Les véhicules que tu achètes se garent dans tes garages.".to_owned(), "buildings")
        } else if let Some(y) = crate::shoprooms::yacht::yacht_of(e.key) {
            (3, y.about.to_owned(), "vehicles")
        } else {
            let class = class_of(&e.name);
            (
                class,
                format!(
                    "{}. Il se gare sur une place libre de l'un de tes garages et apparaît tout de suite dans Mes véhicules.",
                    ["Une voiture", "Une moto ou un vélo", "Un camion, un van ou un utilitaire", "Un bateau", "Un hélicoptère", "Un avion"][class]
                ),
                "vehicles",
            )
        };
        // (The empire's summary has no picture: no empty photo box.)
        let summary_row = (crate::shopempire::is_ours(e.key) && e.key & 0xfff0 == 0xfff0) || crate::shoppacks::is_ours(e.key) || crate::shopstash::is_ours(e.key) || crate::business::is_privacy(e.key) || crate::homerent::is_ours(e.key)
            || (crate::shoprooms::guards::is_ours(e.key) && !dir.join("guards").join(format!("{:08x}.png", e.key)).exists())
            || (crate::business::upgrades::is_ours(e.key) && crate::business::upgrades::page_of(e.key).is_none())
            || crate::shoprooms::yacht::is_ours(e.key)
            || crate::shoprooms::cruise::is_pack(e.key)
            || crate::shoprooms::cruise::is_dest(e.key)
            || crate::shoprooms::bribes::is_ours(e.key)
            || (crate::shoprooms::lot::is_ours(e.key) && !dir.join("buildings").join(format!("{:08x}.png", e.key)).exists());
        let picture = (!summary_row).then(|| dir.join(folder).join(format!("{:08x}.png", e.key)));
        // An operation's own rows (supplies and the rest) show the operation's
        // picture (run 795: twenty pages without one).
        let picture = if crate::shopempire::is_ours(e.key) && e.key & 0xf != 0 && e.key & 0xfff0 != 0xfff0 {
            Some(dir.join("buildings").join(format!("{:08x}.png", e.key & !0xf)))
        } else {
            picture
        };
        // A home's Customize page shows the home's inside (else its outside).
        // An Upgrades page likewise shows its place's inside, else its outside
        // (run 710: the page was half empty without one).
        let picture = match crate::business::upgrades::page_of(e.key) {
            Some(place) => {
                let inside = dir.join("buildings").join(format!("{place:08x}-inside.png"));
                Some(if inside.exists() { inside } else { dir.join("buildings").join(format!("{place:08x}.png")) })
            }
            None => picture,
        };
        let picture = match crate::shoppacks::detail(e.key).filter(|_| crate::shoppacks::is_customize(e.key)) {
            Some((home, _, _)) => {
                let inside = dir.join("buildings").join(format!("{home:08x}-inside.png"));
                Some(if inside.exists() { inside } else { dir.join("buildings").join(format!("{home:08x}.png")) })
            }
            None => picture,
        };
        // (A row whose photo does not exist shows no photo box rather than "No
        // photo yet": the submersible has no model in the title to photograph,
        // and two unnamed garages' keys are not known for their pictures.)
        let picture = picture.filter(|p| p.exists() || std::env::var_os("LARP_SHOP_PICTURES_STRICT").is_some());
        // The names without the panel's prefixes and prices.
        let name = if crate::shopempire::is_ours(e.key) {
            let op = (e.key >> 4 & 0xfff) as usize;
            Some(if e.key & 0xfff0 == 0xfff0 { "Résumé".to_owned() } else { crate::shopempire::OPS.get(op).map_or_else(String::new, |o| o.name.to_owned()) })
        } else if let Some((_, name, _)) = crate::shoppacks::detail(e.key).or_else(|| crate::shopstash::detail(e.key)).or_else(|| crate::business::privacy_detail(e.key)).or_else(|| crate::homerent::detail(e.key)).or_else(|| crate::shoprooms::yacht::detail(e.key)).or_else(|| crate::shoprooms::cruise::pack_detail(e.key)).or_else(|| crate::shoprooms::cruise::dest_detail(e.key)) {
            Some(name)
        } else {
            crate::business::BUSINESSES.iter().find(|b| b.key == e.key).map(|b| b.name.to_owned()).or_else(|| crate::shoprooms::guards::detail(e.key).map(|d| d.1)).or_else(|| crate::shoprooms::lot::detail(e.key).map(|d| d.1)).or_else(|| crate::business::upgrades::detail(e.key).map(|d| d.1)).or_else(|| crate::shoprooms::bribes::detail(e.key).map(|d| d.0))
        };
        // The broker's line first (shopvoice.rs), the item's own text after it.
        let about = match crate::shopvoice::pitch(e.key, group, name.as_deref().unwrap_or(&e.name)) {
            Some(line) => format!("{line} {about}"),
            None => about,
        };
        let inside = dir.join(folder).join(format!("{:08x}-inside.png", e.key));
        let picture2 = ((homes.iter().any(|h| h.0 == e.key) || crate::business::is_business(e.key)) && inside.exists()).then_some(inside);
        details.push((group, Detail { key: e.key, group: GROUPS[group].0.to_owned(), icon: GROUPS[group].1, about, picture, parent, name, picture2 }));
    }
    // In the groups' order (the app lists groups in the order of their
    // first detail).
    details.sort_by_key(|(g, _)| *g);
    let found = details.iter().filter(|(_, d)| d.picture.as_ref().is_some_and(|p| p.exists())).count();
    // (The pages that would show "No photo yet": a picture asked, none there.)
    let missing: Vec<String> = details.iter().filter(|(_, d)| d.picture.as_ref().is_some_and(|p| !p.exists())).map(|(_, d)| format!("{:08x} {}", d.key, d.picture.as_ref().and_then(|p| p.file_name()).map_or(String::new(), |f| f.to_string_lossy().into_owned()))).collect();
    tracing::info!("shop phone: {} pages without their photo: {}", missing.len(), missing.join(", "));
    tracing::info!("shop phone: {} rows described, {found} with a picture in {}", details.len(), dir.display());
    menu::describe(details.into_iter().map(|(_, d)| d).collect());
    drive();
}

static PRICED: AtomicBool = AtomicBool::new(false);
static NEXT_MS: AtomicU64 = AtomicU64::new(0);

unsafe extern "system" {
    fn GetCurrentProcess() -> isize;
    fn ReadProcessMemory(process: isize, at: usize, to: *mut u8, len: usize, read: *mut usize) -> i32;
}

fn read(at: usize, len: usize) -> Option<Vec<u8>> {
    if at < 0x1_0000 || at >> 47 != 0 || len == 0 || len > 0x40_0000 {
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
    b.get(at..at + 8).map_or(0, |c| u64::from_le_bytes([c[0], c[1], c[2], c[3], c[4], c[5], c[6], c[7]]))
}

/// The cash price of item `key` in the cost table at `rows` (0x28-byte
/// rows sorted by key: +0x18 the records, +0x20 their count; a record is
/// 0x30 bytes: +0 cost key, +0x10 currency entries {currency, amount},
/// +0x18 their count; phone-mod\FINDINGS.md 2026-12-11 07:10): the cash
/// record the shop pays with (vehicles' COST_KEY) if there is one, else the
/// largest cash amount of any record.
fn price_in(rows: &[u8], key: u32) -> Option<u64> {
    let n = rows.len() / 0x28;
    let (mut lo, mut hi) = (0usize, n);
    while lo < hi {
        let mid = (lo + hi) / 2;
        let k = u32_at(rows, mid * 0x28);
        if k < key {
            lo = mid + 1;
        } else {
            hi = mid;
        }
    }
    if lo >= n || u32_at(rows, lo * 0x28) != key {
        return None;
    }
    let row = &rows[lo * 0x28..(lo + 1) * 0x28];
    let count = (u32_at(row, 0x20) & 0xffff) as usize;
    let records = read(u64_at(row, 0x18) as usize, count.min(16) * 0x30)?;
    let mut best: Option<u64> = None;
    for r in records.chunks_exact(0x30) {
        let entries = (u32_at(r, 0x18) & 0xffff) as usize;
        let Some(list) = read(u64_at(r, 0x10) as usize, entries.min(8) * 8) else { continue };
        let cash: u64 = list.chunks_exact(8).filter(|e| u32_at(e, 0) == CASH).map(|e| u64::from(u32_at(e, 4))).sum();
        if cash == 0 {
            continue;
        }
        if u32_at(r, 0) == crate::shop::COST_KEY {
            return Some(cash);
        }
        best = Some(best.map_or(cash, |b| b.max(cash)));
    }
    best
}

/// On the script thread (the shop's hook), every few seconds until done:
/// the catalogue's prices from the cost table (the title's, or the shop's
/// longer copy once it lent rows to items the title does not sell).
pub(crate) fn tick(image: usize, handler: usize) {
    if image == 0 {
        return;
    }
    static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    let now = START.get_or_init(std::time::Instant::now).elapsed().as_millis() as u64;
    crate::shopphonepage::tick();
    live_tick(image, handler, now);
    if PRICED.load(Ordering::Relaxed) {
        return;
    }
    if now < NEXT_MS.load(Ordering::Relaxed) {
        return;
    }
    NEXT_MS.store(now + 3000, Ordering::Relaxed);
    let Some(base) = read(image + Addr(0xabb_9aa8), 8).map(|b| u64_at(&b, 0) as usize).filter(|&b| b != 0) else { return };
    let Some(head) = read(base + 0x30, 0x10) else { return };
    let (table, count) = (u64_at(&head, 0) as usize, (u32_at(&head, 8) & 0xffff) as usize);
    let Some(rows) = read(table, count * 0x28) else { return };
    // A row the title does not sell is lent the Sultan's or the donor
    // house's cost when it is bought (shop.rs `lend_costs`): that price.
    let car = price_in(&rows, crate::shop::VEHICLE_DONOR);
    let house = price_in(&rows, crate::shop::HOUSE_DONOR);
    let mut prices = Vec::new();
    let (mut lent, mut none) = (0, 0);
    for e in menu::catalog() {
        if crate::shopvalet::vehicle_key(e.key).is_some() || crate::shoprooms::rides::is_ours(e.key) {
            continue;
        }
        if let Some(b) = crate::business::BUSINESSES.iter().find(|b| b.key == e.key) {
            prices.push((e.key, u64::from(b.price())));
            continue;
        }
        // The empire's operations cost their own price; their actions' prices
        // come with their live state.
        if crate::shopempire::is_ours(e.key) {
            if e.key & 0xf == 0 && e.key & 0xfff0 != 0xfff0 {
                if let Some(op) = crate::shopempire::OPS.get((e.key >> 4 & 0xfff) as usize) {
                    prices.push((e.key, op.price().max(0) as u64));
                }
            }
            continue;
        }
        // A home's "En faire ta résidence principale" row costs nothing and has no price
        // (run 824: it showed the Sultan's lent $5,400).
        if crate::shopstash::is_ours(e.key) {
            continue;
        }
        // The homes: their own price (shop.rs HOME_PRICES).
        if let Some(p) = crate::shop::home_price(e.key) {
            prices.push((e.key, u64::from(p)));
            continue;
        }
        // The yachts: the title sells neither; their own price (shopyacht.rs).
        if let Some(y) = crate::shoprooms::yacht::yacht_of(e.key) {
            prices.push((e.key, u64::from(y.price())));
            continue;
        }
        // The cruise ship likewise (shopcruise.rs).
        if crate::shoprooms::cruise::is_ship(e.key) {
            prices.push((e.key, u64::from(crate::shoprooms::cruise::price())));
            continue;
        }
        // The bodyguards: a tier's own fee, never the Sultan's lent price
        // (run 730: a full Doorman page read $5,400).
        if crate::shoprooms::guards::is_ours(e.key) {
            if let Some(fee) = crate::shoprooms::guards::fee_of(e.key) {
                prices.push((e.key, u64::from(fee)));
            }
            continue;
        }
        // The parking lot and its 50 more bays: their own prices.
        if let Some(p) = crate::shoprooms::lot::price_of(e.key) {
            prices.push((e.key, u64::from(p)));
            continue;
        }
        if crate::shoprooms::cruise::is_pack(e.key) || crate::shoprooms::cruise::is_dest(e.key) {
            continue;
        }
        // (A vehicle the title never sells: shopconfig's price, as charged.)
        let own = crate::shop::unsold_price(e.key).map(u64::from).or_else(|| price_in(&rows, e.key));
        // A house with no cash cost (its own takes none, or it is lent the
        // donor house's, which costs nothing: handoffmod.md section 5).
        let donor = if crate::shop::HOUSES.contains(&e.key) { Some(house.unwrap_or(0)) } else { car.map(|_| u64::from(crate::shopconfig::money(crate::shopconfig::K::UNSOLD_VEHICLE))) };
        match own.or(donor) {
            Some(p) => {
                lent += usize::from(own.is_none());
                prices.push((e.key, p));
            }
            None => none += 1,
        }
    }
    tracing::info!("shop phone: prices for {} rows ({lent} at the donor's price, {none} without one; cost table of {count})", prices.len());
    // The boats' own prices (the yachts are priced above the dearest).
    let boats: Vec<String> = menu::catalog().iter().filter(|e| class_of(&e.name) == 3).map(|e| format!("{}={}", e.name, price_in(&rows, e.key).map_or("none".to_owned(), |p| p.to_string()))).collect();
    tracing::info!("shop phone: boat prices (own cash cost): {}", boats.join(" "));
    // Each house's own cash price, or none (then the donor's: free).
    let houses: Vec<String> = crate::shop::HOUSES.iter().map(|k| format!("{k:08x}={}", price_in(&rows, *k).map_or("none".to_owned(), |p| p.to_string()))).collect();
    tracing::info!("shop phone: house prices (own cash cost): {}; donor house {:?}", houses.join(" "), house);
    if !prices.is_empty() {
        PRICED.store(true, Ordering::Relaxed);
    }
    menu::set_prices(prices);
}

// Test plan tokens only. No custom duration or repeat suffix for holds.
fn held_direction(step: &str) -> Option<&'static str> {
    match step {
        "holdright" => Some("RIGHT"),
        "holdleft" => Some("LEFT"),
        "holdup" => Some("UP"),
        "holddown" => Some("DOWN"),
        _ => None,
    }
}

#[test]
fn phone_drive_holds_only_explicit_directions() {
    assert_eq!(held_direction("holdright"), Some("RIGHT"));
    assert_eq!(held_direction("holddown"), Some("DOWN"));
    assert_eq!(held_direction("holdleft"), Some("LEFT"));
    assert_eq!(held_direction("holdup"), Some("UP"));
    for step in ["holdA", "holdy", "holdright*9", "holddown:2000", "RIGHT", "hold"] {
        assert_eq!(held_direction(step), None);
    }
}

/// `LARP_SHOP_PHONE_DRIVE=<steps>` (a test, with `LARP_INPUT_LIVE` and
/// `LARP_CAPTURE`): drives the phone with pad presses written to the live
/// input file, from a thread of its own, and asks for named frames.
/// holdright, holdleft, holdup and holddown hold one direction for 900 ms. Steps,
/// comma separated: `w<s>` wait until that long after the world began;
/// `open` the phone opened into My Vehicles (tried again until the
/// vehicle app's rows are built, at most six times); `Y`, `A`, `B`, `UP`,
/// `DOWN`, `LEFT`, `RIGHT` a press (`DOWN*9` nine); `find:<text>` DOWN
/// until the phone app's row holds the text; `shot:<name>` a frame saved
/// as `ph-<name>.png`; `wait:<s>`.
pub(crate) fn drive() {
    let Ok(plan) = std::env::var("LARP_SHOP_PHONE_DRIVE") else { return };
    let Some(live) = std::env::var_os("LARP_INPUT_LIVE").map(PathBuf::from) else {
        tracing::warn!("phone drive: LARP_INPUT_LIVE is not set; nothing driven");
        return;
    };
    let spawned = std::thread::Builder::new().name("phone drive".into()).spawn(move || {
        let sleep = |s: f32| std::thread::sleep(std::time::Duration::from_secs_f32(s));
        let press_for = |button: &str, ms: u16| {
            let tmp = live.with_extension("tmp");
            if std::fs::write(&tmp, format!("0s press {button} {ms}\n")).is_ok() {
                let _ = std::fs::rename(&tmp, &live);
            }
            // The script reads the file ten times a second. Allow two
            // polls beyond the hold before the next command.
            std::thread::sleep(std::time::Duration::from_millis(u64::from(ms) + 200));
        };
        let press = |button: &str| press_for(button, 150);
        let shot = |name: &str| {
            if let Some(dir) = std::env::var_os("LARP_CAPTURE") {
                let dir = PathBuf::from(dir);
                let tmp = dir.join("now.tmp");
                if std::fs::write(&tmp, format!("ph-{name}")).is_ok() {
                    let _ = std::fs::rename(&tmp, dir.join("now"));
                }
            }
            let (open, level, at) = menu::phone_app();
            tracing::info!("phone drive: shot ph-{name} (phone {:?}, vehicle app {}, phone app open {open} {level} at {at}) {}", menu::screen(), menu::phone(), crate::memscan::values());
            sleep(0.6);
        };
        for step in plan.split(',').map(str::trim).filter(|s| !s.is_empty()) {
            if let Some(s) = step.strip_prefix('w').and_then(|s| s.trim_end_matches('s').parse::<f32>().ok()) {
                loop {
                    match menu::world_ms() {
                        Some(ms) if ms as f32 >= s * 1000.0 => break,
                        _ => sleep(0.25),
                    }
                }
                continue;
            }
            if let Some(s) = step.strip_prefix("wait:").and_then(|s| s.parse::<f32>().ok()) {
                sleep(s);
                continue;
            }
            if let Some(name) = step.strip_prefix("shot:") {
                shot(name);
                continue;
            }
            if let Some(name) = step.strip_prefix("screen:") {
                // The phone's screen flat, as the title drew it (and the
                // shop's page as drawn, if one shows).
                menu::request_screen_dump(&format!("phs-{name}"));
                tracing::info!("phone drive: flat screen phs-{name} asked for ({:?})", menu::screen());
                sleep(1.5);
                continue;
            }
            // The home screen's selection, by difference scan
            // (memscan.rs): the cursor is on <slot> now.
            if let Some(slot) = step.strip_prefix("scan:").and_then(|s| s.parse::<usize>().ok()) {
                sleep(0.5);
                crate::memscan::step(slot);
                continue;
            }
            if let Some(slot) = step.strip_prefix("exact:").and_then(|s| s.parse::<usize>().ok()) {
                sleep(0.5);
                crate::memscan::exact(slot);
                continue;
            }
            if step == "scanend" {
                crate::memscan::end();
                continue;
            }
            if let Some(slot) = step.strip_prefix("scanpoke:").and_then(|s| s.parse::<usize>().ok()) {
                crate::memscan::poke(slot);
                sleep(0.5);
                continue;
            }
            // The native-argument recorder's gate (LARP_NATIVE_ARGS_GATE):
            // open and shut around the moves.
            if step == "gate+" || step == "gate-" {
                if let Some(gate) = std::env::var_os("LARP_NATIVE_ARGS_GATE") {
                    if step == "gate+" {
                        let _ = std::fs::write(&gate, b"open");
                    } else {
                        let _ = std::fs::remove_file(&gate);
                    }
                    tracing::info!("phone drive: native-argument gate {}", if step == "gate+" { "open" } else { "shut" });
                }
                continue;
            }
            if let Some(text) = step.strip_prefix("find:") {
                let text = text.to_lowercase();
                let mut found = false;
                for _ in 0..200 {
                    if menu::phone_app().2.to_lowercase().contains(&text) {
                        found = true;
                        break;
                    }
                    press("DOWN");
                    sleep(0.25);
                }
                tracing::info!("phone drive: find {text}: {}", if found { "there" } else { "NOT found" });
                continue;
            }
            // `vrow:<model>`: DOWN as many times as the model's row is from
            // the top of My Vehicles' last list (shop.rs logs the rows).
            if let Some(model) = step.strip_prefix("vrow:") {
                // (The rows carry the low half of the model's 64-bit key, run 655.)
                let at = crate::shop::phone_row_of(crate::shoprooms::mm3(&model.to_ascii_lowercase()) as u32);
                tracing::info!("phone drive: {model}'s row in My Vehicles: {at:?}");
                for _ in 0..at.unwrap_or(0) {
                    press("DOWN");
                    sleep(0.3);
                }
                continue;
            }
            if step == "home" {
                // The phone opened on its home screen (shopphonepage.rs).
                let mut home = false;
                for attempt in 1..=6 {
                    press("UP");
                    sleep(4.0);
                    if menu::screen() == menu::Screen::Home {
                        tracing::info!("phone drive: home screen (attempt {attempt})");
                        home = true;
                        break;
                    }
                    tracing::info!("phone drive: no home screen after attempt {attempt} ({:?}); backing out", menu::screen());
                    for _ in 0..3 {
                        press("B");
                        sleep(0.8);
                    }
                    sleep(2.0);
                }
                if !home {
                    tracing::warn!("phone drive: the phone's home screen did not come; the rest is driven blind");
                }
                continue;
            }
            if step == "reopen" {
                // Back to the home screen and into the vehicle app again,
                // until its list is built anew.
                let mut again = false;
                for attempt in 1..=4 {
                    let before = crate::shop::PHONE_ROWS.load(Ordering::Relaxed);
                    press("B");
                    sleep(2.0);
                    press("A");
                    sleep(3.5);
                    if crate::shop::PHONE_ROWS.load(Ordering::Relaxed) > before {
                        tracing::info!("phone drive: My Vehicles built again (attempt {attempt}, {} rows so far)", crate::shop::PHONE_ROWS.load(Ordering::Relaxed));
                        again = true;
                        break;
                    }
                }
                if !again {
                    tracing::warn!("phone drive: My Vehicles was not built again");
                }
                continue;
            }
            if step == "open" {
                let mut opened = false;
                for attempt in 1..=6 {
                    press("UP");
                    sleep(4.5);
                    press("RIGHT");
                    sleep(1.0);
                    press("A");
                    sleep(4.0);
                    if menu::phone() {
                        tracing::info!("phone drive: My Vehicles open (attempt {attempt})");
                        opened = true;
                        break;
                    }
                    tracing::info!("phone drive: My Vehicles not open after attempt {attempt}; backing out");
                    for _ in 0..3 {
                        press("B");
                        sleep(0.8);
                    }
                    sleep(2.0);
                }
                if !opened {
                    tracing::warn!("phone drive: the phone's vehicle app did not open; the rest is driven blind");
                }
                continue;
            }
            if let Some(button) = held_direction(step) {
                tracing::info!("phone drive: holding {button} for 900 ms");
                press_for(button, 900);
                sleep(0.6);
                continue;
            }
            let (button, times) = step.split_once('*').map_or((step, 1), |(b, n)| (b, n.parse().unwrap_or(1)));
            if !matches!(button, "Y" | "A" | "B" | "X" | "UP" | "DOWN" | "LEFT" | "RIGHT") {
                tracing::warn!("phone drive: step {step} not known; left out");
                continue;
            }
            for _ in 0..times {
                press(button);
                sleep(0.45);
            }
            sleep(0.6);
        }
        tracing::info!("phone drive: all steps done");
    });
    if let Err(e) = spawned {
        tracing::warn!("phone drive: no thread ({e})");
    }
}

const INVENTORY_ID_FROM_PED: Addr = Addr(0x3e8_a2d0);
const COUNT_WITH_ITEMID: Addr = Addr(0x3e8_a820);
static LIVE_NEXT_MS: AtomicU64 = AtomicU64::new(0);

/// The rows' live state for the phone app (owned, takings, the empire's
/// stock), on the script thread: twice a second while the phone's vehicle
/// app or the shop app shows, else every five seconds.
fn live_tick(image: usize, handler: usize, now: u64) {
    if now < LIVE_NEXT_MS.load(Ordering::Relaxed) || menu::catalog().is_empty() {
        return;
    }
    let busy = menu::phone() || menu::phone_app().0;
    LIVE_NEXT_MS.store(now + if busy { 500 } else { 5000 }, Ordering::Relaxed);
    if !crate::modsave::ready() {
        return;
    }
    let money = crate::shopmoney::money;
    // SAFETY: on the hook's script thread, inside a native call; the
    // natives are this image's and only read.
    let (inventory, view, businesses) = unsafe {
        let me = crate::shop::call(handler, &[]);
        if me[0] == 0 && me[1] == 0 {
            return;
        }
        let inventory = crate::shop::call(image + INVENTORY_ID_FROM_PED, &[me[0], me[1]])[0] as u32;
        if inventory & 0xffff_fff0 != 0xc000_0000 {
            return;
        }
        (inventory, crate::shopempire::phone_view(), crate::business::phone_view(image))
    };
    let mut live: Vec<(u32, menu::Live)> = Vec::new();
    let homes: Vec<u32> = crate::shopentry::WAYS.iter().filter(|w| crate::shopentry::is_home(w)).map(|w| w.key).collect();
    let mut owned = Vec::new();
    let mut valet_hidden = Vec::new();
    for e in menu::catalog() {
        if crate::shopvalet::vehicle_key(e.key).is_some() || crate::shoprooms::rides::is_ours(e.key) { continue; }
        if crate::shopempire::is_ours(e.key) || crate::business::is_business(e.key) || crate::shoppacks::is_ours(e.key) || crate::shoprooms::yacht::is_ours(e.key) || crate::ce_phone::is_ours(e.key) {
            continue;
        }
        // SAFETY: as above.
        let n = if e.key == crate::shopentry::BELVILLE {
            i64::from(crate::shopentry::owned(e.key))
        } else {
            unsafe { crate::shop::call(image + COUNT_WITH_ITEMID, &[u64::from(inventory), u64::from(e.key), 0])[0] as i64 }
        };
        if n <= 0 {
            if let Some(k) = crate::shopvalet::action_key(e.key) { valet_hidden.push(k); }
            continue;
        }
        owned.push(e.key);
        let l = if crate::shop::HOUSES.contains(&e.key) || e.key == crate::shopentry::BELVILLE {
            let what = if homes.contains(&e.key) { "home" } else { "garage" };
            let mut lines = vec![format!("Ceci est à toi.")];
            // SAFETY: as above.
            if let Some((spots, parked)) = garage_cached(now, e.key, || {
                if e.key == crate::shopentry::BELVILLE { None }
                else { unsafe { garage_info(image, inventory, e.key, homes.contains(&e.key)) } }
            }) {
                // (Two facts, two rows: run 1092 read "Garage spots  1, vehicles parked: 0".)
                lines.push(format!("Places de garage : {spots}."));
                lines.push(format!("Véhicules garés : {parked}."));
            }
            menu::Live { tag: Some("Possédé".into()), lines, button: Some("Possédé".into()), disabled: true, price: Some("Possédé".into()), ..Default::default() }
        } else {
            // (A yacht's text says how to have it brought: not twice, run 1091.)
            let mut lines = vec![if n > 1 { format!("Tu en possèdes {n}.") } else { "Tu en possèdes un.".to_owned() }];
            if let Some(k) = crate::shopvalet::action_key(e.key) {
                let mut action = crate::shopvalet::live(e.key);
                lines.append(&mut action.lines);
                live.push((k, action));
            }
            menu::Live {
                tag: Some(if n > 1 { format!("Possédé x{n}") } else { "Possédé".into() }),
                lines,
                button: Some("En acheter un autre".into()),
                ..Default::default()
            }
        };
        live.push((e.key, l));
    }
    menu::set_hidden_part("valet", valet_hidden);
    live.extend(crate::shoprooms::rides::live());
    for (key, owned, takings) in businesses.unwrap_or_default() {
        if owned {
            live.push((
                key,
                menu::Live {
                    tag: Some("Possédé".into()),
                    lines: vec![format!("Recettes en attente : {}.", money(i64::from(takings))), format!("Maintiens Y {} pour les récupérer.", crate::business::BUSINESSES.iter().find(|b| b.key == key).map_or("devant sa porte", crate::business::collect_where))]
                        .into_iter()
                        .chain(crate::business::upgrades::earns_line(key))
                        .collect(),
                    button: Some("Possédé".into()),
                    disabled: true,
                    price: Some("Possédé".into()),
                    ..Default::default()
                },
            ));
        }
    }
    if let Some(v) = view {
        let mut lines = vec![
            format!("Opérations possédées : {} sur {}.", v.owned, v.ops.len()),
            format!("Valeur du stock : {}.", money(v.value)),
            match &v.load {
                Some(what) => format!("Ton chargement : {what}."),
                None => "Ton chargement : rien.".to_owned(),
            },
            format!("On te doit : {}.", money(v.owed)),
            format!("Gagné jusqu'ici : {}.", money(v.earned)),
        ];
        if !v.gate_open {
            lines.push("S'ouvre quand tu possèdes une entreprise.".to_owned());
        }
        live.push((
            v.summary,
            menu::Live {
                lines,
                // Only a live action is a button (no dead "Nothing owed": the
                // line above says it).
                button: (v.owed > 0).then(|| format!("Récupérer {}", money(v.owed))),
                disabled: v.owed <= 0,
                price: Some(format!("{} sur {}", v.owned, v.ops.len())),
                ..Default::default()
            },
        ));
        for op in &v.ops {
            let mut l = menu::Live::default();
            if op.owned {
                l.tag = Some("Possédé".into());
                l.button = Some("Possédé".into());
                l.disabled = true;
                l.price = Some("Possédé".into());
                l.bars = vec![
                    ("Fournitures".into(), op.supplies, op.supply_cap, format!("{}/{}", op.supplies, op.supply_cap)),
                    ("Stock".into(), op.stock, op.cap, format!("{}/{}  {}", op.stock, op.cap, money(op.value))),
                ];
                let product = crate::shopempire::OPS.get((op.key >> 4 & 0xfff) as usize).map_or("units", |o| o.product);
                l.lines = vec![format!("Fabrique {} {product} par heure de jeu tant qu'il y a des fournitures.", (op.rate * 10.0).round() / 10.0)];
                l.lines.extend(crate::business::upgrades::op_line((op.key >> 4 & 0xfff) as usize));
            } else if !v.gate_open {
                l.button = Some("En vente pour les propriétaires d'entreprise".into());
                l.tag = Some("Verrouillé".into());
                l.disabled = true;
            }
            live.push((op.key, l));
            for (key, what, price, done) in &op.actions {
                // A live action is a button with its price; anything else a
                // line of state (label, value).
                let state = |v: &str| menu::Live { button: Some((*what).to_owned()), tag: Some(v.to_owned()), disabled: true, ..Default::default() };
                let a = match (op.owned, price, done) {
                    (false, _, _) => state("Après l'achat"),
                    (true, _, true) => state(if *what == "Fill supplies" { "Complet" } else { "Acheté" }),
                    (true, Some(p), false) => menu::Live { button: Some((*what).to_owned()), price: Some(money(*p)), ..Default::default() },
                    (true, None, false) => state("-"),
                };
                live.push((*key, a));
            }
        }
    }
    // The cash (a walk of every stack: every 3 s at most, and at once after
    // the shop's status line changed: a purchase ended).
    static MONEY_AT: AtomicU64 = AtomicU64::new(0);
    static MONEY: AtomicU64 = AtomicU64::new(u64::MAX);
    static STATUS_SEEN: AtomicU64 = AtomicU64::new(0);
    let status = menu::status_number();
    if now >= MONEY_AT.load(Ordering::Relaxed) || STATUS_SEEN.swap(status, Ordering::Relaxed) != status {
        MONEY_AT.store(now + 3000, Ordering::Relaxed);
        // SAFETY: as above.
        let (mine, payable) = unsafe { crate::shopmoney::phone_money(image, inventory) };
        if MONEY.swap(mine as u64, Ordering::Relaxed) != mine as u64 {
            tracing::info!("shop phone: money: the player's {} (the save's own stacks {})", money(mine), money(payable));
        }
    }
    // The homes' packs: buttons on owned homes' pages, hidden for the rest.
    let (packs, hidden) = crate::shoppacks::live();
    live.extend(packs);
    menu::set_hidden_part("packs", hidden);
    // The businesses' privacy switches, likewise.
    let (privacy, hidden) = crate::business::privacy_live();
    live.extend(privacy);
    menu::set_hidden_part("privacy", hidden);
    // JuiceMarket's rent and sale buttons, likewise.
    let (rent, hidden) = crate::homerent::live();
    live.extend(rent);
    menu::set_hidden_part("rent", hidden);
    // The yachts' crew rows, likewise.
    let (crew, hidden) = crate::shoprooms::yacht::live(&owned);
    live.extend(crew);
    menu::set_hidden_part("crew", hidden);
    // The cruise ship's row once owned (its button to go aboard or ashore)
    // and its packs' buttons, hidden while it is not owned.
    let (cruise, hidden) = crate::shoprooms::cruise::live();
    live.extend(cruise);
    menu::set_hidden_part("cruise", hidden);
    // The stash's main-home buttons, likewise.
    let (mains, hidden) = crate::shopstash::live();
    live.extend(mains);
    menu::set_hidden_part("stash", hidden);
    // The upgrades: buttons on owned businesses' and operations' pages.
    let (ups, hidden) = crate::business::upgrades::live();
    live.extend(ups);
    menu::set_hidden_part("upgrades", hidden);
    // The bodyguards' rows; dismiss rows of empty slots hidden.
    let (guards, hidden) = crate::shoprooms::guards::live();
    live.extend(guards);
    menu::set_hidden_part("guards", hidden);
    // The parking lot's rows; 50 more bays hidden until it is owned.
    let (lot, hidden) = crate::shoprooms::lot::live();
    live.extend(lot);
    menu::set_hidden_part("lot", hidden);
    // The bribes' price for the stars now and the look-away's time left.
    live.extend(crate::shoprooms::bribes::live());
    // Criminal Empire's pages and buttons; contracts not offered hidden.
    let (ce, hidden) = crate::ce_phone::live();
    live.extend(ce);
    menu::set_hidden_part("ce", hidden);
    let payable = MONEY.load(Ordering::Relaxed);
    menu::set_live(live, (payable != u64::MAX).then_some(payable as i64));
}

const GUID_FROM_ITEMID: Addr = Addr(0x3e8_a200);

/// An owned property's garage spots and the vehicles parked in them: its
/// item under the property collection (a mod home: the second one), its
/// holders, their garage items (garage_01/02/03: 1/2/3 spots), their
/// children. None if it is not found.
///
/// # Safety
/// On the hook's script thread, inside a native call.
pub(crate) unsafe fn garage_info(image: usize, inventory: u32, key: u32, home: bool) -> Option<(usize, usize)> {
    // SAFETY: by contract, throughout; the natives only read.
    unsafe {
        let parent = if home { crate::shop::second_collection(image, inventory)? } else { crate::shop::properties() };
        let mut p = [0u32; 16];
        p[..4].copy_from_slice(&parent);
        let mut out = [0u32; 64];
        let ok = crate::shop::call(image + GUID_FROM_ITEMID, &[u64::from(inventory), p.as_mut_ptr() as u64, u64::from(key), u64::from(crate::shop::SLOT_PROPERTY), out.as_mut_ptr() as u64]);
        if ok[0] & 0xff == 0 || out[0] != 0x8000_0000 {
            return None;
        }
        let property = [out[0], out[1], out[2], out[3]];
        let (mut spots, mut parked) = (0, 0);
        for holder in crate::shop::children(image, inventory, property) {
            for g in crate::shop::children(image, inventory, holder.guid) {
                if let Some(n) = crate::shop::player_bays(holder.slot, &g) {
                    spots += n;
                    parked += crate::shop::children(image, inventory, g.guid).len();
                }
            }
        }
        Some((spots, parked))
    }
}

/// `garage_info` read again at most every 5 s per property.
fn garage_cached(now: u64, key: u32, read: impl FnOnce() -> Option<(usize, usize)>) -> Option<(usize, usize)> {
    static CACHE: std::sync::Mutex<Vec<(u32, u64, Option<(usize, usize)>)>> = std::sync::Mutex::new(Vec::new());
    let mut cache = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(c) = cache.iter().find(|c| c.0 == key && now < c.1 + 5000) {
        return c.2;
    }
    let v = read();
    cache.retain(|c| c.0 != key);
    cache.push((key, now, v));
    v
}
