//! Criminal Empire, V0.1 « Contrebandier » : toute la règle du jeu, sans le
//! jeu (dossier de conception, sections 4.4, 4.7, 4.8 et 10). Rien ici
//! n'appelle le jeu : la couche `apps/larp/src/ce_*.rs` lit l'horloge, la
//! position et l'état du joueur, appelle ces fonctions et joue ce qu'elles
//! rendent (une ligne à l'écran, des étoiles, les icônes à refaire).
//!
//! Ce que contient la V0.1 :
//! - des contrats de livraison (3 proposés à la fois : un contrat accepté
//!   est remplacé ; tous renouvelés chaque jour de jeu), un seul en cours à la fois, avec un délai en heures de jeu ;
//! - une cargaison virtuelle (jamais dans le sac du jeu), perdue si le
//!   joueur meurt ou est arrêté ;
//! - la chaleur policière globale (0 à 100), qui monte à chaque livraison,
//!   baisse avec le temps et augmente la chance d'étoiles à la livraison ;
//!   « Payer un contact » la fait baisser ;
//! - la fiabilité auprès de deux partenaires (un fournisseur, un acheteur) :
//!   à 30 et à 60, des contrats mieux payés apparaissent ;
//! - la caisse de l'organisation (décision 3B) : les primes y arrivent ; le
//!   joueur dépose et retire à la main vers son argent ;
//! - le journal des 20 derniers faits.
//!
//! Le temps (décision 4C) : l'horloge du jeu, multipliée par
//! `Config::time_scale`. Un « tour » par heure de jeu simulée : la chaleur
//! baisse, les délais sont vérifiés ; à chaque nouveau jour, les contrats
//! proposés sont renouvelés.
//!
//! Le hasard est déterministe : une graine par sauvegarde, gardée avec
//! l'état, pour pouvoir rejouer un bug.

use juicemarket_logic::money;

/// Une heure et un jour de jeu, en secondes d'horloge.
pub const HOUR: i64 = 3_600;
pub const DAY: i64 = 86_400;
/// Le journal garde ce nombre de faits.
pub const JOURNAL_MOST: usize = 20;
/// La chaleur est comptée en millièmes de point (0 à 100 000).
const HEAT_UNIT: u32 = 1_000;
const HEAT_MOST: u32 = 100 * HEAT_UNIT;
/// Au plus ce nombre de tours rattrapés d'un coup (un saut d'horloge de
/// plusieurs semaines ne fait pas tourner la boucle des milliers de fois).
const HOURS_MOST: i64 = 24 * 30;

/// Les chiffres réglables (section `[criminal_empire]` de juicemarket.ini ;
/// la couche jeu les remplit, `Default` donne ceux du fichier par défaut).
#[derive(Clone, Debug, PartialEq)]
pub struct Config {
    /// Multiplicateur de l'horloge de la simulation (1 = l'horloge du jeu).
    pub time_scale: f64,
    /// Nombre de contrats proposés à la fois.
    pub offers: usize,
    /// Prix d'une unité de chaque marchandise, dans l'ordre de [`GOODS`].
    pub unit_price: [u32; 4],
    /// Bonus par km entre le ramassage et la livraison (part), et son maximum.
    pub bonus_per_km: f64,
    pub bonus_most: f64,
    /// Multiplicateur de la prime selon le palier du contrat (0, 1, 2).
    pub tier_pay: [f64; 3],
    /// Fiabilité qui débloque les paliers 1 et 2.
    pub tier_reliability: [u32; 2],
    /// Délai : une base en heures de jeu, plus tant d'heures par km.
    pub deadline_base_hours: f64,
    pub deadline_hours_per_km: f64,
    /// Distance minimale entre ramassage et livraison (km).
    pub min_km: f64,
    /// Chaleur gagnée par livraison (points), plus tant par palier.
    pub heat_per_delivery: u32,
    pub heat_per_tier: u32,
    /// Chaleur perdue par jour de jeu (points).
    pub heat_decay_per_day: u32,
    /// Chance (pour cent) d'étoiles à une livraison quand tout est calme ;
    /// multipliée par le niveau de chaleur (Surveillance x2, Enquête x3...).
    pub star_percent: u32,
    /// Le niveau de recherche donné.
    pub stars: u32,
    /// « Payer un contact » : la chaleur retirée et le prix par niveau.
    pub bribe_heat: u32,
    pub bribe_price: u32,
    /// Fiabilité de départ, gagnée par contrat livré à temps, perdue par
    /// contrat raté.
    pub reliability_start: u32,
    pub reliability_gain: u32,
    pub reliability_loss: u32,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            time_scale: 1.0,
            offers: 3,
            unit_price: [450, 300, 350, 200],
            bonus_per_km: 0.10,
            bonus_most: 1.0,
            tier_pay: [1.0, 1.25, 1.5],
            tier_reliability: [30, 60],
            deadline_base_hours: 3.0,
            deadline_hours_per_km: 1.0,
            min_km: 1.0,
            heat_per_delivery: 8,
            heat_per_tier: 2,
            heat_decay_per_day: 5,
            star_percent: 10,
            stars: 1,
            bribe_heat: 20,
            bribe_price: 10_000,
            reliability_start: 10,
            reliability_gain: 6,
            reliability_loss: 12,
        }
    }
}

/// Une marchandise fictive (décision 9B) : son nom et celui d'une unité.
pub struct Good {
    pub name: &'static str,
    pub one: &'static str,
    pub many: &'static str,
}

pub const GOODS: [Good; 4] = [
    Good {
        name: "électronique tombée du camion",
        one: "carton d'électronique",
        many: "cartons d'électronique",
    },
    Good {
        name: "pièces auto",
        one: "caisse de pièces auto",
        many: "caisses de pièces auto",
    },
    Good {
        name: "contrefaçons de luxe",
        one: "sac de contrefaçons",
        many: "sacs de contrefaçons",
    },
    Good {
        name: "alcool hors taxe",
        one: "caisse d'alcool",
        many: "caisses d'alcool",
    },
];

