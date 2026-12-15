//! Criminal Empire dans l'appli : une case « Criminal Empire » (la septième
//! de l'accueil) avec trois pages, Rapport, Affaires et Caisse (dossier,
//! section 10). Les contrats proposés et les mouvements de la caisse sont
//! des boutons de leur page, comme les fournitures d'une opération de
//! l'empire (shopphone.rs `parent`).
//!
//! Les lignes du menu de la DLL ont des clés 0xce5e_00xx : aucune n'est un
//! objet du jeu (shopphone.rs ne les compte pas dans l'inventaire).

use juicemarket_logic::money;
use larp_hle::settings::shop as menu;

use ce_logic::{LEVELS, PARTNERS, units};

use crate::ce_main::{Ce, Money};
use crate::ce_world::PLACES;

const BASE: u32 = 0xce5e_0000;
const MASK: u32 = 0xffff_ff00;
pub(crate) const REPORT: u32 = BASE | 0x01;
pub(crate) const DEALS: u32 = BASE | 0x02;
pub(crate) const CASH: u32 = BASE | 0x03;
/// Les contrats proposés 1 à 6 : `OFFER + n`.
const OFFER: u32 = BASE | 0x10;
const OFFERS_MOST: u32 = 6;
const ABANDON: u32 = BASE | 0x20;
const WITHDRAW: u32 = BASE | 0x30;
const WITHDRAW_ALL: u32 = BASE | 0x31;
const DEPOSIT: u32 = BASE | 0x32;
const BRIBE: u32 = BASE | 0x33;

/// Le groupe de l'appli (et le nom de la case de l'accueil).
pub(crate) const GROUP: &str = "Criminal Empire";

pub(crate) fn is_ours(key: u32) -> bool {
    key & MASK == BASE
}

fn offer_index(key: u32) -> Option<usize> {
    (OFFER..OFFER + OFFERS_MOST)
        .contains(&key)
        .then(|| (key - OFFER) as usize)
}

/// Les lignes du catalogue (menu de la DLL et appli), dans l'ordre de l'appli.
pub(crate) fn rows() -> Vec<menu::Entry> {
    if crate::ce_main::off_by_switch() {
        return Vec::new();
    }
    let mut v = vec![
        menu::Entry {
            key: REPORT,
            name: "Criminal Empire : Rapport".into(),
        },
        menu::Entry {
            key: DEALS,
            name: "Criminal Empire : Affaires".into(),
        },
    ];
    v.extend((0..OFFERS_MOST).map(|n| menu::Entry {
        key: OFFER + n,
        name: format!("  Accepter le contrat {}", n + 1),
    }));
    v.push(menu::Entry {
        key: ABANDON,
        name: "  Abandonner le contrat".into(),
    });
    v.push(menu::Entry {
        key: CASH,
        name: "Criminal Empire : Caisse".into(),
    });
    v.extend([
        menu::Entry {
            key: WITHDRAW,
            name: "  Retirer de la caisse".into(),
        },
        menu::Entry {
            key: WITHDRAW_ALL,
            name: "  Tout retirer".into(),
        },
        menu::Entry {
            key: DEPOSIT,
            name: "  Déposer dans la caisse".into(),
        },
        menu::Entry {
            key: BRIBE,
            name: "  Payer un contact".into(),
        },
    ]);
    v
}

