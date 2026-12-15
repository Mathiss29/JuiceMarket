//! Criminal Empire, V0.1 « Contrebandier » : la couche jeu (dossier de
//! conception, sections 8 et 10 ; décisions du 2026-12-15 : 1C, 2C, 3B, 4C,
//! 5A, 9B, 10A). Toute la règle est dans `crates/ce-logic` (testée sans le
//! jeu) ; ce fichier lit l'horloge, la position et l'état du joueur, appelle
//! la logique et joue ce qu'elle rend avec les briques de JuiceMarket :
//! - le temps : `shopclock` (l'horloge du jeu, s'arrête en pause) ;
//! - l'argent : `shopmoney` (dépôts et retraits de la caisse, une requête à
//!   la fois) ; la caisse elle-même est virtuelle ;
//! - l'état par sauvegarde : `modsave` (lignes `ce ...` ; l'étiquette `c` est
//!   déjà celle du bateau de croisière) ;
//! - les réglages : `shopconfig`, section `[criminal_empire]` ;
//! - les lignes « Maintenir Y » : `shopprompt` (ce_contracts.rs) ;
//! - les icônes : `shopmap` (ce_world.rs) ; l'appli : ce_phone.rs.
//!
//! Seules des fonctions du jeu déjà utilisées par le mod sont appelées (les
//! mêmes adresses que shopempire.rs et shopguards.rs) ; aucun PNJ, aucun
//! objet, aucun véhicule n'est créé.
//!
//! Tout tourne sur le crochet PLAYER_PED_ID du shop (`shop.rs`), seulement
//! avec `LARP_SHOP=1`, et seulement sur le build 1794606036
//! (`shopnames::build_check`). Une panique éteint Criminal Empire pour la
//! session, sans toucher au reste du mod.
//!
//! Commutateurs (environnement ; moments comme `shopgoto::moment` : secondes
//! après le premier appel du crochet, ou `w<s>` après le début du monde) :
//! - `LARP_CE=0` : Criminal Empire éteint (ni lignes, ni page, ni icône).
//! - `LARP_CE_LOG=<s>` : l'état résumé dans le journal du mod toutes les `<s>`
//!   secondes.
//! - `LARP_CE_TIME_SCALE=<f>` : remplace `ce_time_scale` du .ini (un test :
//!   60 fait passer une heure de jeu en 5 secondes réelles).
//! - `LARP_CE_ASK=<quoi>@<t>|...` : comme A sur cette ligne de l'appli.
//!   `<quoi>` : `accept:<n>` (contrat 1..6), `abandon`, `withdraw`,
//!   `withdraw_all`, `deposit`, `bribe`.
//! - `LARP_CE_GOTO=<où>@<t>|...` : le joueur est mis à `pickup` (le
//!   ramassage du contrat en cours), `dropoff` (sa livraison), `place:<n>`
//!   (lieu 1..6) ou `x,y,z[,h]`.

use crate::modaddr::Addr;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};

use ce_logic::{Config, Effect, State};
use larp_hle::settings::shop as menu;

use crate::shop::call;
use crate::shopconfig::{self as cfg, K};
use crate::shopmoney::Ask;
use crate::shopprompt::Source;

// ---------------------------------------------------------------------------
// Fonctions du jeu (adresses du build 1794606036 ; toutes déjà dans la table
// de modsig, groupes shop, empire, entry et guards).
// ---------------------------------------------------------------------------

const GET_ENTITY_COORDS: Addr = Addr(0x3c0_9d00);
const SET_ENTITY_COORDS: Addr = Addr(0x3c1_3760);
const SET_ENTITY_HEADING: Addr = Addr(0x3c1_3b80);
const REQUEST_COLLISION_AT_COORD: Addr = Addr(0x446_9e80);
const INVENTORY_ID_FROM_PED: Addr = Addr(0x3e8_a2d0);
pub(crate) const IN_ANY_VEHICLE: Addr = Addr(0x4bf_5e90);
/// Mort ou arrêté : les mêmes que shopempire.rs.
const DEAD_OR_DYING: Addr = Addr(0x4bd_0030);
const BEING_ARRESTED: Addr = Addr(0x3e8_bb00);
const PED_BEING_ARRESTED: Addr = Addr(0x44c_0500);
const PED_CUFFED: Addr = Addr(0x44c_05e0);
/// VI_RAISE_PLAYER_WANTED_LEVEL (ped 2 cases, niveau), GET_PLAYER_WANTED_LEVEL.
const RAISE_WANTED: Addr = Addr(0x3e9_1db0);
const GET_WANTED: Addr = Addr(0x3e8_85a0);
/// _IS_CUTSCENE_PLAYING (shopguards.rs `CUTSCENE`).
const CUTSCENE: Addr = Addr(0x4bf_56c0);