/// Un partenaire : celui qui propose les contrats et note la fiabilité.
pub struct Partner {
    pub name: &'static str,
    pub role: &'static str,
}

pub const PARTNERS: [Partner; 2] = [
    Partner {
        name: "Rico",
        role: "fournisseur",
    },
    Partner {
        name: "Mme Lenoir",
        role: "acheteuse",
    },
];

/// Un lieu de ramassage ou de livraison (la couche jeu donne la liste :
/// des points déjà mesurés dans JuiceMarket).
#[derive(Clone, Copy, Debug)]
pub struct Place {
    pub name: &'static str,
    pub at: [f32; 3],
}

/// `n` unités de la marchandise `good` : « 1 caisse d'alcool », « 8 cartons d'électronique ».
pub fn units(good: usize, n: u32) -> String {
    let g = &GOODS[good.min(GOODS.len() - 1)];
    if n == 1 {
        format!("1 {}", g.one)
    } else {
        format!("{n} {}", g.many)
    }
}

/// Distance à plat en km.
pub fn km(a: [f32; 3], b: [f32; 3]) -> f64 {
    (f64::from(a[0] - b[0]).powi(2) + f64::from(a[1] - b[1]).powi(2)).sqrt() / 1000.0
}

/// Un contrat de livraison.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Contract {
    pub id: u32,
    /// Index dans [`PARTNERS`].
    pub partner: usize,
    /// Index dans [`GOODS`].
    pub good: usize,
    pub units: u32,
    /// Index des lieux de ramassage et de livraison.
    pub from: usize,
    pub to: usize,
    /// Délai en heures de jeu (simulées) à partir de l'acceptation.
    pub hours: u32,
    pub pay: u32,
    /// Palier 0, 1 ou 2 (débloqués par la fiabilité).
    pub tier: u8,
}

/// Le contrat en cours.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Active {
    pub contract: Contract,
    /// L'heure simulée limite (secondes).
    pub deadline: i64,
    /// La cargaison a été ramassée.
    pub loaded: bool,
}

/// Un fait du journal : quand (secondes simulées) et quoi.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub at: i64,
    pub text: String,
}

/// Ce que la couche jeu doit faire après un appel.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Effect {
    /// Une ligne courte pour le joueur (écran et appli).
    Say(String),
    /// Donner ce niveau de recherche.
    Stars(u32),
    /// Les icônes de la carte ont changé.
    Map,
}

/// Les niveaux de chaleur (section 4.8). En V0.1 seul l'effet sur les
/// étoiles existe ; les enquêtes, descentes et fermetures viennent en V0.5.
pub const LEVELS: [(&str, u32); 5] = [
    ("Calme", 0),
    ("Surveillance", 25),
    ("Enquête", 50),
    ("Intervention", 75),
    ("Fermeture", 90),
];

/// Le niveau (0 à 4) d'une chaleur en points.
pub fn level_of(points: u32) -> usize {
    LEVELS.iter().rposition(|l| points >= l.1).unwrap_or(0)
}

/// Tout l'état de Criminal Empire gardé par sauvegarde.
#[derive(Clone, Debug, PartialEq)]
pub struct State {
    /// Le générateur (xorshift64*).
    pub seed: u64,
    /// L'heure simulée (secondes ; égale à l'horloge du jeu au départ).
    pub sim: i64,
    /// L'horloge du jeu au dernier passage (-1 : jamais lue).
    pub epoch: i64,
    /// L'heure simulée du premier passage (le « jour 1 » du journal).
    pub start: i64,
    /// Le jour simulé des contrats proposés (-1 : aucun encore).
    pub day: i64,
    pub offers: Vec<Contract>,
    pub active: Option<Active>,
    /// Millièmes de point, 0 à 100 000.
    pub heat: u32,
    /// Fiabilité auprès de chaque partenaire, 0 à 100.
    pub reliability: [u32; 2],
    /// La caisse de l'organisation (virtuelle).
    pub cash: i64,
    /// Les faits, du plus ancien au plus récent.
    pub journal: Vec<Entry>,
    pub next_id: u32,
    pub delivered: u32,
    pub failed: u32,
    pub earned: i64,
    // Pas gardé :
    /// Les fractions de seconde simulée pas encore comptées.
    pub carry: f64,
}

impl State {
    pub fn new(seed: u64, cfg: &Config) -> Self {
        let r = cfg.reliability_start.min(100);
        Self {
            seed: seed | 1,
            sim: 0,
            epoch: -1,
            start: 0,
            day: -1,
            offers: Vec::new(),
            active: None,
            heat: 0,
            reliability: [r, r],
            cash: 0,
            journal: Vec::new(),
            next_id: 1,
            delivered: 0,
            failed: 0,
            earned: 0,
            carry: 0.0,
        }
    }

    /// Un nombre au hasard (xorshift64*).
    fn next(&mut self) -> u64 {
        let mut x = self.seed;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.seed = x;
        x.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }

    /// Un nombre de 0 à `n - 1`.
    fn below(&mut self, n: u64) -> u64 {
        if n == 0 { 0 } else { (self.next() >> 11) % n }
    }

    /// La chaleur en points (0 à 100).
    pub fn heat_points(&self) -> u32 {
        self.heat / HEAT_UNIT
    }

    pub fn level(&self) -> usize {
        level_of(self.heat_points())
    }

    /// Le palier débloqué auprès du partenaire `p`.
    pub fn tier(&self, cfg: &Config, p: usize) -> u8 {
        let r = self.reliability[p.min(1)];
        if r >= cfg.tier_reliability[1] {
            2
        } else if r >= cfg.tier_reliability[0] {
            1
        } else {
            0
        }
    }

    /// Le moment simulé `at` pour le joueur : « jour 2, 14h05 ».
    pub fn when(&self, at: i64) -> String {
        let day = (at.div_euclid(DAY) - self.start.div_euclid(DAY)).max(0) + 1;
        let s = at.rem_euclid(DAY);
        format!("jour {day}, {}h{:02}", s / HOUR, s % HOUR / 60)
    }