/// Ce que l'appli montre d'une ligne : sa page parente, son nom, son texte.
pub(crate) fn detail(key: u32) -> Option<(Option<u32>, String, String)> {
    if !is_ours(key) {
        return None;
    }
    let step = money(crate::ce_main::cash_step());
    Some(match key {
        REPORT => (None, "Rapport".into(), "Ce qui s'est passé : les vingt derniers faits, du plus récent au plus ancien, ta chaleur et ta fiabilité.".into()),
        DEALS => (
            None,
            "Affaires".into(),
            "Des contrats de livraison. Accepte-en un : le ramassage apparaît sur la carte. Maintiens Y sur place pour charger, puis livre avant la fin du délai. La prime va dans la caisse. Si tu meurs ou te fais arrêter avec la cargaison, elle est perdue.".into(),
        ),
        CASH => (None, "Caisse".into(), "L'argent de l'organisation, à part de ton argent : les primes y arrivent. Retire-le vers ton compte quand tu veux, ou garde-le pour payer un contact.".into()),
        ABANDON => (Some(DEALS), "Abandonner".into(), "Le contrat compte comme raté : ta fiabilité baisse.".into()),
        WITHDRAW => (Some(CASH), "Retirer".into(), format!("Retire {step} de la caisse vers ton argent.")),
        WITHDRAW_ALL => (Some(CASH), "Tout retirer".into(), "Retire toute la caisse vers ton argent. Ce que ton compte ne peut pas recevoir reste dans la caisse.".into()),
        DEPOSIT => (Some(CASH), "Déposer".into(), format!("Dépose {step} de ton argent dans la caisse.")),
        BRIBE => (Some(CASH), "Payer un contact".into(), "Un contact dans la police fait baisser ta chaleur. Payé depuis la caisse ; plus la chaleur est haute, plus il coûte.".into()),
        k => match offer_index(k) {
            Some(n) => (Some(DEALS), format!("Contrat {}", n + 1), String::new()),
            None => return None,
        },
    })
}

/// `what` des commutateurs de test (`LARP_CE_ASK`) : sa clé.
pub(crate) fn ask_key(what: &str) -> Option<u32> {
    if let Some(n) = what.strip_prefix("accept:") {
        let n = n.parse::<u32>().ok()?.checked_sub(1)?;
        return (n < OFFERS_MOST).then_some(OFFER + n);
    }
    Some(match what {
        "abandon" => ABANDON,
        "withdraw" => WITHDRAW,
        "withdraw_all" => WITHDRAW_ALL,
        "deposit" => DEPOSIT,
        "bribe" => BRIBE,
        _ => return None,
    })
}

/// « 8 cartons d'électronique, Southside → Port Gellhorn (6,1 km) ».
fn route(c: &ce_logic::Contract) -> String {
    let (from, to) = (
        &PLACES[c.from.min(PLACES.len() - 1)],
        &PLACES[c.to.min(PLACES.len() - 1)],
    );
    format!(
        "{}, de {} à {} ({:.1} km)",
        units(c.good, c.units),
        from.name,
        to.name,
        ce_logic::km(from.at, to.at)
    )
    .replace('.', ",")
}

/// Le dernier état donné à l'appli : redonné tel quel quand l'état est
/// occupé (le crochet le tient), pour que rien ne clignote.
static LAST: std::sync::Mutex<Option<(Vec<(u32, menu::Live)>, Vec<u32>)>> =
    std::sync::Mutex::new(None);

/// L'état des lignes pour l'appli, et les clés à cacher (contrats non
/// proposés, abandon sans contrat).
pub(crate) fn live() -> (Vec<(u32, menu::Live)>, Vec<u32>) {
    if crate::ce_main::off_by_switch() {
        return (Vec::new(), Vec::new());
    }
    let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
    match make_live() {
        Some(now) => {
            *last = Some(now.clone());
            now
        }
        // Avant le premier état : tout caché sauf les trois pages.
        None => last.clone().unwrap_or_else(|| {
            (
                Vec::new(),
                (0..OFFERS_MOST)
                    .map(|n| OFFER + n)
                    .chain([ABANDON])
                    .collect(),
            )
        }),
    }
}

