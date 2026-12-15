//! Criminal Empire, le monde : les lieux des contrats et leurs icônes sur la
//! carte du jeu (décision 5A).
//!
//! Aucun nouveau lieu mesuré (dossier, section 10) : les six points des
//! acheteurs de l'empire de la drogue (shopempire.rs `SELL_POINTS`, les
//! icônes « Criminal Front » du jeu et deux points de la carte de
//! CptnTrainer), où le « Maintenir Y » de l'empire est déjà prouvé en jeu. Les
//! coordonnées sont lues dans `SELL_POINTS` : un point corrigé là l'est ici.
//! L'empire n'y propose une ligne que si le joueur porte de la drogue.

use ce_logic::Place;

use crate::shopempire::SELL_POINTS;
use crate::shopmap::{Marker, Status, Want};

/// Les lieux des contrats, dans l'ordre de `SELL_POINTS`.
pub(crate) const PLACES: [Place; 6] = [
    Place {
        name: "Southside",
        at: SELL_POINTS[0].spot,
    },
    Place {
        name: "Little Haiti",
        at: SELL_POINTS[1].spot,
    },
    Place {
        name: "Port Gellhorn",
        at: SELL_POINTS[2].spot,
    },
    Place {
        name: "Ambrosia",
        at: SELL_POINTS[3].spot,
    },
    Place {
        name: "Leonida Keys",
        at: SELL_POINTS[4].spot,
    },
    Place {
        name: "le Pawn Stash",
        at: SELL_POINTS[5].spot,
    },
];

/// Le sprite et l'étiquette des acheteurs de l'empire (shopempire.rs
/// `SELL_SPRITE`, `FRONT_LABEL` : l'icône « Criminal Front » du jeu, run 91).
const SPRITE: u32 = 0x2e52_cd0f;
const LABEL: u32 = 0x42cc_fd62;
/// Les clés des icônes : « CE » et le lieu (aucune ligne du menu n'en a).
const BLIP_KEY: u32 = 0xce5e_f000;

/// L'icône du contrat en cours : le ramassage tant que la cargaison n'est
/// pas chargée, puis la livraison. Aucune sans contrat.
pub(crate) fn markers(active: Option<ce_logic::Active>) -> Vec<Marker> {
    let Some(a) = active else { return Vec::new() };
    let (i, what) = if a.loaded {
        (a.contract.to, "livraison")
    } else {
        (a.contract.from, "ramassage")
    };
    let Some(p) = PLACES.get(i) else {
        return Vec::new();
    };
    let pin = Want {
        key: BLIP_KEY | i as u32,
        at: p.at,
        sprite: SPRITE,
        label: LABEL,
    };
    vec![Marker::new(
        pin,
        &format!("Contrat : {what} ({})", p.name),
        Status::Destination,
    )]
}