    /// Le temps simulé restant avant `deadline` : « 2 h 15 », « 40 min ».
    pub fn left(&self, deadline: i64) -> String {
        let m = ((deadline - self.sim).max(0) + 59) / 60;
        if m >= 60 {
            format!("{} h {:02}", m / 60, m % 60)
        } else {
            format!("{m} min")
        }
    }

    /// Ajoute un fait au journal (20 au plus ; sans `#`, que le fichier
    /// d'état prend pour un commentaire, ni retour à la ligne).
    pub fn note(&mut self, text: impl Into<String>) {
        let text: String = text.into().replace('#', "n°").replace(['\n', '\r'], " ");
        self.journal.push(Entry { at: self.sim, text });
        if self.journal.len() > JOURNAL_MOST {
            let extra = self.journal.len() - JOURNAL_MOST;
            self.journal.drain(..extra);
        }
    }

    /// Un nouveau contrat pour le partenaire `partner`, ou aucun s'il n'y a
    /// pas deux lieux assez éloignés.
    fn make_offer(&mut self, cfg: &Config, places: &[Place], partner: usize) -> Option<Contract> {
        let n = places.len();
        if n < 2 {
            return None;
        }
        let from = self.below(n as u64) as usize;
        let far: Vec<usize> = (0..n)
            .filter(|&j| j != from && km(places[from].at, places[j].at) >= cfg.min_km)
            .collect();
        let to = if far.is_empty() {
            (0..n).find(|&j| j != from)?
        } else {
            far[self.below(far.len() as u64) as usize]
        };
        let unlocked = self.tier(cfg, partner);
        let tier = self.below(u64::from(unlocked) + 1) as u8;
        let good = self.below(GOODS.len() as u64) as usize;
        let units = 4 + self.below(9) as u32 + 4 * u32::from(tier);
        let d = km(places[from].at, places[to].at);
        let bonus = (d * cfg.bonus_per_km).min(cfg.bonus_most).max(0.0);
        let raw = f64::from(units)
            * f64::from(cfg.unit_price[good])
            * (1.0 + bonus)
            * cfg.tier_pay[usize::from(tier)];
        let pay = ((raw / 50.0).round() * 50.0).clamp(0.0, f64::from(u32::MAX - 1)) as u32;
        let hours = (cfg.deadline_base_hours + d * cfg.deadline_hours_per_km).ceil() as i64
            - i64::from(tier);
        let hours = hours.clamp(2, 72) as u32;
        let id = self.next_id;
        self.next_id = self.next_id.wrapping_add(1).max(1);
        Some(Contract {
            id,
            partner,
            good,
            units,
            from,
            to,
            hours,
            pay,
            tier,
        })
    }

    /// Les contrats proposés, refaits (un jour nouveau).
    fn renew(&mut self, cfg: &Config, places: &[Place]) {
        self.offers.clear();
        for k in 0..cfg.offers.min(6) {
            if let Some(c) = self.make_offer(cfg, places, k % PARTNERS.len()) {
                self.offers.push(c);
            }
        }
        self.day = self.sim.div_euclid(DAY);
    }

    /// L'horloge du jeu est à `epoch` : le temps simulé avance (multiplié),
    /// un tour par heure simulée passée (chaleur, délais), et les contrats
    /// sont renouvelés à chaque nouveau jour simulé. Une horloge qui recule
    /// (une autre partie, l'heure changée) repart de là sans rien compter.
    pub fn clock(&mut self, cfg: &Config, epoch: i64, places: &[Place]) -> Vec<Effect> {
        let mut fx = Vec::new();
        if self.epoch < 0 {
            // Le premier passage : la simulation part de l'heure du jeu.
            self.epoch = epoch;
            if self.sim == 0 {
                self.sim = epoch;
                self.start = epoch;
            }
        }
        if epoch < self.epoch {
            self.epoch = epoch;
            return fx;
        }
        let real = (epoch - self.epoch) as f64 * cfg.time_scale.max(0.0) + self.carry;
        self.epoch = epoch;
        let whole = real.floor();
        self.carry = real - whole;
        let before = self.sim;
        self.sim = self.sim.saturating_add(whole as i64);
        let hours = (self.sim.div_euclid(HOUR) - before.div_euclid(HOUR)).clamp(0, HOURS_MOST);
        let level = self.level();
        // La chaleur : la baisse d'un jour, répartie sur ses 24 heures.
        let per_hour = cfg.heat_decay_per_day.saturating_mul(HEAT_UNIT) / 24;
        self.heat = self
            .heat
            .saturating_sub(per_hour.saturating_mul(hours as u32));
        if self.level() < level {
            let text = format!("La chaleur redescend : {}.", LEVELS[self.level()].0);
            self.note(text);
        }
        // Le délai du contrat en cours.
        if let Some(a) = self.active.filter(|a| self.sim > a.deadline) {
            self.active = None;
            let text = format!(
                "Délai dépassé : le contrat de {} ({}) est raté.",
                PARTNERS[a.contract.partner].name,
                units(a.contract.good, a.contract.units)
            );
            self.fail(cfg, a.contract.partner, &text);
            fx.push(Effect::Say(text));
            fx.push(Effect::Map);
        }
        // Un nouveau jour : de nouveaux contrats.
        if self.day < 0 || self.sim.div_euclid(DAY) > self.day {
            let first = self.day < 0;
            self.renew(cfg, places);
            if !first {
                self.note(format!(
                    "Nouveaux contrats : {} proposés.",
                    self.offers.len()
                ));
            }
        }
        fx
    }