/// Les chiffres du .ini, dans la forme de ce-logic.
pub(crate) fn config() -> Config {
    let scale = std::env::var("LARP_CE_TIME_SCALE")
        .ok()
        .and_then(|v| v.parse::<f64>().ok())
        .filter(|v| *v > 0.0 && *v <= 10_000.0);
    Config {
        time_scale: scale.unwrap_or_else(|| cfg::get(K::CE_TIME_SCALE)),
        offers: cfg::int(K::CE_OFFERS).clamp(1, 6) as usize,
        unit_price: [
            K::CE_PRICE_ELECTRONICS,
            K::CE_PRICE_AUTO_PARTS,
            K::CE_PRICE_FAKES,
            K::CE_PRICE_ALCOHOL,
        ]
        .map(cfg::money),
        bonus_per_km: cfg::share(K::CE_BONUS_PER_KM),
        bonus_most: cfg::share(K::CE_BONUS_MOST),
        tier_pay: [
            1.0,
            cfg::share(K::CE_TIER1_PAY),
            cfg::share(K::CE_TIER2_PAY),
        ],
        tier_reliability: [
            cfg::int(K::CE_TIER1_RELIABILITY) as u32,
            cfg::int(K::CE_TIER2_RELIABILITY) as u32,
        ],
        deadline_base_hours: cfg::get(K::CE_DEADLINE_BASE),
        deadline_hours_per_km: cfg::get(K::CE_DEADLINE_PER_KM),
        min_km: cfg::get(K::CE_MIN_KM),
        heat_per_delivery: cfg::int(K::CE_HEAT_PER_DELIVERY) as u32,
        heat_per_tier: cfg::int(K::CE_HEAT_PER_TIER) as u32,
        heat_decay_per_day: cfg::int(K::CE_HEAT_DECAY) as u32,
        star_percent: cfg::int(K::CE_STAR_PERCENT) as u32,
        stars: cfg::int(K::CE_STARS) as u32,
        bribe_heat: cfg::int(K::CE_BRIBE_HEAT) as u32,
        bribe_price: cfg::money(K::CE_BRIBE_PRICE),
        reliability_start: cfg::int(K::CE_RELIABILITY_START) as u32,
        reliability_gain: cfg::int(K::CE_RELIABILITY_GAIN) as u32,
        reliability_loss: cfg::int(K::CE_RELIABILITY_LOSS) as u32,
    }
}

/// Le montant des boutons Déposer et Retirer.
pub(crate) fn cash_step() -> i64 {
    cfg::int(K::CE_CASH_STEP)
}

// ---------------------------------------------------------------------------
// L'état.
// ---------------------------------------------------------------------------

/// Une requête d'argent de la caisse en cours.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Money {
    /// Un retrait de la caisse vers l'argent du joueur.
    Withdraw(u32),
    /// Un dépôt de l'argent du joueur dans la caisse.
    Deposit(u32),
}