/// L'état des lignes, ou rien si l'état est occupé.
fn make_live() -> Option<(Vec<(u32, menu::Live)>, Vec<u32>)> {
    let mut live = Vec::new();
    let mut hidden = Vec::new();
    let ready = crate::modsave::ready();
    let Some(()) = crate::ce_main::with(|ce| {
        let s = &ce.s;
        let busy = ce.job.is_some();
        let level = LEVELS[s.level()].0;
        let heat = s.heat_points();
        // Rapport.
        let mut lines = vec![
            format!("Chaleur : {heat} sur 100 ({level})."),
            format!("Livrés : {}.", s.delivered),
            format!("Ratés : {}.", s.failed),
        ];
        lines.extend(
            s.journal
                .iter()
                .rev()
                .map(|e| format!("{} — {}", s.when(e.at), e.text)),
        );
        if s.journal.is_empty() {
            lines.push("Rien encore. Accepte un contrat dans Affaires.".into());
        }
        let bars = vec![("Chaleur".into(), heat, 100, format!("{heat} {level}"))]
            .into_iter()
            .chain((0..PARTNERS.len()).map(|p| {
                (
                    format!("Fiabilité {}", PARTNERS[p].name),
                    s.reliability[p],
                    100,
                    format!("{}", s.reliability[p]),
                )
            }))
            .collect();
        live.push((
            REPORT,
            menu::Live {
                lines,
                bars,
                price: Some(level.to_owned()),
                disabled: true,
                ..Default::default()
            },
        ));
        // Affaires.
        let mut lines = Vec::new();
        match s.active {
            Some(a) => lines.push(format!(
                "En cours ({}) : {}. Prime {}. {} restantes. {}",
                PARTNERS[a.contract.partner].name,
                route(&a.contract),
                money(i64::from(a.contract.pay)),
                s.left(a.deadline),
                if a.loaded {
                    "Cargaison chargée : va à la livraison."
                } else {
                    "Va au ramassage."
                }
            )),
            None => lines.push("Aucun contrat en cours.".into()),
        }
        for (n, c) in s.offers.iter().enumerate() {
            let tier = if c.tier > 0 {
                format!(", palier {}", c.tier)
            } else {
                String::new()
            };
            lines.push(format!(
                "Contrat {} ({}{tier}) : {}, {} h de jeu, {}.",
                n + 1,
                PARTNERS[c.partner].name,
                route(c),
                c.hours,
                money(i64::from(c.pay))
            ));
        }
        if let Some(why) = ce.busy_now(crate::ce_main::now_ms()) {
            lines.push(format!("Pas de nouveau contrat maintenant : {why}."));
        }
        let tag = s
            .active
            .map(|a| if a.loaded { "Chargé" } else { "En cours" }.to_owned());
        live.push((
            DEALS,
            menu::Live {
                lines,
                tag,
                price: Some(format!("{} proposés", s.offers.len())),
                disabled: true,
                ..Default::default()
            },
        ));
        for n in 0..OFFERS_MOST {
            let key = OFFER + n;
            match s.offers.get(n as usize) {
                Some(c) if ready && s.active.is_none() => live.push((
                    key,
                    menu::Live {
                        button: Some(format!("Accepter le contrat {}", n + 1)),
                        price: Some(money(i64::from(c.pay))),
                        ..Default::default()
                    },
                )),
                Some(_) if ready => live.push((
                    key,
                    menu::Live {
                        button: Some(format!("Contrat {}", n + 1)),
                        tag: Some("Un contrat à la fois".into()),
                        disabled: true,
                        ..Default::default()
                    },
                )),
                _ => hidden.push(key),
            }
        }
        if s.active.is_some() && ready {
            live.push((
                ABANDON,
                menu::Live {
                    button: Some("Abandonner le contrat en cours".into()),
                    price: Some("Gratuit".into()),
                    ..Default::default()
                },
            ));
        } else {
            hidden.push(ABANDON);
        }
        // Caisse.
        let lines = vec![
            format!("Gagné jusqu'ici : {}.", money(s.earned)),
            format!("Payer un contact retire {} de chaleur.", ce.cfg.bribe_heat),
        ];
        live.push((
            CASH,
            menu::Live {
                lines,
                price: Some(money(s.cash)),
                disabled: true,
                ..Default::default()
            },
        ));
        let step = crate::ce_main::cash_step();
        let off = |button: String, why: &str| menu::Live {
            button: Some(button),
            tag: Some(why.into()),
            disabled: true,
            ..Default::default()
        };
        let wait = "Un instant";
        live.push((
            WITHDRAW,
            match () {
                _ if busy || !ready => off(format!("Retirer {}", money(step)), wait),
                _ if s.cash <= 0 => off(format!("Retirer {}", money(step)), "Caisse vide"),
                _ => menu::Live {
                    button: Some(format!("Retirer {}", money(step.min(s.cash)))),
                    price: Some("Gratuit".into()),
                    ..Default::default()
                },
            },
        ));
        live.push((
            WITHDRAW_ALL,
            match () {
                _ if busy || !ready => off("Tout retirer".into(), wait),
                _ if s.cash <= 0 => off("Tout retirer".into(), "Caisse vide"),
                _ => menu::Live {
                    button: Some(format!("Tout retirer ({})", money(s.cash))),
                    price: Some("Gratuit".into()),
                    ..Default::default()
                },
            },
        ));
        live.push((
            DEPOSIT,
            if busy || !ready {
                off(format!("Déposer {}", money(step)), wait)
            } else {
                menu::Live {
                    button: Some(format!("Déposer {}", money(step))),
                    price: Some(money(step)),
                    ..Default::default()
                }
            },
        ));
        let price = s.bribe_price(&ce.cfg);
        live.push((
            BRIBE,
            match () {
                _ if busy || !ready => off("Payer un contact".into(), wait),
                _ if heat == 0 => off("Payer un contact".into(), "Chaleur à zéro"),
                _ if s.cash < price => off(
                    format!("Payer un contact ({})", money(price)),
                    "Caisse insuffisante",
                ),
                _ => menu::Live {
                    button: Some(format!("Payer un contact ({})", money(price))),
                    price: Some(money(price)),
                    ..Default::default()
                },
            },
        ));
    }) else {
        return None;
    };
    Some((live, hidden))
}