    /// Un contrat raté : la fiabilité baisse, le journal le note.
    fn fail(&mut self, cfg: &Config, partner: usize, text: &str) {
        let p = partner.min(1);
        let before = self.tier(cfg, p);
        self.reliability[p] = self.reliability[p].saturating_sub(cfg.reliability_loss);
        self.failed += 1;
        self.note(format!(
            "{text} Fiabilité auprès de {} : {}.",
            PARTNERS[p].name, self.reliability[p]
        ));
        if self.tier(cfg, p) < before {
            self.note(format!(
                "{} ne te propose plus ses meilleurs contrats.",
                PARTNERS[p].name
            ));
        }
    }

    /// Accepter le contrat proposé `i`. `busy` : la raison qui l'empêche
    /// (une mission de l'histoire, une cinématique).
    pub fn accept(
        &mut self,
        cfg: &Config,
        i: usize,
        busy: Option<&str>,
        places: &[Place],
    ) -> Result<(String, Vec<Effect>), String> {
        if let Some(why) = busy {
            return Err(format!(
                "Pas maintenant : {why}. Les contrats attendent la fin."
            ));
        }
        if let Some(a) = &self.active {
            return Err(format!(
                "Tu as déjà un contrat en cours ({}). Livre-le ou abandonne-le d'abord.",
                units(a.contract.good, a.contract.units)
            ));
        }
        let Some(&c) = self.offers.get(i) else {
            return Err("Ce contrat n'est plus proposé.".into());
        };
        let (Some(from), Some(to)) = (places.get(c.from), places.get(c.to)) else {
            return Err("Ce contrat vise un lieu inconnu.".into());
        };
        self.offers.remove(i);
        // Toujours le même nombre de contrats proposés : un nouveau prend la place.
        if let Some(n) = self.make_offer(cfg, places, c.partner) {
            self.offers.insert(i, n);
        }
        self.active = Some(Active {
            contract: c,
            deadline: self.sim + i64::from(c.hours) * HOUR,
            loaded: false,
        });
        let text = format!(
            "Contrat accepté : {} de {} à {}, {} h de jeu, {}. Le ramassage est marqué sur la carte.",
            units(c.good, c.units),
            from.name,
            to.name,
            c.hours,
            money(i64::from(c.pay))
        );
        self.note(format!(
            "Contrat accepté ({}) : {} de {} à {}, prime {}.",
            PARTNERS[c.partner].name,
            units(c.good, c.units),
            from.name,
            to.name,
            money(i64::from(c.pay))
        ));
        Ok((text, vec![Effect::Map]))
    }

    /// Abandonner le contrat en cours : il compte comme raté.
    pub fn abandon(&mut self, cfg: &Config) -> Result<(String, Vec<Effect>), String> {
        let Some(a) = self.active.take() else {
            return Err("Aucun contrat en cours.".into());
        };
        let text = format!(
            "Contrat abandonné ({}).",
            units(a.contract.good, a.contract.units)
        );
        self.fail(cfg, a.contract.partner, &text);
        Ok((text, vec![Effect::Map]))
    }

    /// Ramasser la cargaison au lieu de ramassage du contrat en cours.
    pub fn pickup(
        &mut self,
        busy: Option<&str>,
        places: &[Place],
    ) -> Result<(String, Vec<Effect>), String> {
        if let Some(why) = busy {
            return Err(format!("Pas maintenant : {why}."));
        }
        let Some(a) = self.active.as_mut() else {
            return Err("Aucun contrat en cours.".into());
        };
        if a.loaded {
            return Err("La cargaison est déjà chargée.".into());
        }
        a.loaded = true;
        let (c, deadline) = (a.contract, a.deadline);
        let to = places.get(c.to).map_or("?", |p| p.name);
        let left = self.left(deadline);
        let text = format!(
            "Cargaison chargée : {}. Livre-la à {} ({} restantes).",
            units(c.good, c.units),
            to,
            left
        );
        self.note(format!("Cargaison ramassée : {}.", units(c.good, c.units)));
        Ok((text, vec![Effect::Map]))
    }

    /// Livrer au lieu de livraison : la prime va dans la caisse, la
    /// fiabilité et la chaleur montent, et parfois la police arrive.
    pub fn deliver(&mut self, cfg: &Config) -> Result<(String, Vec<Effect>), String> {
        let Some(a) = self.active else {
            return Err("Aucun contrat en cours.".into());
        };
        if !a.loaded {
            return Err("Ramasse d'abord la cargaison.".into());
        }
        self.active = None;
        let c = a.contract;
        let p = c.partner.min(1);
        let mut fx = vec![Effect::Map];
        self.cash = self.cash.saturating_add(i64::from(c.pay));
        self.earned = self.earned.saturating_add(i64::from(c.pay));
        self.delivered += 1;
        let tier_before = self.tier(cfg, p);
        self.reliability[p] = (self.reliability[p] + cfg.reliability_gain).min(100);
        // Les étoiles : la chance du calme, multipliée par le niveau d'avant
        // la livraison.
        let level = self.level();
        let chance = cfg.star_percent.saturating_mul(level as u32 + 1).min(100);
        let roll = self.below(100) as u32;
        let stars = roll < chance && cfg.stars > 0;
        let gain = cfg
            .heat_per_delivery
            .saturating_add(cfg.heat_per_tier.saturating_mul(u32::from(c.tier)));
        self.heat = self
            .heat
            .saturating_add(gain.saturating_mul(HEAT_UNIT))
            .min(HEAT_MOST);
        self.note(format!(
            "Livré à temps : {}. Prime de {} dans la caisse. Fiabilité auprès de {} : {}.",
            units(c.good, c.units),
            money(i64::from(c.pay)),
            PARTNERS[p].name,
            self.reliability[p]
        ));
        let mut text = format!(
            "Livré : {} dans la caisse de l'organisation.",
            money(i64::from(c.pay))
        );
        if self.level() > level {
            let l = LEVELS[self.level()].0;
            self.note(format!("La chaleur monte : {l}."));
            text.push_str(&format!(" Chaleur : {l}."));
        }
        if self.tier(cfg, p) > tier_before {
            self.note(format!(
                "{} te fait confiance : de meilleurs contrats arrivent.",
                PARTNERS[p].name
            ));
            text.push_str(&format!(" {} te fait confiance.", PARTNERS[p].name));
        }
        if stars {
            self.note("Quelqu'un a parlé : la police te cherche.");
            text.push_str(" Quelqu'un a parlé : la police arrive.");
            fx.push(Effect::Stars(cfg.stars));
        }
        Ok((text, fx))
    }