pub(crate) struct Ce {
    pub(crate) s: State,
    pub(crate) cfg: Config,
    /// Ticket de la requête d'argent en cours.
    pub(crate) job: Option<(u64, Money)>,
    /// Pourquoi rien ne peut démarrer maintenant (une mission, une
    /// cinématique), gardé jusqu'à ce moment (ms).
    pub(crate) busy: Option<(&'static str, u64)>,
    /// Le lieu où se tient le joueur (sa ligne), et après une action la
    /// ligne qui le dit, jusqu'à ce moment.
    pub(crate) at: Option<usize>,
    pub(crate) said: Option<(String, Instant)>,
    /// Une alerte loin de tout lieu (délai dépassé, cargaison perdue).
    pub(crate) alert: Option<(String, Instant)>,
    /// Le joueur était mort ou arrêté à la dernière lecture.
    down: bool,
    next_second_ms: u64,
    log_every: u64,
    next_log_ms: u64,
    asks: Vec<(String, u64, bool)>,
    gotos: Vec<(String, u64, bool)>,
}

/// `<quoi>@<moment>|...`.
fn timed(var: &str) -> Vec<(String, u64, bool)> {
    std::env::var(var)
        .ok()
        .map(|v| {
            v.split('|')
                .filter_map(|g| {
                    g.trim().rsplit_once('@').and_then(|(what, at)| {
                        Some((what.trim().to_owned(), crate::shopgoto::moment(at)?, false))
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}

/// Une graine pour un état neuf : l'heure réelle (une nouvelle partie n'a
/// pas besoin d'être rejouable avant sa première sauvegarde).
fn fresh_seed() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0x9e37_79b9_7f4a_7c15, |d| d.as_nanos() as u64)
}

impl Ce {
    fn new() -> Self {
        let cfg = config();
        Self {
            s: State::new(fresh_seed(), &cfg),
            cfg,
            job: None,
            busy: None,
            at: None,
            said: None,
            alert: None,
            down: false,
            next_second_ms: 0,
            log_every: std::env::var("LARP_CE_LOG")
                .ok()
                .and_then(|v| v.parse::<u64>().ok())
                .map_or(0, |s| s.max(1) * 1000),
            next_log_ms: 0,
            asks: timed("LARP_CE_ASK"),
            gotos: timed("LARP_CE_GOTO"),
        }
    }

    /// Pourquoi rien ne peut démarrer maintenant.
    pub(crate) fn busy_now(&self, now: u64) -> Option<&'static str> {
        self.busy.filter(|b| now < b.1).map(|b| b.0)
    }

    /// Joue les effets rendus par la logique ; la ligne dite au joueur.
    ///
    /// # Safety
    /// Comme `call` (des étoiles demandent le jeu).
    pub(crate) unsafe fn play(
        &mut self,
        image: usize,
        me: [u64; 2],
        text: Option<String>,
        fx: Vec<Effect>,
        alert: bool,
    ) {
        let mut said = text;
        for f in fx {
            match f {
                Effect::Say(t) => said = Some(t),
                Effect::Map => crate::shopmap::refresh(),
                Effect::Stars(level) => {
                    // SAFETY: par contrat ; la ped en deux cases et le niveau.
                    unsafe {
                        let before = call(image + GET_WANTED, &[me[0], me[1]])[0] as i32;
                        call(image + RAISE_WANTED, &[me[0], me[1], u64::from(level)]);
                        let after = call(image + GET_WANTED, &[me[0], me[1]])[0] as i32;
                        tracing::info!(
                            "criminal empire: wanted level {before} -> {after} after a delivery"
                        );
                    }
                }
            }
        }
        if let Some(t) = said {
            tracing::info!("criminal empire: {t}");
            menu::status(t.clone());
            let until = Instant::now() + Duration::from_secs(7);
            if alert {
                self.alert = Some((t, until))
            } else {
                self.said = Some((t, until))
            }
        }
    }
}

static STATE: Mutex<Option<Ce>> = Mutex::new(None);
static OFF: AtomicBool = AtomicBool::new(false);
static BUSY: AtomicBool = AtomicBool::new(false);
static NEXT_MS: AtomicU64 = AtomicU64::new(0);
static STARTED: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
/// Les lignes de l'appli demandées (clés), prises au prochain passage.
static ASKED: Mutex<Vec<u32>> = Mutex::new(Vec::new());

/// Millisecondes depuis le premier passage du crochet.
pub(crate) fn now_ms() -> u64 {
    STARTED.get_or_init(Instant::now).elapsed().as_millis() as u64
}

pub(crate) fn off_by_switch() -> bool {
    std::env::var("LARP_CE").as_deref() == Ok("0")
}

/// Avec l'état, s'il existe (sans attendre : l'appli ne bloque jamais).
pub(crate) fn with<R>(f: impl FnOnce(&Ce) -> R) -> Option<R> {
    let guard = STATE.try_lock().ok()?;
    guard.as_ref().map(f)
}

/// Allume Criminal Empire (avec le shop). Une fois, au départ du shop.
pub(crate) fn install() {
    if off_by_switch() {
        OFF.store(true, Ordering::Relaxed);
        tracing::info!("criminal empire: off (LARP_CE=0)");
        return;
    }
    let ce = Ce::new();
    tracing::info!(
        "criminal empire: on (V0.1): {} places, {} contracts offered, time scale {}, state per save (modsave, lines ce), {} asks, {} moves, log every {} s",
        crate::ce_world::PLACES.len(),
        ce.cfg.offers,
        ce.cfg.time_scale,
        ce.asks.len(),
        ce.gotos.len(),
        ce.log_every / 1000
    );
    *STATE.lock().unwrap_or_else(|x| x.into_inner()) = Some(ce);
}

/// Les lignes de l'état pour la sauvegarde écrite (modsave).
pub(crate) fn save_lines() -> Vec<String> {
    let guard = STATE.lock().unwrap_or_else(|x| x.into_inner());
    let Some(ce) = guard.as_ref() else {
        return Vec::new();
    };
    // Rien avant la première lecture de l'horloge : rien à garder.
    if ce.s.epoch < 0 {
        Vec::new()
    } else {
        ce.s.save_lines()
    }
}

/// L'état de la sauvegarde chargée (modsave) : seulement ce que ses lignes
/// disent ; aucune ligne, un état neuf.
pub(crate) fn restore(lines: &[String]) {
    let mut guard = STATE.lock().unwrap_or_else(|x| x.into_inner());
    let Some(ce) = guard.as_mut() else { return };
    let words: Vec<Vec<&str>> = crate::modsave::tagged(lines, "ce").collect();
    ce.cfg = config();
    ce.s = State::restore(&words, &ce.cfg, crate::ce_world::PLACES.len(), fresh_seed());
    // Une requête d'argent d'avant le chargement : son résultat ne compte plus.
    ce.job = None;
    ce.at = None;
    ce.said = None;
    ce.alert = None;
    ce.down = false;
    tracing::info!(
        "criminal empire: state restored ({} lines): {}",
        words.len(),
        ce.s.summary()
    );
    drop(guard);
    crate::shopmap::refresh();
}

/// Les icônes voulues sur la carte (shopmap).
pub(crate) fn wanted_blips() -> Vec<crate::shopmap::Marker> {
    if !crate::modsave::ready() {
        return Vec::new();
    }
    with(|ce| crate::ce_world::markers(ce.s.active)).unwrap_or_default()
}

/// L'appli a demandé la ligne `key` (A sur un bouton).
pub(crate) fn ask(key: u32) {
    ASKED.lock().unwrap_or_else(|e| e.into_inner()).push(key);
}

/// À chaque appel du crochet du shop (un fil de script, dans un appel de
/// fonction du jeu), shop allumé. Les paniques sont rattrapées.
pub(crate) fn tick(image: usize, handler: usize) {
    if OFF.load(Ordering::Relaxed) || image == 0 || handler == 0 {
        return;
    }
    let now = STARTED.get_or_init(Instant::now).elapsed().as_millis() as u64;
    if now < NEXT_MS.load(Ordering::Relaxed) || BUSY.swap(true, Ordering::Acquire) {
        return;
    }
    let result = std::panic::catch_unwind(|| {
        static CHECKED: AtomicBool = AtomicBool::new(false);
        if !CHECKED.swap(true, Ordering::Relaxed) {
            if let Err(e) = crate::shopnames::build_check(image) {
                tracing::warn!(
                    "criminal empire: off: this title build is not the one it is made for ({e})"
                );
                OFF.store(true, Ordering::Relaxed);
                return false;
            }
        }
        let mut guard = STATE.lock().unwrap_or_else(|e| e.into_inner());
        let Some(ce) = guard.as_mut() else {
            return false;
        };
        // SAFETY: sur le fil de script du crochet, dans un appel de fonction
        // du jeu ; les fonctions sont celles de ce build (vérifié).
        unsafe { step(image, handler, ce, now) };
        ce.job.is_some()
    });
    match result {
        Ok(fast) => NEXT_MS.store(now + if fast { 5 } else { 150 }, Ordering::Relaxed),
        Err(_) => {
            OFF.store(true, Ordering::Relaxed);
            crate::shopprompt::offer(Source::CriminalEmpire, None);
            tracing::error!(
                "criminal empire: a panic in its tick; Criminal Empire is off for this session"
            );
        }
    }
    BUSY.store(false, Ordering::Release);
}

fn place(v: [f32; 3]) -> [u64; 2] {
    [
        u64::from(v[0].to_bits()) | u64::from(v[1].to_bits()) << 32,
        u64::from(v[2].to_bits()),
    ]
}

/// Met le joueur à `to`, tourné vers `to[3]` (comme shopempire.rs).
///
/// # Safety
/// Comme `call`.
unsafe fn put(image: usize, me: [u64; 2], to: [f32; 4]) {
    let p = place([to[0], to[1], to[2]]);
    // SAFETY: par contrat ; SET_ENTITY_COORDS et ses neuf cases.
    unsafe {
        call(image + REQUEST_COLLISION_AT_COORD, &[p[0], p[1]]);
        call(
            image + SET_ENTITY_COORDS,
            &[me[0], me[1], p[0], p[1], 0, 0, 0, 0, 0],
        );
        call(
            image + SET_ENTITY_HEADING,
            &[me[0], me[1], u64::from(to[3].to_bits())],
        );
    }
}

/// `pickup`, `dropoff`, `place:<n>` ou `x,y,z[,h]`.
fn goto_place(ce: &Ce, what: &str) -> Option<[f32; 4]> {
    let at = |i: usize| {
        crate::ce_world::PLACES
            .get(i)
            .map(|p| [p.at[0], p.at[1], p.at[2], 0.0])
    };
    match what {
        "pickup" => return ce.s.active.and_then(|a| at(a.contract.from)),
        "dropoff" => return ce.s.active.and_then(|a| at(a.contract.to)),
        _ => {}
    }
    if let Some(n) = what.strip_prefix("place:") {
        return at(n.parse::<usize>().ok()?.checked_sub(1)?);
    }
    let v: Vec<f32> = what
        .split(',')
        .filter_map(|t| t.trim().parse().ok())
        .collect();
    (v.len() >= 3).then(|| [v[0], v[1], v[2], v.get(3).copied().unwrap_or(0.0)])
}

/// # Safety
/// Comme `call`, sur le fil du crochet.
unsafe fn step(image: usize, handler: usize, ce: &mut Ce, now: u64) {
    // SAFETY: par contrat, partout.
    unsafe {
        let me = call(handler, &[]);
        let me = [me[0], me[1]];
        if me == [0, 0] || !crate::modsave::ready() {
            crate::shopprompt::offer(Source::CriminalEmpire, None);
            return;
        }
        let inventory = call(image + INVENTORY_ID_FROM_PED, &[me[0], me[1]])[0] as u32;
        if inventory != 0xc000_0003 && inventory != 0xc000_0002 {
            // Pas encore l'inventaire du joueur (0xc0000001 au départ).
            crate::shopprompt::offer(Source::CriminalEmpire, None);
            return;
        }
        let r = call(image + GET_ENTITY_COORDS, &[me[0], me[1], 1]);
        let pos = [
            f32::from_bits(r[0] as u32),
            f32::from_bits((r[0] >> 32) as u32),
            f32::from_bits(r[1] as u32),
        ];

        // Une requête d'argent terminée.
        if let Some((ticket, what)) = ce.job {
            if let Some(o) = crate::shopmoney::take(ticket) {
                ce.job = None;
                let text = match what {
                    Money::Withdraw(asked) => ce.s.withdrawn(asked, o.paid_in()),
                    Money::Deposit(amount) => {
                        if o.charged() || o.charged_some() {
                            let taken = -o.delta();
                            if taken != i64::from(amount) {
                                tracing::warn!(
                                    "criminal empire: a deposit of {amount} took {taken}"
                                );
                            }
                            ce.s.deposited(taken)
                        } else {
                            format!("Dépôt refusé : {}. Rien n'a été pris.", o.why())
                        }
                    }
                };
                ce.play(image, me, Some(text), Vec::new(), false);
            }
        }

        // Les commutateurs de test.
        let due: Vec<String> = ce
            .gotos
            .iter_mut()
            .filter(|g| !g.2 && crate::shopgoto::due(g.1, now))
            .map(|g| {
                g.2 = true;
                g.0.clone()
            })
            .collect();
        for what in due {
            match goto_place(ce, &what) {
                Some(to) => {
                    put(image, me, to);
                    tracing::info!(
                        "criminal empire test: moved to {what} ({:.2}, {:.2}, {:.2})",
                        to[0],
                        to[1],
                        to[2]
                    );
                }
                None => tracing::warn!("criminal empire test: no place {what:?}"),
            }
        }
        let due: Vec<String> = ce
            .asks
            .iter_mut()
            .filter(|a| !a.2 && crate::shopgoto::due(a.1, now))
            .map(|a| {
                a.2 = true;
                a.0.clone()
            })
            .collect();
        for what in due {
            match crate::ce_phone::ask_key(&what) {
                Some(k) => {
                    tracing::info!(
                        "criminal empire test: asks for {what} ({k:#x}) as the app would"
                    );
                    ask(k);
                }
                None => tracing::warn!("criminal empire test: no row {what:?}"),
            }
        }

        // Une fois par seconde : l'horloge, une mission, la mort ou l'arrestation.
        if now >= ce.next_second_ms {
            ce.next_second_ms = now + 1000;
            let epoch = crate::shopclock::epoch(image);
            let fx = ce.s.clock(&ce.cfg, epoch, &crate::ce_world::PLACES);
            if !fx.is_empty() {
                ce.play(image, me, None, fx, true);
            }
            // Une mission de l'histoire ou une cinématique (comme les gardes,
            // shopguards.rs `away_now`) : rien ne démarre.
            if call(image + CUTSCENE, &[])[0] & 0xff != 0 {
                ce.busy = Some(("une cinématique est en cours", now + 15_000));
            }
            if crate::shophud::title_objective_shows(image) {
                if ce.busy_now(now).is_none() {
                    tracing::info!(
                        "criminal empire: the title shows an objective of its own: a mission; no contract starts"
                    );
                }
                ce.busy = Some(("une mission de l'histoire est en cours", now + 90_000));
            }
            let dead = call(image + DEAD_OR_DYING, &[me[0], me[1], 1])[0] & 0xff != 0;
            let arrested = call(image + BEING_ARRESTED, &[me[0], me[1], 1])[0] & 0xff != 0
                || call(image + PED_BEING_ARRESTED, &[me[0], me[1]])[0] & 0xff != 0
                || call(image + PED_CUFFED, &[me[0], me[1]])[0] & 0xff != 0;
            let down = dead || arrested;
            if down && !ce.down {
                if let Some((text, fx)) = ce.s.lose_cargo(&ce.cfg, dead) {
                    ce.play(image, me, Some(text), fx, true);
                }
            }
            ce.down = down;
            if ce.log_every > 0 && now >= ce.next_log_ms {
                ce.next_log_ms = now + ce.log_every;
                tracing::info!("criminal empire: {}", ce.s.summary());
            }
        }

        // Les lignes demandées par l'appli.
        let asked = std::mem::take(&mut *ASKED.lock().unwrap_or_else(|x| x.into_inner()));
        for k in asked {
            crate::ce_phone::act(image, inventory, me, ce, k, now);
        }

        // La ligne au lieu où se tient le joueur.
        crate::ce_contracts::prompt(image, me, pos, ce, now);
    }
}

/// Une requête d'argent pour la caisse : partie, ou pourquoi pas.
///
/// # Safety
/// Comme `call`.
pub(crate) unsafe fn start_money(
    image: usize,
    inventory: u32,
    ce: &mut Ce,
    what: Money,
) -> Result<(), String> {
    if ce.job.is_some() {
        return Err(
            "Un autre mouvement de la caisse est en cours. Réessaie dans un instant.".into(),
        );
    }
    let ask = match what {
        Money::Withdraw(n) => Ask::Income(n),
        Money::Deposit(n) => Ask::Charge(n),
    };
    // SAFETY: par contrat.
    let ticket =
        unsafe { crate::shopmoney::start(image, inventory, ask, "Criminal Empire's cash box") }?;
    ce.job = Some((ticket, what));
    Ok(())
}
