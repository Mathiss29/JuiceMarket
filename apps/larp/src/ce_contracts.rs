//! Criminal Empire, les contrats sur place : la ligne « Maintenir Y » au
//! ramassage et à la livraison du contrat en cours (shopprompt, comme les
//! lignes de l'empire de la drogue), et les alertes loin de tout lieu.
//!
//! La cargaison est virtuelle (dossier, section 10) : rien n'entre dans le
//! sac du jeu ; ce-logic la garde, et la perd si le joueur meurt ou est
//! arrêté (ce_main.rs).

use std::time::Instant;

use ce_logic::units;
use juicemarket_logic::money;

use crate::ce_main::{Ce, IN_ANY_VEHICLE};
use crate::ce_world::PLACES;
use crate::shop::call;
use crate::shopprompt::Source;

/// À quelle distance à plat (m) un lieu est atteint, et la hauteur au plus
/// (les mêmes que l'empire de la drogue).
const NEAR: f32 = 3.0;
const NEAR_Z: f32 = 4.0;
/// La distance donnée à une alerte : n'importe quelle vraie ligne proche
/// passe devant elle.
const ALERT_DISTANCE: f32 = 50.0;

/// La ligne là où se tient le joueur, et ce que fait un Y maintenu.
///
/// # Safety
/// Comme `call`, sur le fil du crochet.
pub(crate) unsafe fn prompt(image: usize, me: [u64; 2], pos: [f32; 3], ce: &mut Ce, now: u64) {
    // SAFETY: par contrat, partout.
    unsafe {
        // L'appui d'abord : il appartient à la ligne qui s'affichait.
        let mut pressed = crate::shopprompt::pressed(Source::CriminalEmpire);
        let flat = |p: [f32; 3]| ((pos[0] - p[0]).powi(2) + (pos[1] - p[1]).powi(2)).sqrt();
        let near = |i: usize| {
            PLACES
                .get(i)
                .is_some_and(|p| flat(p.at) < NEAR && (pos[2] - p.at[2]).abs() < NEAR_Z)
        };
        let in_vehicle = call(image + IN_ANY_VEHICLE, &[me[0], me[1], 0, 0, 0])[0] & 0xff != 0;
        // Le seul lieu qui compte : celui du contrat en cours, à son étape.
        let spot = ce
            .s
            .active
            .map(|a| {
                if a.loaded {
                    a.contract.to
                } else {
                    a.contract.from
                }
            })
            .filter(|&i| !in_vehicle && larp_hle::settings::shop::world_ms().is_some() && near(i));
        if spot != ce.at {
            if let Some(i) = spot {
                tracing::info!("criminal empire: at {}", PLACES[i].name);
            }
            ce.at = spot;
            // Un Y maintenu avant ce lieu ne compte pas ici.
            pressed = false;
        }
        let Some(i) = spot else {
            // Loin de tout lieu : une alerte récente, ou le résultat d'une
            // livraison (le lieu ne compte plus une fois livré), sinon rien.
            let fresh = |x: &Option<(String, Instant)>| {
                x.as_ref()
                    .filter(|a| Instant::now() < a.1)
                    .map(|a| (ALERT_DISTANCE, a.0.clone()))
            };
            let alert = fresh(&ce.alert).or_else(|| fresh(&ce.said));
            crate::shopprompt::offer(Source::CriminalEmpire, alert);
            return;
        };
        let dist = flat(PLACES[i].at);
        if let Some((line, until)) = &ce.said {
            if Instant::now() < *until {
                crate::shopprompt::offer(Source::CriminalEmpire, Some((dist, line.clone())));
                return;
            }
        }
        let Some(a) = ce.s.active else { return };
        let c = a.contract;
        let busy = ce.busy_now(now);
        let line = match (a.loaded, busy) {
            (false, Some(why)) => format!("Ramassage impossible : {why}."),
            // (« Ramasser la cargaison » : les mots de l'invite du jeu, les
            // chiffres sur la ligne d'objectif, juicemarket_logic::prompt_words.)
            (false, None) => format!(
                "Hold Y   Ramasser la cargaison ({}, {} restantes)",
                units(c.good, c.units),
                ce.s.left(a.deadline)
            ),
            (true, _) => format!(
                "Hold Y   Livrer la cargaison ({}, {})",
                units(c.good, c.units),
                money(i64::from(c.pay))
            ),
        };
        let actionable = line.starts_with("Hold Y");
        crate::shopprompt::offer(Source::CriminalEmpire, Some((dist, line)));
        if !pressed || !actionable {
            return;
        }
        let result = if a.loaded {
            ce.s.deliver(&ce.cfg)
        } else {
            ce.s.pickup(busy, &PLACES)
        };
        match result {
            Ok((text, fx)) => ce.play(image, me, Some(text), fx, false),
            Err(why) => ce.play(image, me, Some(why), Vec::new(), false),
        }
    }
}