    /// Le joueur est mort ou arrêté : une cargaison chargée est perdue et le
    /// contrat raté. Rien si rien n'était chargé.
    pub fn lose_cargo(&mut self, cfg: &Config, dead: bool) -> Option<(String, Vec<Effect>)> {
        let a = self.active.filter(|a| a.loaded)?;
        self.active = None;
        let text = format!(
            "{} : la cargaison ({}) est perdue, le contrat est raté.",
            if dead { "Mort" } else { "Arrêté" },
            units(a.contract.good, a.contract.units)
        );
        self.fail(cfg, a.contract.partner, &text);
        Some((text, vec![Effect::Map]))
    }

    /// Le prix de « Payer un contact » maintenant.
    pub fn bribe_price(&self, cfg: &Config) -> i64 {
        i64::from(cfg.bribe_price) * (self.level() as i64 + 1)
    }

    /// « Payer un contact », depuis la caisse : la chaleur baisse.
    pub fn bribe(&mut self, cfg: &Config) -> Result<String, String> {
        if self.heat == 0 {
            return Err("La chaleur est déjà à zéro.".into());
        }
        let price = self.bribe_price(cfg);
        if self.cash < price {
            return Err(format!(
                "La caisse n'a que {} ; un contact coûte {}.",
                money(self.cash),
                money(price)
            ));
        }
        self.cash -= price;
        let before = self.heat_points();
        self.heat = self
            .heat
            .saturating_sub(cfg.bribe_heat.saturating_mul(HEAT_UNIT));
        let text = format!(
            "Contact payé {} : la chaleur passe de {before} à {} ({}).",
            money(price),
            self.heat_points(),
            LEVELS[self.level()].0
        );
        self.note(text.clone());
        Ok(text)
    }

    /// Combien un retrait de `want` peut prendre (au plus la caisse).
    pub fn withdraw_amount(&self, want: i64) -> Result<u32, String> {
        let n = want.min(self.cash).min(i64::from(u32::MAX - 1));
        if n <= 0 {
            Err("La caisse est vide.".into())
        } else {
            Ok(n as u32)
        }
    }

    /// Un retrait a fait entrer `got` dans l'argent du joueur.
    pub fn withdrawn(&mut self, asked: u32, got: i64) -> String {
        let got = got.clamp(0, self.cash);
        self.cash -= got;
        let text = if got == i64::from(asked) {
            format!(
                "Retiré {} de la caisse. Il y reste {}.",
                money(got),
                money(self.cash)
            )
        } else {
            format!(
                "Retiré {} sur {} (ton compte est plein). Il reste {} dans la caisse.",
                money(got),
                money(i64::from(asked)),
                money(self.cash)
            )
        };
        if got > 0 {
            self.note(format!("Retrait de {} vers ton argent.", money(got)));
        }
        text
    }

    /// Un dépôt de `amount` a été pris sur l'argent du joueur.
    pub fn deposited(&mut self, amount: i64) -> String {
        let amount = amount.max(0);
        self.cash = self.cash.saturating_add(amount);
        self.note(format!("Dépôt de {} dans la caisse.", money(amount)));
        format!(
            "Déposé {} dans la caisse. Elle contient {}.",
            money(amount),
            money(self.cash)
        )
    }

    /// Les lignes du fichier d'état (étiquette `ce`).
    pub fn save_lines(&self) -> Vec<String> {
        let mut v = vec![format!(
            "ce state seed {} sim {} epoch {} start {} day {} heat {} rel_supplier {} rel_buyer {} cash {} next {} delivered {} failed {} earned {}",
            self.seed,
            self.sim,
            self.epoch,
            self.start,
            self.day,
            self.heat,
            self.reliability[0],
            self.reliability[1],
            self.cash,
            self.next_id,
            self.delivered,
            self.failed,
            self.earned
        )];
        let words = |c: &Contract| {
            format!(
                "id {} partner {} good {} units {} from {} to {} hours {} pay {} tier {}",
                c.id, c.partner, c.good, c.units, c.from, c.to, c.hours, c.pay, c.tier
            )
        };
        for c in &self.offers {
            v.push(format!("ce offer {}", words(c)));
        }
        if let Some(a) = &self.active {
            v.push(format!(
                "ce active {} deadline {} loaded {}",
                words(&a.contract),
                a.deadline,
                u8::from(a.loaded)
            ));
        }
        for e in &self.journal {
            v.push(format!("ce log at {} {}", e.at, e.text));
        }
        v
    }