/// Une ligne demandée (A sur un bouton, ou un test).
///
/// # Safety
/// Comme `call`, sur le fil du crochet.
pub(crate) unsafe fn act(
    image: usize,
    inventory: u32,
    me: [u64; 2],
    ce: &mut Ce,
    key: u32,
    now: u64,
) {
    let busy = ce.busy_now(now);
    let result: Result<(String, Vec<ce_logic::Effect>), String> = match key {
        ABANDON => ce.s.abandon(&ce.cfg),
        BRIBE if ce.job.is_some() => {
            Err("Un mouvement de la caisse est en cours. Réessaie dans un instant.".into())
        }
        BRIBE => ce.s.bribe(&ce.cfg).map(|t| (t, Vec::new())),
        WITHDRAW | WITHDRAW_ALL => {
            let want = if key == WITHDRAW {
                crate::ce_main::cash_step()
            } else {
                i64::MAX
            };
            match ce.s.withdraw_amount(want) {
                // SAFETY: par contrat.
                Ok(n) => {
                    unsafe { crate::ce_main::start_money(image, inventory, ce, Money::Withdraw(n)) }
                        .map(|()| {
                            (
                                format!("Retrait de {} en cours.", money(i64::from(n))),
                                Vec::new(),
                            )
                        })
                }
                Err(why) => Err(why),
            }
        }
        DEPOSIT => {
            let n = crate::ce_main::cash_step().clamp(0, i64::from(u32::MAX - 1)) as u32;
            // SAFETY: par contrat.
            unsafe { crate::ce_main::start_money(image, inventory, ce, Money::Deposit(n)) }.map(
                |()| {
                    (
                        format!("Dépôt de {} en cours.", money(i64::from(n))),
                        Vec::new(),
                    )
                },
            )
        }
        REPORT | DEALS | CASH => Ok((ce.s.summary(), Vec::new())),
        k => match offer_index(k) {
            Some(n) => ce.s.accept(&ce.cfg, n, busy, &PLACES),
            None => return,
        },
    };
    // SAFETY: par contrat.
    unsafe {
        match result {
            Ok((text, fx)) => ce.play(image, me, Some(text), fx, true),
            Err(why) => ce.play(image, me, Some(why), Vec::new(), true),
        }
    }
}