    /// L'état d'une sauvegarde à partir des mots de ses lignes `ce` (sans
    /// l'étiquette). Une sauvegarde sans ligne `ce` donne un état neuf.
    /// `places` : le nombre de lieux connus (un contrat vers un lieu inconnu
    /// est oublié).
    pub fn restore(lines: &[Vec<&str>], cfg: &Config, places: usize, seed: u64) -> Self {
        let mut s = Self::new(seed, cfg);
        let n = |w: &[&str], name: &str| field::<i64>(w, name);
        for w in lines {
            match w.first().copied() {
                Some("state") => {
                    s.seed = field::<u64>(w, "seed").unwrap_or(s.seed) | 1;
                    s.sim = n(w, "sim").unwrap_or(0);
                    s.epoch = n(w, "epoch").unwrap_or(-1);
                    s.start = n(w, "start").unwrap_or(s.sim);
                    s.day = n(w, "day").unwrap_or(-1);
                    s.heat = n(w, "heat").unwrap_or(0).clamp(0, i64::from(HEAT_MOST)) as u32;
                    s.reliability = [n(w, "rel_supplier"), n(w, "rel_buyer")].map(|r| {
                        r.unwrap_or(i64::from(cfg.reliability_start)).clamp(0, 100) as u32
                    });
                    s.cash = n(w, "cash").unwrap_or(0).max(0);
                    s.next_id = n(w, "next").unwrap_or(1).clamp(1, i64::from(u32::MAX)) as u32;
                    s.delivered =
                        n(w, "delivered").unwrap_or(0).clamp(0, i64::from(u32::MAX)) as u32;
                    s.failed = n(w, "failed").unwrap_or(0).clamp(0, i64::from(u32::MAX)) as u32;
                    s.earned = n(w, "earned").unwrap_or(0);
                }
                Some("offer") => {
                    if let Some(c) = contract(w, places) {
                        s.offers.push(c);
                    }
                }
                Some("active") => {
                    if let (Some(c), Some(deadline)) = (contract(w, places), n(w, "deadline")) {
                        s.active = Some(Active {
                            contract: c,
                            deadline,
                            loaded: n(w, "loaded") == Some(1),
                        });
                    }
                }
                Some("log") => {
                    if let (Some(at), Some(text)) = (n(w, "at"), w.get(3..).map(|t| t.join(" "))) {
                        s.journal.push(Entry { at, text });
                    }
                }
                _ => {}
            }
        }
        if s.journal.len() > JOURNAL_MOST {
            let extra = s.journal.len() - JOURNAL_MOST;
            s.journal.drain(..extra);
        }
        s
    }

    /// Une ligne de résumé pour le journal du mod.
    pub fn summary(&self) -> String {
        format!(
            "{} ; chaleur {} ({}) ; fiabilité {} {} / {} {} ; caisse {} ; {} livrés, {} ratés ; {} proposés ; en cours : {}",
            self.when(self.sim),
            self.heat_points(),
            LEVELS[self.level()].0,
            PARTNERS[0].name,
            self.reliability[0],
            PARTNERS[1].name,
            self.reliability[1],
            money(self.cash),
            self.delivered,
            self.failed,
            self.offers.len(),
            self.active.map_or_else(
                || "rien".to_owned(),
                |a| format!(
                    "{} ({}chargé)",
                    units(a.contract.good, a.contract.units),
                    if a.loaded { "" } else { "pas " }
                )
            ),
        )
    }
}

/// La valeur après `name` dans des paires nom valeur.
fn field<T: std::str::FromStr>(words: &[&str], name: &str) -> Option<T> {
    words
        .windows(2)
        .find(|p| p[0] == name)
        .and_then(|p| p[1].parse().ok())
}

/// Un contrat lu dans une ligne, s'il est valable.
fn contract(w: &[&str], places: usize) -> Option<Contract> {
    let c = Contract {
        id: field(w, "id")?,
        partner: field(w, "partner")?,
        good: field(w, "good")?,
        units: field(w, "units")?,
        from: field(w, "from")?,
        to: field(w, "to")?,
        hours: field(w, "hours")?,
        pay: field(w, "pay")?,
        tier: field(w, "tier")?,
    };
    (c.partner < PARTNERS.len()
        && c.good < GOODS.len()
        && c.from < places
        && c.to < places
        && c.from != c.to
        && c.tier <= 2
        && c.units > 0
        && c.units <= 1_000)
        .then_some(c)
}

#[cfg(test)]
mod tests {
    use super::*;

    const PLACES: [Place; 4] = [
        Place {
            name: "A",
            at: [0.0, 0.0, 0.0],
        },
        Place {
            name: "B",
            at: [3000.0, 0.0, 0.0],
        },
        Place {
            name: "C",
            at: [0.0, 6000.0, 0.0],
        },
        Place {
            name: "D",
            at: [200.0, 0.0, 0.0],
        },
    ];
    const T0: i64 = 1_800_000_000 / DAY * DAY + 8 * HOUR;

    fn started() -> (Config, State) {
        let cfg = Config::default();
        let mut s = State::new(42, &cfg);
        s.clock(&cfg, T0, &PLACES);
        (cfg, s)
    }

    /// Accepte le premier contrat, le ramasse et le livre.
    fn run_one(cfg: &Config, s: &mut State) -> (String, Vec<Effect>) {
        s.accept(cfg, 0, None, &PLACES).unwrap();
        s.pickup(None, &PLACES).unwrap();
        s.deliver(cfg).unwrap()
    }

    #[test]
    fn three_offers_far_enough_and_renewed_each_day() {
        let (cfg, mut s) = started();
        assert_eq!(s.offers.len(), 3);
        for c in &s.offers {
            assert_ne!(c.from, c.to);
            assert!(
                km(PLACES[c.from].at, PLACES[c.to].at) >= cfg.min_km,
                "{c:?}"
            );
            assert!(c.pay > 0 && c.hours >= 2 && c.tier == 0);
        }
        // Les deux partenaires proposent.
        assert!(s.offers.iter().any(|c| c.partner == 0) && s.offers.iter().any(|c| c.partner == 1));
        let first = s.offers.clone();
        // Le même jour : rien ne change.
        s.clock(&cfg, T0 + 10 * HOUR, &PLACES);
        assert_eq!(s.offers, first);
        // Le jour suivant : de nouveaux contrats.
        s.clock(&cfg, T0 + 17 * HOUR, &PLACES);
        assert_eq!(s.offers.len(), 3);
        assert_ne!(s.offers, first);
    }

    #[test]
    fn the_same_seed_gives_the_same_contracts() {
        let (_, a) = started();
        let (_, b) = started();
        assert_eq!(a.offers, b.offers);
    }

    #[test]
    fn a_delivery_pays_the_cash_box_and_raises_heat_and_reliability() {
        let (cfg, mut s) = started();
        let pay = s.offers[0].pay;
        let p = s.offers[0].partner;
        let (text, fx) = run_one(&cfg, &mut s);
        assert!(text.contains("dans la caisse"), "{text}");
        assert!(fx.contains(&Effect::Map));
        assert_eq!(s.cash, i64::from(pay));
        assert_eq!(s.heat_points(), cfg.heat_per_delivery);
        assert_eq!(
            s.reliability[p],
            cfg.reliability_start + cfg.reliability_gain
        );
        assert_eq!((s.delivered, s.failed), (1, 0));
        assert!(s.active.is_none());
    }

    #[test]
    fn steps_are_refused_out_of_order() {
        let (cfg, mut s) = started();
        assert!(s.pickup(None, &PLACES).is_err());
        assert!(s.deliver(&cfg).is_err());
        s.accept(&cfg, 0, None, &PLACES).unwrap();
        // Un seul contrat à la fois ; livrer avant de ramasser est refusé.
        assert!(s.accept(&cfg, 0, None, &PLACES).is_err());
        assert!(s.deliver(&cfg).is_err());
        // Un nouveau contrat a pris la place de celui accepté.
        assert_eq!(s.offers.len(), 3);
        assert_ne!(s.offers[0], s.active.unwrap().contract);
    }

    #[test]
    fn nothing_starts_during_a_mission() {
        let (cfg, mut s) = started();
        assert!(
            s.accept(&cfg, 0, Some("une mission de l'histoire"), &PLACES)
                .is_err()
        );
        assert!(s.active.is_none() && s.offers.len() == 3);
        s.accept(&cfg, 0, None, &PLACES).unwrap();
        assert!(s.pickup(Some("une cinématique"), &PLACES).is_err());
        assert!(!s.active.unwrap().loaded);
    }

    #[test]
    fn a_missed_deadline_fails_the_contract() {
        let (cfg, mut s) = started();
        let hours = s.offers[0].hours;
        let p = s.offers[0].partner;
        s.accept(&cfg, 0, None, &PLACES).unwrap();
        s.clock(&cfg, T0 + i64::from(hours) * HOUR, &PLACES);
        assert!(s.active.is_some(), "pile à l'heure : encore en cours");
        let fx = s.clock(&cfg, T0 + i64::from(hours) * HOUR + 60, &PLACES);
        assert!(s.active.is_none());
        assert!(
            fx.iter()
                .any(|f| matches!(f, Effect::Say(t) if t.contains("Délai dépassé")))
        );
        assert_eq!(
            s.reliability[p],
            cfg.reliability_start.saturating_sub(cfg.reliability_loss)
        );
        assert_eq!(s.failed, 1);
    }

    #[test]
    fn the_time_scale_speeds_the_clock() {
        let cfg = Config {
            time_scale: 10.0,
            ..Config::default()
        };
        let mut s = State::new(7, &cfg);
        s.clock(&cfg, T0, &PLACES);
        s.clock(&cfg, T0 + 6 * 60, &PLACES);
        assert_eq!(s.sim, T0 + HOUR);
        // Des fractions gardées d'un passage à l'autre.
        let cfg = Config {
            time_scale: 0.5,
            ..Config::default()
        };
        let mut s = State::new(7, &cfg);
        s.clock(&cfg, T0, &PLACES);
        s.clock(&cfg, T0 + 1, &PLACES);
        s.clock(&cfg, T0 + 2, &PLACES);
        assert_eq!(s.sim, T0 + 1);
    }

    #[test]
    fn a_clock_going_back_counts_nothing() {
        let (cfg, mut s) = started();
        s.clock(&cfg, T0 + HOUR, &PLACES);
        let sim = s.sim;
        s.clock(&cfg, T0 - 5 * DAY, &PLACES);
        assert_eq!(s.sim, sim);
        s.clock(&cfg, T0 - 5 * DAY + 60, &PLACES);
        assert_eq!(s.sim, sim + 60);
    }

    #[test]
    fn heat_falls_five_a_day_and_four_deliveries_reach_surveillance() {
        let (cfg, mut s) = started();
        for _ in 0..4 {
            run_one(&cfg, &mut s);
        }
        assert_eq!(s.heat_points(), 32);
        assert_eq!(LEVELS[s.level()].0, "Surveillance");
        assert!(
            s.journal
                .iter()
                .any(|e| e.text == "La chaleur monte : Surveillance.")
        );
        s.clock(&cfg, s.epoch + DAY, &PLACES);
        assert_eq!(s.heat_points(), 27);
        s.clock(&cfg, s.epoch + DAY, &PLACES);
        assert_eq!(s.heat_points(), 22);
        assert!(
            s.journal
                .iter()
                .any(|e| e.text == "La chaleur redescend : Calme.")
        );
        // Des semaines plus tard : zéro, sans dépasser.
        s.clock(&cfg, s.epoch + 60 * DAY, &PLACES);
        assert_eq!(s.heat, 0);
    }

    #[test]
    fn stars_come_more_often_with_heat() {
        let cfg = Config {
            star_percent: 25,
            ..Config::default()
        };
        let mut calm = 0;
        let mut hot = 0;
        for seed in 0..400 {
            let mut s = State::new(seed, &cfg);
            s.clock(&cfg, T0, &PLACES);
            if run_one(&cfg, &mut s).1.contains(&Effect::Stars(1)) {
                calm += 1;
            }
            let mut s = State::new(seed, &cfg);
            s.clock(&cfg, T0, &PLACES);
            s.heat = 50 * HEAT_UNIT;
            if run_one(&cfg, &mut s).1.contains(&Effect::Stars(1)) {
                hot += 1;
            }
        }
        // 25 % au calme, 75 % en Enquête (x3).
        assert!((70..130).contains(&calm), "{calm}");
        assert!((260..340).contains(&hot), "{hot}");
        let never = Config {
            star_percent: 0,
            ..Config::default()
        };
        let mut s = State::new(1, &never);
        s.clock(&never, T0, &PLACES);
        s.heat = HEAT_MOST;
        assert!(!run_one(&never, &mut s).1.contains(&Effect::Stars(1)));
    }

    #[test]
    fn reliability_unlocks_better_paid_contracts() {
        let (cfg, mut s) = started();
        assert_eq!(s.tier(&cfg, 0), 0);
        s.reliability = [30, 60];
        assert_eq!((s.tier(&cfg, 0), s.tier(&cfg, 1)), (1, 2));
        // Sur beaucoup de jours, des contrats de palier 2 chez l'acheteuse,
        // jamais au-dessus de 1 chez le fournisseur ; mieux payés en moyenne.
        let mut by_tier = [(0u64, 0u64); 3];
        for d in 1..200 {
            s.clock(&cfg, T0 + d * DAY, &PLACES);
            for c in &s.offers {
                assert!(c.tier <= s.tier(&cfg, c.partner));
                let t = usize::from(c.tier);
                by_tier[t].0 += u64::from(c.pay) * 100 / u64::from(c.units);
                by_tier[t].1 += 1;
            }
        }
        let avg = |t: usize| by_tier[t].0 / by_tier[t].1.max(1);
        assert!(
            by_tier[2].1 > 0 && avg(2) > avg(1) && avg(1) > avg(0),
            "{by_tier:?}"
        );
    }

    #[test]
    fn losing_the_cargo_fails_the_contract_only_once_loaded() {
        let (cfg, mut s) = started();
        s.accept(&cfg, 0, None, &PLACES).unwrap();
        assert!(
            s.lose_cargo(&cfg, true).is_none(),
            "rien de chargé : rien de perdu"
        );
        assert!(s.active.is_some());
        s.pickup(None, &PLACES).unwrap();
        let (text, _) = s.lose_cargo(&cfg, false).unwrap();
        assert!(text.starts_with("Arrêté"), "{text}");
        assert!(s.active.is_none());
        assert_eq!(s.failed, 1);
    }

    #[test]
    fn a_bribe_is_paid_from_the_cash_box() {
        let (cfg, mut s) = started();
        assert!(s.bribe(&cfg).is_err(), "pas de chaleur");
        s.heat = 30 * HEAT_UNIT;
        assert!(s.bribe(&cfg).is_err(), "caisse vide");
        s.cash = 25_000;
        // Surveillance : 2 x 10 000 $.
        assert_eq!(s.bribe_price(&cfg), 20_000);
        s.bribe(&cfg).unwrap();
        assert_eq!((s.cash, s.heat_points()), (5_000, 10));
    }

    #[test]
    fn withdrawals_keep_what_did_not_come_in() {
        let (_, mut s) = started();
        assert!(s.withdraw_amount(10_000).is_err());
        s.deposited(12_000);
        assert_eq!(s.withdraw_amount(50_000), Ok(12_000));
        // Le compte du joueur était presque plein : 4 000 $ seulement sont entrés.
        let text = s.withdrawn(12_000, 4_000);
        assert!(text.contains("compte est plein"), "{text}");
        assert_eq!(s.cash, 8_000);
        s.withdrawn(8_000, 8_000);
        assert_eq!(s.cash, 0);
    }

    #[test]
    fn the_journal_keeps_twenty_facts_without_hash_signs() {
        let (_, mut s) = started();
        for k in 0..30 {
            s.note(format!("fait #{k}\nsuite"));
        }
        assert_eq!(s.journal.len(), JOURNAL_MOST);
        assert_eq!(s.journal[0].text, "fait n°10 suite");
        assert_eq!(
            s.journal.last().map(|e| e.text.as_str()),
            Some("fait n°29 suite")
        );
        assert_eq!(s.when(T0 + DAY + 5 * 60), "jour 2, 8h05");
    }

    #[test]
    fn the_state_round_trips_through_its_save_lines() {
        let (cfg, mut s) = started();
        run_one(&cfg, &mut s);
        s.accept(&cfg, 0, None, &PLACES).unwrap();
        s.pickup(None, &PLACES).unwrap();
        s.heat = 12_345;
        s.cash = 98_765;
        let lines = s.save_lines();
        assert!(
            lines
                .iter()
                .all(|l| l.starts_with("ce ") && !l.contains('#'))
        );
        let words: Vec<Vec<&str>> = lines
            .iter()
            .map(|l| l.split_whitespace().skip(1).collect())
            .collect();
        let r = State::restore(&words, &cfg, PLACES.len(), 99);
        let mut want = s.clone();
        want.carry = 0.0;
        assert_eq!(r, want);
        // Pas de ligne : un état neuf. Un contrat vers un lieu inconnu : oublié.
        assert_eq!(
            State::restore(&[], &cfg, PLACES.len(), 5),
            State::new(5, &cfg)
        );
        let short = State::restore(&words, &cfg, 1, 99);
        assert!(short.offers.is_empty() && short.active.is_none());
    }

    #[test]
    fn the_prompt_lines_give_short_game_prompts() {
        // ce_contracts.rs : les lignes « Maintenir Y » et ce que l'invite du
        // jeu en montre (shophud.rs, juicemarket_logic::prompt_words).
        assert_eq!(
            juicemarket_logic::prompt_words(
                "Ramasser la cargaison (8 cartons d'électronique, 2 h 10 restantes)"
            ),
            "Ramasser cargaison"
        );
        assert_eq!(
            juicemarket_logic::prompt_words("Livrer la cargaison (1 caisse d'alcool, 4 350 $)"),
            "Livrer cargaison"
        );
    }

    #[test]
    fn a_hundred_days_stay_sane() {
        // Un joueur qui livre deux contrats par jour pendant 100 jours.
        let (cfg, mut s) = started();
        for d in 0..100 {
            for _ in 0..2 {
                if !s.offers.is_empty() {
                    run_one(&cfg, &mut s);
                }
            }
            s.clock(&cfg, T0 + (d + 1) * DAY, &PLACES);
            assert!(s.heat <= HEAT_MOST);
            assert!(s.reliability.iter().all(|&r| r <= 100));
            assert!(s.journal.len() <= JOURNAL_MOST);
        }
        assert_eq!(s.delivered, 200);
        assert_eq!(s.cash, s.earned);
        assert!(s.cash > 0 && s.cash < 100_000_000, "{}", s.cash);
    }
}
