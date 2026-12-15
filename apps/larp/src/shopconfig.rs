//! PandaMart's numbers that the player can change (owner, 2026-12-13: "a
//! config file that allows players to edit all the numbers, cost, drug sell
//! price etc"). One table, [`TABLE`], holds each number's key, default,
//! range and text. The parser and the default file are both made from it,
//! so the file and the code cannot differ.
//!
//! The file is `pandamart.ini` beside larp.exe (where the phone's photos are
//! looked for too), or the file `LARP_PANDAMART_INI` names (a test). It is
//! read once, at the first number asked for. No file: every number is the
//! built-in one and nothing is written. `larp pandamart-ini [path]` writes
//! the default file (never over an existing one).
//!
//! Each number is clamped to its range; a line that cannot be read (an
//! unknown key, a value that is not a number) is skipped with one log line
//! and the built-in number is used. Nothing here is saved: the mod's state
//! file keeps ownership and progress only, so a change applies from the next
//! start and never touches a save.

use std::path::PathBuf;
use std::sync::OnceLock;

/// The file's name, beside larp.exe.
pub(crate) const FILE_NAME: &str = "juicemarket.ini";

/// Highest price of anything: one charge is a u32 of dollars plus the $1
/// the title gives back (shopmoney.rs), and a normal save's bank holds about
/// $505,000, so this is far above any purchase that can be paid.
const MONEY: i64 = 1_000_000_000;
/// Highest takings or wage a day: an upgrade multiplies takings in u32.
const DAILY: i64 = 10_000_000;

/// One number the player can change.
pub(crate) struct Tunable {
    pub(crate) id: K,
    /// The section it is listed under in the file (the key alone finds it).
    pub(crate) section: &'static str,
    pub(crate) key: &'static str,
    pub(crate) default: f64,
    pub(crate) min: f64,
    pub(crate) max: f64,
    /// Digits after the point; 0: whole numbers only.
    pub(crate) decimals: u8,
    /// The unit, in the words the file uses.
    pub(crate) unit: &'static str,
    pub(crate) doc: &'static str,
}

macro_rules! tunables {
    ($($id:ident: $sec:literal $key:literal $def:literal [$min:tt, $max:tt] $dec:literal $unit:literal $doc:literal;)*) => {
        /// The numbers, by name (`K::LOOK_PRICE as usize` is its row in TABLE).
        #[allow(non_camel_case_types, clippy::upper_case_acronyms)]
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub(crate) enum K { $($id),* }
        pub(crate) static TABLE: &[Tunable] = &[$(Tunable { id: K::$id, section: $sec, key: $key, default: $def as f64, min: $min as f64, max: $max as f64, decimals: $dec, unit: $unit, doc: $doc }),*];
    };
}

/// The sections in the file's order, with the lines above their keys.
pub(crate) const SECTIONS: &[(&str, &str)] = &[
    ("vehicles", "Véhicules. Les véhicules vendus par le jeu gardent le prix du jeu ; ceci est le prix de ceux qu'il ne vend jamais."),
    ("homes", "Maisons. Le prix de chaque maison vendue par JuiceMarket."),
    ("rentals", "Location de tes maisons : le loyer par jour de jeu, combien de temps le loyer attend, et ce que rapporte une vente."),
    ("garages", "Garages sans prix dans le jeu. Les autres garages du jeu gardent leur prix."),
    ("yachts", "Yachts, leur équipage et leur mobilier de pont. Les prix de l'équipage et du pont sont les mêmes sur les deux yachts."),
    ("cruise_ship", "Le bateau de croisière et les trois offres sur sa page."),
    (
        "fixtures",
        "Équipements pour tes maisons et garages (Aménager). Le prix dépend de la catégorie de la maison :\n\
         maison modeste = Leonida Keys Trailer, Port Gellhorn Motel Room et Motel Suite ;\n\
         intermédiaire = Key Lento House, Bayside Apartment, Watson Bay House, maison de vacances de RASPUTIN ;\n\
         haut de gamme = Vice Seven Condo, Key Lento Beach House ;\n\
         de luxe = Pegassi Penthouse.\n\
         0 rend l'équipement gratuit.",
    ),
    ("staff", "Personnel de maison. Les frais sont payés une seule fois ; il n'y a pas de salaire. 0 le rend gratuit."),
    ("home_life", "Dormir, manger, la douche et le sport."),
    ("businesses", "Entreprises : le prix, les recettes par jour de jeu avant améliorations, et combien de temps les recettes attendent."),
    ("business_upgrades", "Les trois améliorations de la page Améliorations de chaque entreprise, et leur effet."),
    ("operations", "Les opérations de l'empire de la drogue. Une fourniture donne une unité de produit."),
    ("operation_upgrades", "Les trois améliorations de la page Améliorations de chaque opération, et leur effet."),
    ("empire", "Ventes, descentes, la police, et l'équipement, le personnel et la sécurité des opérations."),
    ("bribes", "L'onglet Pots-de-vin : effacer le niveau de recherche, la police détourne le regard et dégager la route."),
    ("bodyguards", "Gardes du corps : les frais d'embauche et le salaire prélevé chaque jour à minuit, heure du jeu."),
    (
        "criminal_empire",
        "Criminal Empire (V0.1 « Contrebandier ») : contrats de livraison, chaleur policière, fiabilité et caisse de l'organisation.\n\
         Les primes arrivent dans la caisse de l'organisation ; dépose et retire depuis la page Caisse de l'appli.",
    ),
];

tunables! {
    UNSOLD_VEHICLE: "vehicles" "unsold_vehicle" 5_400 [0, MONEY] 0 "dollars" "A vehicle the game never sells (helicopters, planes, service vehicles). Built in: the Sultan's price.";

    HOME_LEONIDA_KEYS_TRAILER: "homes" "leonida_keys_trailer" 45_000 [0, MONEY] 0 "dollars" "Leonida Keys Trailer.";
    HOME_PORT_GELLHORN_MOTEL_ROOM: "homes" "port_gellhorn_motel_room" 60_000 [0, MONEY] 0 "dollars" "Port Gellhorn Motel Room.";
    HOME_PORT_GELLHORN_MOTEL_SUITE: "homes" "port_gellhorn_motel_suite" 60_000 [0, MONEY] 0 "dollars" "Port Gellhorn Motel Suite.";
    HOME_BAYSIDE_APARTMENT: "homes" "bayside_apartment" 180_000 [0, MONEY] 0 "dollars" "Bayside Apartment.";
    HOME_KEY_LENTO_HOUSE: "homes" "key_lento_house" 350_000 [0, MONEY] 0 "dollars" "Key Lento House.";
    HOME_WATSON_BAY_HOUSE: "homes" "watson_bay_house" 400_000 [0, MONEY] 0 "dollars" "Watson Bay House.";
    HOME_BELVILLE_POOL_HOUSE: "homes" "belville_pool_house" 475_000 [0, MONEY] 0 "dollars" "RASPUTIN's vacation home.";
    HOME_KEY_LENTO_BEACH_HOUSE: "homes" "key_lento_beach_house" 650_000 [0, MONEY] 0 "dollars" "Key Lento Beach House.";
    HOME_VICE_SEVEN_CONDO: "homes" "vice_seven_condo" 850_000 [0, MONEY] 0 "dollars" "Vice Seven Condo.";
    HOME_PEGASSI_PENTHOUSE: "homes" "pegassi_penthouse" 2_500_000 [0, MONEY] 0 "dollars" "Pegassi Penthouse.";

    RENT_LEONIDA_KEYS_TRAILER: "rentals" "rent_leonida_keys_trailer" 450 [0, DAILY] 0 "dollars par jour" "Loyer de Leonida Keys Trailer.";
    RENT_PORT_GELLHORN_MOTEL_ROOM: "rentals" "rent_port_gellhorn_motel_room" 600 [0, DAILY] 0 "dollars par jour" "Loyer de Port Gellhorn Motel Room.";
    RENT_PORT_GELLHORN_MOTEL_SUITE: "rentals" "rent_port_gellhorn_motel_suite" 600 [0, DAILY] 0 "dollars par jour" "Loyer de Port Gellhorn Motel Suite.";
    RENT_BAYSIDE_APARTMENT: "rentals" "rent_bayside_apartment" 1_800 [0, DAILY] 0 "dollars par jour" "Loyer de Bayside Apartment.";
    RENT_KEY_LENTO_HOUSE: "rentals" "rent_key_lento_house" 3_500 [0, DAILY] 0 "dollars par jour" "Loyer de Key Lento House.";
    RENT_WATSON_BAY_HOUSE: "rentals" "rent_watson_bay_house" 4_000 [0, DAILY] 0 "dollars par jour" "Loyer de Watson Bay House.";
    RENT_BELVILLE_POOL_HOUSE: "rentals" "rent_belville_pool_house" 4_750 [0, DAILY] 0 "dollars par jour" "Loyer de RASPUTIN's vacation home.";
    RENT_KEY_LENTO_BEACH_HOUSE: "rentals" "rent_key_lento_beach_house" 6_500 [0, DAILY] 0 "dollars par jour" "Loyer de Key Lento Beach House.";
    RENT_VICE_SEVEN_CONDO: "rentals" "rent_vice_seven_condo" 8_500 [0, DAILY] 0 "dollars par jour" "Loyer de Vice Seven Condo.";
    RENT_PEGASSI_PENTHOUSE: "rentals" "rent_pegassi_penthouse" 25_000 [0, DAILY] 0 "dollars par jour" "Loyer de Pegassi Penthouse.";
    RENT_WAIT_DAYS: "rentals" "rent_wait_days" 2 [1, 30] 0 "jours de jeu" "Le nombre maximum de jours de loyer qu'une maison garde pour toi avant que tu le récupères.";
    RESALE_PERCENT: "rentals" "resale_percent" 70 [0, 100] 0 "pour cent" "Ce que rapporte la vente d'une maison, en part de son prix.";

    GARAGE_DEL_RIO_BOULEVARD: "garages" "del_rio_boulevard_garage" 25_000 [0, MONEY] 0 "dollars" "Del Rio Boulevard Garage.";
    GARAGE_11: "garages" "garage_11" 9_500 [0, MONEY] 0 "dollars" "Garage (11).";
    GARAGE_SCUTTLEBUTT_DRIVE: "garages" "scuttlebutt_drive_garage" 30_000 [0, MONEY] 0 "dollars" "Scuttlebutt Drive Garage.";
    GARAGE_SOUTHSIDE_STORAGE: "garages" "southside_storage" 8_000 [0, MONEY] 0 "dollars" "Southside Storage.";
    GARAGE_THOMPSON_COURT: "garages" "thompson_court_garage" 42_500 [0, MONEY] 0 "dollars" "Thompson Court Garage.";
    GARAGE_SHORE_COURT: "garages" "shore_court_garage" 45_000 [0, MONEY] 0 "dollars" "Shore Court Garage.";
    GARAGE_CALEDONIA_BOULEVARD: "garages" "caledonia_boulevard_garage" 25_000 [0, MONEY] 0 "dollars" "Caledonia Boulevard Garage.";
    GARAGE_NE_15TH_STREET: "garages" "ne_15th_street_garage" 15_000 [0, MONEY] 0 "dollars" "NE 15th Street Garage.";
    PARKING_LOT: "garages" "parking_lot" 1_500_000 [0, MONEY] 0 "dollars" "Parking de Vice Dock, 50 places pour véhicules volés dans la rue.";
    PARKING_LOT_EXPANSION: "garages" "parking_lot_expansion" 1_000_000 [0, MONEY] 0 "dollars" "Ajouter 50 places au parking de Vice Dock.";

    YACHT_YAKURUNA: "yachts" "yakuruna_yacht" 7_500_000 [0, MONEY] 0 "dollars" "The Yakuruna yacht.";
    YACHT_DIBNAH: "yachts" "dibnah_yacht" 6_000_000 [0, MONEY] 0 "dollars" "The Dibnah yacht.";
    YACHT_DECKHAND: "yachts" "yacht_deckhand" 40_000 [0, MONEY] 0 "dollars" "A deckhand for a yacht.";
    YACHT_BARTENDER: "yachts" "yacht_bartender" 60_000 [0, MONEY] 0 "dollars" "A bartender for a yacht.";
    YACHT_STEWARD: "yachts" "yacht_steward" 50_000 [0, MONEY] 0 "dollars" "A steward for a yacht.";
    YACHT_SUN_DECK: "yachts" "yacht_sun_deck" 30_000 [0, MONEY] 0 "dollars" "Sunbeds for a yacht's sun deck.";
    YACHT_DINING_TABLE: "yachts" "yacht_dining_table" 20_000 [0, MONEY] 0 "dollars" "A dining table for a yacht.";
    YACHT_LOUNGE_TABLE: "yachts" "yacht_lounge_table" 15_000 [0, MONEY] 0 "dollars" "A lounge table for a yacht.";

    CRUISE_SHIP: "cruise_ship" "cruise_ship" 15_000_000 [0, MONEY] 0 "dollars" "The cruise ship.";
    CRUISE_TERRACE: "cruise_ship" "cruise_owners_terrace" 1_500_000 [0, MONEY] 0 "dollars" "Owner's terrace.";
    CRUISE_GYM: "cruise_ship" "cruise_sun_deck_gym" 100_000 [0, MONEY] 0 "dollars" "Sun deck gym.";
    CRUISE_CREW: "cruise_ship" "cruise_crew" 750_000 [0, MONEY] 0 "dollars" "Crew.";

    FRIDGE_BUDGET: "fixtures" "fridge_budget" 1_200 [0, MONEY] 0 "dollars" "Frigo, maison modeste.";
    FRIDGE_MID: "fixtures" "fridge_mid" 1_800 [0, MONEY] 0 "dollars" "Frigo, maison intermédiaire.";
    FRIDGE_UPPER: "fixtures" "fridge_upper" 2_500 [0, MONEY] 0 "dollars" "Frigo, maison haut de gamme.";
    FRIDGE_LUXURY: "fixtures" "fridge_luxury" 2_500 [0, MONEY] 0 "dollars" "Frigo, maison de luxe.";
    SHOWER_BUDGET: "fixtures" "shower_budget" 1_200 [0, MONEY] 0 "dollars" "Douche, maison modeste.";
    SHOWER_MID: "fixtures" "shower_mid" 1_800 [0, MONEY] 0 "dollars" "Douche, maison intermédiaire.";
    SHOWER_UPPER: "fixtures" "shower_upper" 2_500 [0, MONEY] 0 "dollars" "Douche, maison haut de gamme.";
    SHOWER_LUXURY: "fixtures" "shower_luxury" 2_500 [0, MONEY] 0 "dollars" "Douche, maison de luxe.";
    KETTLEBELL_BUDGET: "fixtures" "kettlebell_budget" 900 [0, MONEY] 0 "dollars" "Kettlebell (16 kg), maison modeste.";
    KETTLEBELL_MID: "fixtures" "kettlebell_mid" 1_200 [0, MONEY] 0 "dollars" "Kettlebell (16 kg), maison intermédiaire.";
    KETTLEBELL_UPPER: "fixtures" "kettlebell_upper" 1_500 [0, MONEY] 0 "dollars" "Kettlebell (16 kg), maison haut de gamme.";
    KETTLEBELL_LUXURY: "fixtures" "kettlebell_luxury" 1_500 [0, MONEY] 0 "dollars" "Kettlebell (16 kg), maison de luxe.";
    KETTLEBELL2_BUDGET: "fixtures" "kettlebell_53lb_budget" 600 [0, MONEY] 0 "dollars" "Kettlebell de 24 kg, maison modeste.";
    KETTLEBELL2_MID: "fixtures" "kettlebell_53lb_mid" 800 [0, MONEY] 0 "dollars" "Kettlebell de 24 kg, maison intermédiaire.";
    KETTLEBELL2_UPPER: "fixtures" "kettlebell_53lb_upper" 1_000 [0, MONEY] 0 "dollars" "Kettlebell de 24 kg, maison haut de gamme.";
    KETTLEBELL2_LUXURY: "fixtures" "kettlebell_53lb_luxury" 1_000 [0, MONEY] 0 "dollars" "Kettlebell de 24 kg, maison de luxe.";
    TREADMILL_BUDGET: "fixtures" "treadmill_budget" 3_500 [0, MONEY] 0 "dollars" "Tapis de course, maison modeste.";
    TREADMILL_MID: "fixtures" "treadmill_mid" 4_500 [0, MONEY] 0 "dollars" "Tapis de course, maison intermédiaire.";
    TREADMILL_UPPER: "fixtures" "treadmill_upper" 6_000 [0, MONEY] 0 "dollars" "Tapis de course, maison haut de gamme.";
    TREADMILL_LUXURY: "fixtures" "treadmill_luxury" 6_000 [0, MONEY] 0 "dollars" "Tapis de course, maison de luxe.";
    BENCH_BUDGET: "fixtures" "bench_press_budget" 3_000 [0, MONEY] 0 "dollars" "Banc de musculation, maison modeste.";
    BENCH_MID: "fixtures" "bench_press_mid" 3_000 [0, MONEY] 0 "dollars" "Banc de musculation, maison intermédiaire.";
    BENCH_UPPER: "fixtures" "bench_press_upper" 4_000 [0, MONEY] 0 "dollars" "Banc de musculation, maison haut de gamme.";
    BENCH_LUXURY: "fixtures" "bench_press_luxury" 4_000 [0, MONEY] 0 "dollars" "Banc de musculation, maison de luxe.";
    SNACKS_BUDGET: "fixtures" "snack_machine_budget" 4_500 [0, MONEY] 0 "dollars" "Distributeur de snacks, maison modeste.";
    SNACKS_MID: "fixtures" "snack_machine_mid" 4_500 [0, MONEY] 0 "dollars" "Distributeur de snacks, maison intermédiaire.";
    SNACKS_UPPER: "fixtures" "snack_machine_upper" 4_500 [0, MONEY] 0 "dollars" "Distributeur de snacks, maison haut de gamme.";
    SNACKS_LUXURY: "fixtures" "snack_machine_luxury" 4_500 [0, MONEY] 0 "dollars" "Distributeur de snacks, maison de luxe.";
    TV_BUDGET: "fixtures" "tv_budget" 1_500 [0, MONEY] 0 "dollars" "Télé, maison modeste.";
    TV_MID: "fixtures" "tv_mid" 2_200 [0, MONEY] 0 "dollars" "Télé, maison intermédiaire.";
    TV_UPPER: "fixtures" "tv_upper" 3_000 [0, MONEY] 0 "dollars" "Télé, maison haut de gamme.";
    TV_LUXURY: "fixtures" "tv_luxury" 3_000 [0, MONEY] 0 "dollars" "Télé, maison de luxe.";
    WARDROBE_BUDGET: "fixtures" "wardrobe_budget" 1_000 [0, MONEY] 0 "dollars" "Armoire, maison modeste.";
    WARDROBE_MID: "fixtures" "wardrobe_mid" 1_500 [0, MONEY] 0 "dollars" "Armoire, maison intermédiaire.";
    WARDROBE_UPPER: "fixtures" "wardrobe_upper" 2_000 [0, MONEY] 0 "dollars" "Armoire, maison haut de gamme.";
    WARDROBE_LUXURY: "fixtures" "wardrobe_luxury" 3_000 [0, MONEY] 0 "dollars" "Armoire, maison de luxe.";
    GARAGE_SHELF: "fixtures" "garage_steel_shelf" 800 [0, MONEY] 0 "dollars" "Étagère en acier, dans un garage.";
    GARAGE_TOOLS: "fixtures" "garage_tool_cabinet" 1_200 [0, MONEY] 0 "dollars" "Servante d'atelier, dans un garage.";
    GARAGE_BENCH: "fixtures" "garage_bench_vice" 900 [0, MONEY] 0 "dollars" "Étau et touret, dans un garage.";

    HOUSEKEEPER_MID: "staff" "housekeeper_mid" 20_000 [0, MONEY] 0 "dollars" "Femme de ménage à Key Lento House, Bayside Apartment, Watson Bay House ou dans la maison de vacances de RASPUTIN.";
    HOUSEKEEPER_UPPER: "staff" "housekeeper_upper" 30_000 [0, MONEY] 0 "dollars" "Femme de ménage au Vice Seven Condo ou à Key Lento Beach House.";
    HOUSEKEEPER_LUXURY: "staff" "housekeeper_luxury" 40_000 [0, MONEY] 0 "dollars" "Femme de ménage au Pegassi Penthouse.";
    BUTLER: "staff" "butler" 50_000 [0, MONEY] 0 "dollars" "Majordome au Pegassi Penthouse.";
    COOK: "staff" "cook" 30_000 [0, MONEY] 0 "dollars" "Cuisinier au Vice Seven Condo.";
    ROOM_SERVICE: "staff" "room_service" 5_000 [0, MONEY] 0 "dollars" "Service en chambre dans les deux chambres de motel de Port Gellhorn.";

    SLEEP_HOURS: "home_life" "sleep_hours" 8 [1, 23] 0 "heures de jeu" "Heure de réveil proposée quand tu dors dans un lit, en avance sur l'heure actuelle (Gauche et Droite la changent).";
    MEAL_MINUTES: "home_life" "meal_minutes" 15 [0, 240] 0 "minutes de jeu" "Temps qui passe quand tu manges au frigo, prends un repas servi par le personnel ou un verre au bar.";
    SHOWER_MINUTES: "home_life" "shower_minutes" 20 [0, 240] 0 "minutes de jeu" "Temps qui passe sous la douche.";
    WORKOUT_MINUTES: "home_life" "workout_minutes" 45 [0, 240] 0 "minutes de jeu" "Temps qui passe à un poste de sport.";
    STAMINA_GAIN: "home_life" "workout_stamina_gain" 2 [1, 20] 0 "points sur 100" "Endurance ajoutée définitivement par la première séance de sport de chaque jour de jeu.";

    BIZ_BUMP_PRICE: "businesses" "bump_and_grind_coffee_price" 25_000 [0, MONEY] 0 "dollars" "Bump & Grind Coffee.";
    BIZ_BUMP_DAY: "businesses" "bump_and_grind_coffee_per_day" 900 [0, DAILY] 0 "dollars par jour" "Recettes de Bump & Grind Coffee.";
    BIZ_WASH_PRICE: "businesses" "ron_car_wash_price" 60_000 [0, MONEY] 0 "dollars" "RON Car Wash - Salton.";
    BIZ_WASH_DAY: "businesses" "ron_car_wash_per_day" 1_800 [0, DAILY] 0 "dollars par jour" "Recettes de RON Car Wash - Salton.";
    BIZ_RIVERBANK_PRICE: "businesses" "riverbank_waterside_bar_price" 120_000 [0, MONEY] 0 "dollars" "Riverbank Waterside Bar.";
    BIZ_RIVERBANK_DAY: "businesses" "riverbank_waterside_bar_per_day" 3_600 [0, DAILY] 0 "dollars par jour" "Recettes de Riverbank Waterside Bar.";
    BIZ_ANCHOR_PRICE: "businesses" "rusty_anchor_price" 250_000 [0, MONEY] 0 "dollars" "The Rusty Anchor.";
    BIZ_ANCHOR_DAY: "businesses" "rusty_anchor_per_day" 6_500 [0, DAILY] 0 "dollars par jour" "Recettes de The Rusty Anchor.";
    BIZ_CUSTOMS_PRICE: "businesses" "vice_auto_customs_price" 450_000 [0, MONEY] 0 "dollars" "Vice Auto Customs.";
    BIZ_CUSTOMS_DAY: "businesses" "vice_auto_customs_per_day" 11_000 [0, DAILY] 0 "dollars par jour" "Recettes de Vice Auto Customs.";
    BIZ_VAULT_PRICE: "businesses" "the_vault_price" 750_000 [0, MONEY] 0 "dollars" "The Vault.";
    BIZ_VAULT_DAY: "businesses" "the_vault_per_day" 16_500 [0, DAILY] 0 "dollars par jour" "Recettes de The Vault.";
    BIZ_CABARET_PRICE: "businesses" "delights_cabaret_price" 900_000 [0, MONEY] 0 "dollars" "Delights Cabaret.";
    BIZ_CABARET_DAY: "businesses" "delights_cabaret_per_day" 19_800 [0, DAILY] 0 "dollars par jour" "Recettes de Delights Cabaret.";
    TAKINGS_WAIT_DAYS: "businesses" "takings_wait_days" 2 [1, 30] 0 "jours de jeu" "Le nombre maximum de jours de recettes qu'une entreprise garde pour toi avant que tu les récupères.";

    UP_BUMP_1: "business_upgrades" "bump_and_grind_coffee_upgrade_1" 3_400 [0, MONEY] 0 "dollars" "Bump & Grind Coffee : Horaires prolongés.";
    UP_BUMP_2: "business_upgrades" "bump_and_grind_coffee_upgrade_2" 4_050 [0, MONEY] 0 "dollars" "Bump & Grind Coffee : Comptoir à pâtisseries.";
    UP_BUMP_SAFE: "business_upgrades" "bump_and_grind_coffee_night_safe" 1_800 [0, MONEY] 0 "dollars" "Bump & Grind Coffee : Coffre de nuit.";
    UP_WASH_1: "business_upgrades" "ron_car_wash_upgrade_1" 6_750 [0, MONEY] 0 "dollars" "RON Car Wash : Deuxième baie de lavage.";
    UP_WASH_2: "business_upgrades" "ron_car_wash_upgrade_2" 8_100 [0, MONEY] 0 "dollars" "RON Car Wash : Nettoyage intérieur.";
    UP_WASH_SAFE: "business_upgrades" "ron_car_wash_night_safe" 3_600 [0, MONEY] 0 "dollars" "RON Car Wash : Coffre de nuit.";
    UP_RIVERBANK_1: "business_upgrades" "riverbank_waterside_bar_upgrade_1" 13_500 [0, MONEY] 0 "dollars" "Riverbank Waterside Bar : Terrasse.";
    UP_RIVERBANK_2: "business_upgrades" "riverbank_waterside_bar_upgrade_2" 16_200 [0, MONEY] 0 "dollars" "Riverbank Waterside Bar : Happy hour.";
    UP_RIVERBANK_SAFE: "business_upgrades" "riverbank_waterside_bar_night_safe" 7_200 [0, MONEY] 0 "dollars" "Riverbank Waterside Bar : Coffre de nuit.";
    UP_ANCHOR_1: "business_upgrades" "rusty_anchor_upgrade_1" 24_500 [0, MONEY] 0 "dollars" "The Rusty Anchor : Soirées concert.";
    UP_ANCHOR_2: "business_upgrades" "rusty_anchor_upgrade_2" 29_000 [0, MONEY] 0 "dollars" "The Rusty Anchor : Cuisine de la mer.";
    UP_ANCHOR_SAFE: "business_upgrades" "rusty_anchor_night_safe" 13_000 [0, MONEY] 0 "dollars" "The Rusty Anchor : Coffre de nuit.";
    UP_CUSTOMS_1: "business_upgrades" "vice_auto_customs_upgrade_1" 41_000 [0, MONEY] 0 "dollars" "Vice Auto Customs : Deuxième pont élévateur.";
    UP_CUSTOMS_2: "business_upgrades" "vice_auto_customs_upgrade_2" 49_500 [0, MONEY] 0 "dollars" "Vice Auto Customs : Cabine de peinture.";
    UP_CUSTOMS_SAFE: "business_upgrades" "vice_auto_customs_night_safe" 22_000 [0, MONEY] 0 "dollars" "Vice Auto Customs : Coffre de nuit.";
    UP_VAULT_1: "business_upgrades" "the_vault_upgrade_1" 62_000 [0, MONEY] 0 "dollars" "The Vault : DJ invités.";
    UP_VAULT_2: "business_upgrades" "the_vault_upgrade_2" 74_000 [0, MONEY] 0 "dollars" "The Vault : Tables VIP.";
    UP_VAULT_SAFE: "business_upgrades" "the_vault_night_safe" 33_000 [0, MONEY] 0 "dollars" "The Vault : Coffre de nuit.";
    UP_CABARET_1: "business_upgrades" "delights_cabaret_upgrade_1" 74_000 [0, MONEY] 0 "dollars" "Delights Cabaret : Deuxième scène.";
    UP_CABARET_2: "business_upgrades" "delights_cabaret_upgrade_2" 89_000 [0, MONEY] 0 "dollars" "Delights Cabaret : Salon champagne.";
    UP_CABARET_SAFE: "business_upgrades" "delights_cabaret_night_safe" 39_500 [0, MONEY] 0 "dollars" "Delights Cabaret : Coffre de nuit.";
    TAKINGS_RISE_PERCENT: "business_upgrades" "takings_rise_percent" 25 [0, 400] 0 "pour cent" "Chacune des deux premières améliorations d'une entreprise augmente ses recettes de cette part des recettes de base.";
    SAFE_WAIT_DAYS: "business_upgrades" "night_safe_wait_days" 4 [1, 30] 0 "jours de jeu" "Le nombre maximum de jours de recettes gardés par une entreprise équipée d'un coffre de nuit (jamais moins que takings_wait_days).";

    OP_TRAILER_PRICE: "operations" "sunrise_trailer_price" 150_000 [0, MONEY] 0 "dollars" "Sunrise RV Park Trailer (pills).";
    OP_TRAILER_RATE: "operations" "sunrise_trailer_per_hour" 8.0 [0.1, 1000] 1 "unités par heure de jeu" "Pills it makes while it has supplies.";
    OP_TRAILER_CAP: "operations" "sunrise_trailer_stock_most" 40 [1, 1000] 0 "unités" "Most pills it holds.";
    OP_TRAILER_SUPPLY_CAP: "operations" "sunrise_trailer_supplies_most" 40 [1, 1000] 0 "unités" "Most supplies it holds.";
    OP_TRAILER_SUPPLY_COST: "operations" "sunrise_trailer_supply_price" 60 [0, 1_000_000] 0 "dollars l'unité" "Price of one supply.";
    OP_TRAILER_UNIT: "operations" "sunrise_trailer_sell_price" 250 [0, 1_000_000] 0 "dollars l'unité" "What a buyer pays for one pill, before the distance bonus.";
    OP_GROW_PRICE: "operations" "weed_grow_price" 350_000 [0, MONEY] 0 "dollars" "Northern Weed Grow (bags of weed).";
    OP_GROW_RATE: "operations" "weed_grow_per_hour" 10.0 [0.1, 1000] 1 "unités par heure de jeu" "Bags of weed it makes while it has supplies.";
    OP_GROW_CAP: "operations" "weed_grow_stock_most" 60 [1, 1000] 0 "unités" "Most bags of weed it holds.";
    OP_GROW_SUPPLY_CAP: "operations" "weed_grow_supplies_most" 60 [1, 1000] 0 "unités" "Most supplies it holds.";
    OP_GROW_SUPPLY_COST: "operations" "weed_grow_supply_price" 100 [0, 1_000_000] 0 "dollars l'unité" "Price of one supply.";
    OP_GROW_UNIT: "operations" "weed_grow_sell_price" 400 [0, 1_000_000] 0 "dollars l'unité" "What a buyer pays for one bag of weed, before the distance bonus.";
    OP_WAREHOUSE_PRICE: "operations" "june_warehouse_price" 750_000 [0, MONEY] 0 "dollars" "June Warehouse (half bricks of cocaine).";
    OP_WAREHOUSE_RATE: "operations" "june_warehouse_per_hour" 10.0 [0.1, 1000] 1 "unités par heure de jeu" "Half bricks it makes while it has supplies.";
    OP_WAREHOUSE_CAP: "operations" "june_warehouse_stock_most" 60 [1, 1000] 0 "unités" "Most half bricks it holds.";
    OP_WAREHOUSE_SUPPLY_CAP: "operations" "june_warehouse_supplies_most" 60 [1, 1000] 0 "unités" "Most supplies it holds.";
    OP_WAREHOUSE_SUPPLY_COST: "operations" "june_warehouse_supply_price" 210 [0, 1_000_000] 0 "dollars l'unité" "Price of one supply.";
    OP_WAREHOUSE_UNIT: "operations" "june_warehouse_sell_price" 850 [0, 1_000_000] 0 "dollars l'unité" "What a buyer pays for one half brick, before the distance bonus.";
    OP_LAB_PRICE: "operations" "farm_fix_lab_price" 1_200_000 [0, MONEY] 0 "dollars" "Farm Fix Lab (bags of ecstasy).";
    OP_LAB_RATE: "operations" "farm_fix_lab_per_hour" 12.0 [0.1, 1000] 1 "unités par heure de jeu" "Bags of ecstasy it makes while it has supplies.";
    OP_LAB_CAP: "operations" "farm_fix_lab_stock_most" 80 [1, 1000] 0 "unités" "Most bags of ecstasy it holds.";
    OP_LAB_SUPPLY_CAP: "operations" "farm_fix_lab_supplies_most" 80 [1, 1000] 0 "unités" "Most supplies it holds.";
    OP_LAB_SUPPLY_COST: "operations" "farm_fix_lab_supply_price" 250 [0, 1_000_000] 0 "dollars l'unité" "Price of one supply.";
    OP_LAB_UNIT: "operations" "farm_fix_lab_sell_price" 1_000 [0, 1_000_000] 0 "dollars l'unité" "What a buyer pays for one bag of ecstasy, before the distance bonus.";
    OP_DOCK_PRICE: "operations" "palmer_dock_price" 2_000_000 [0, MONEY] 0 "dollars" "Palmer Fishing Dock (kilos of cocaine).";
    OP_DOCK_RATE: "operations" "palmer_dock_per_hour" 12.5 [0.1, 1000] 1 "unités par heure de jeu" "Kilos it makes while it has supplies.";
    OP_DOCK_CAP: "operations" "palmer_dock_stock_most" 100 [1, 1000] 0 "unités" "Most kilos it holds.";
    OP_DOCK_SUPPLY_CAP: "operations" "palmer_dock_supplies_most" 100 [1, 1000] 0 "unités" "Most supplies it holds.";
    OP_DOCK_SUPPLY_COST: "operations" "palmer_dock_supply_price" 330 [0, 1_000_000] 0 "dollars l'unité" "Price of one supply.";
    OP_DOCK_UNIT: "operations" "palmer_dock_sell_price" 1_330 [0, 1_000_000] 0 "dollars l'unité" "What a buyer pays for one kilo, before the distance bonus.";

    UP_TRAILER_BULK: "operation_upgrades" "sunrise_trailer_bulk_supplier" 7_000 [0, MONEY] 0 "dollars" "Sunrise RV Park Trailer: Bulk supplier.";
    UP_TRAILER_PREMIUM: "operation_upgrades" "sunrise_trailer_premium_product" 15_000 [0, MONEY] 0 "dollars" "Sunrise RV Park Trailer: Premium product.";
    UP_TRAILER_STOCKROOM: "operation_upgrades" "sunrise_trailer_bigger_stockroom" 28_500 [0, MONEY] 0 "dollars" "Sunrise RV Park Trailer: Bigger stockroom.";
    UP_GROW_BULK: "operation_upgrades" "weed_grow_bulk_supplier" 18_000 [0, MONEY] 0 "dollars" "Northern Weed Grow: Bulk supplier.";
    UP_GROW_PREMIUM: "operation_upgrades" "weed_grow_premium_product" 36_000 [0, MONEY] 0 "dollars" "Northern Weed Grow: Premium product.";
    UP_GROW_STOCKROOM: "operation_upgrades" "weed_grow_bigger_stockroom" 67_500 [0, MONEY] 0 "dollars" "Northern Weed Grow: Bigger stockroom.";
    UP_WAREHOUSE_BULK: "operation_upgrades" "june_warehouse_bulk_supplier" 38_000 [0, MONEY] 0 "dollars" "June Warehouse: Bulk supplier.";
    UP_WAREHOUSE_PREMIUM: "operation_upgrades" "june_warehouse_premium_product" 76_000 [0, MONEY] 0 "dollars" "June Warehouse: Premium product.";
    UP_WAREHOUSE_STOCKROOM: "operation_upgrades" "june_warehouse_bigger_stockroom" 144_000 [0, MONEY] 0 "dollars" "June Warehouse: Bigger stockroom.";
    UP_LAB_BULK: "operation_upgrades" "farm_fix_lab_bulk_supplier" 60_000 [0, MONEY] 0 "dollars" "Farm Fix Lab: Bulk supplier.";
    UP_LAB_PREMIUM: "operation_upgrades" "farm_fix_lab_premium_product" 120_000 [0, MONEY] 0 "dollars" "Farm Fix Lab: Premium product.";
    UP_LAB_STOCKROOM: "operation_upgrades" "farm_fix_lab_bigger_stockroom" 225_000 [0, MONEY] 0 "dollars" "Farm Fix Lab: Bigger stockroom.";
    UP_DOCK_BULK: "operation_upgrades" "palmer_dock_bulk_supplier" 99_000 [0, MONEY] 0 "dollars" "Palmer Fishing Dock: Bulk supplier.";
    UP_DOCK_PREMIUM: "operation_upgrades" "palmer_dock_premium_product" 200_000 [0, MONEY] 0 "dollars" "Palmer Fishing Dock: Premium product.";
    UP_DOCK_STOCKROOM: "operation_upgrades" "palmer_dock_bigger_stockroom" 375_000 [0, MONEY] 0 "dollars" "Palmer Fishing Dock: Bigger stockroom.";
    BULK_DISCOUNT_PERCENT: "operation_upgrades" "bulk_supplier_discount_percent" 20 [0, 100] 0 "pour cent" "What the bulk supplier takes off the price of supplies.";
    PREMIUM_PERCENT: "operation_upgrades" "premium_product_percent" 10 [0, 400] 0 "pour cent" "What premium product adds to a buyer's price.";
    STOCKROOM_PERCENT: "operation_upgrades" "bigger_stockroom_percent" 25 [0, 400] 0 "pour cent" "What the bigger stockroom adds to the most stock and supplies.";

    AT_SITE_PERCENT: "empire" "sale_at_operation_percent" 60 [0, 100] 0 "pour cent" "A sale at the operation pays this share of a buyer's price.";
    BONUS_PER_KM_PERCENT: "empire" "distance_bonus_percent_per_km" 5 [0, 100] 0 "pour cent" "A buyer pays this much more for each km from the operation (straight line).";
    BONUS_MOST_PERCENT: "empire" "distance_bonus_most_percent" 50 [0, 400] 0 "pour cent" "The most the distance bonus adds.";
    EQUIPMENT_PRICE_PERCENT: "empire" "equipment_price_percent" 30 [0, 400] 0 "pour cent" "An operation's equipment costs this share of the operation's price.";
    EQUIPMENT_RATE_PERCENT: "empire" "equipment_speed_percent" 150 [100, 500] 0 "pour cent" "With equipment an operation makes product at this share of its speed.";
    STAFF_PRICE_PERCENT: "empire" "staff_price_percent" 20 [0, 400] 0 "pour cent" "An operation's staff cost this share of the operation's price.";
    STAFF_ROOM_PERCENT: "empire" "staff_room_percent" 150 [100, 500] 0 "pour cent" "With staff an operation holds this share of its most stock and supplies.";
    SECURITY_PRICE_PERCENT: "empire" "security_price_percent" 15 [0, 400] 0 "pour cent" "An operation's security costs this share of the operation's price.";
    RAID_AFTER_HOURS: "empire" "raid_after_hours" 24 [1, 720] 0 "heures de jeu" "A raid comes when an operation's stock has been full this long (never with security).";
    RAID_PERCENT: "empire" "raid_takes_percent" 25 [0, 100] 0 "pour cent" "The share of the stock a raid takes.";
    HEAT_PERCENT: "empire" "heat_chance_percent" 20 [0, 100] 0 "pour cent" "Chance of a wanted level at a sale to a buyer. Security halves it. 0: never.";
    HEAT_STARS: "empire" "heat_stars" 1 [1, 5] 0 "étoiles" "The wanted level a sale can bring.";

    CLEAR_FIRST_STAR: "bribes" "clear_wanted_one_star" 5_000 [0, 100_000_000] 0 "dollars" "Clear wanted level with one star.";
    CLEAR_STEP_PERCENT: "bribes" "clear_wanted_each_star_percent" 200 [100, 1000] 0 "pour cent" "Each star more costs this share of the price for one star fewer. 200 doubles it; 100 keeps it the same.";
    CLEAR_GRACE_SECONDS: "bribes" "clear_wanted_grace_seconds" 30 [0, 300] 0 "secondes" "After a clear, the police leave you alone this long to get away.";
    LOOK_PRICE: "bribes" "look_away_price" 25_000 [0, MONEY] 0 "dollars" "Police look away.";
    LOOK_MINUTES: "bribes" "look_away_minutes" 5 [1, 60] 0 "minutes réelles" "How long the police look away.";
    ROAD_BASE: "bribes" "clear_road_base_price" 5_000 [0, MONEY] 0 "dollars" "Clear the road: the price before the distance.";
    ROAD_PER_METRE: "bribes" "clear_road_price_per_metre" 10 [0, 100_000] 0 "dollars par mètre" "Clear the road: the price for each metre to your marker (straight line).";
    ROAD_ROUND: "bribes" "clear_road_round_to" 500 [1, 1_000_000] 0 "dollars" "Clear the road: the price is rounded to the nearest multiple of this.";
    ROAD_MOST: "bribes" "clear_road_most_price" 60_000 [0, MONEY] 0 "dollars" "Clear the road: the highest price.";
    ROAD_MIN_METRES: "bribes" "clear_road_min_metres" 100 [10, 10_000] 0 "mètres" "Clear the road: how far away your marker must be at least.";
    ROAD_TIME_SECONDS: "bribes" "clear_road_time_base_seconds" 60 [0, 600] 0 "secondes" "Clear the road: time you get before the distance.";
    ROAD_TIME_SPEED: "bribes" "clear_road_time_metres_per_second" 10 [1, 50] 0 "mètres par seconde" "Clear the road: you get one more second for each this many metres to your marker.";
    ROAD_TIME_MOST: "bribes" "clear_road_time_most_minutes" 10 [1, 30] 0 "minutes réelles" "Clear the road: the most time you get.";

    GUARD_DOORMAN_FEE: "bodyguards" "doorman_fee" 5_000 [0, MONEY] 0 "dollars" "Hire a doorman.";
    GUARD_DOORMAN_WAGE: "bodyguards" "doorman_wage" 250 [0, DAILY] 0 "dollars par jour" "A doorman's wage.";
    GUARD_DETAIL_FEE: "bodyguards" "security_detail_fee" 20_000 [0, MONEY] 0 "dollars" "Hire a security detail.";
    GUARD_DETAIL_WAGE: "bodyguards" "security_detail_wage" 750 [0, DAILY] 0 "dollars par jour" "A security detail's wage.";
    GUARD_CONTRACTOR_FEE: "bodyguards" "private_contractor_fee" 75_000 [0, MONEY] 0 "dollars" "Hire a private contractor.";
    GUARD_CONTRACTOR_WAGE: "bodyguards" "private_contractor_wage" 2_500 [0, DAILY] 0 "dollars par jour" "A private contractor's wage.";

    CE_TIME_SCALE: "criminal_empire" "ce_time_scale" 1.0 [0.1, 100] 1 "fois" "Vitesse de la simulation : 1 suit l'horloge du jeu (une heure de jeu = 5 minutes réelles), 2 va deux fois plus vite.";
    CE_OFFERS: "criminal_empire" "ce_contracts_offered" 3 [1, 6] 0 "contrats" "Nombre de contrats proposés à la fois.";
    CE_PRICE_ELECTRONICS: "criminal_empire" "ce_electronics_unit_price" 450 [0, DAILY] 0 "dollars" "Prime par carton d'électronique livré, avant le bonus de distance.";
    CE_PRICE_AUTO_PARTS: "criminal_empire" "ce_auto_parts_unit_price" 300 [0, DAILY] 0 "dollars" "Prime par caisse de pièces auto livrée.";
    CE_PRICE_FAKES: "criminal_empire" "ce_luxury_fakes_unit_price" 350 [0, DAILY] 0 "dollars" "Prime par sac de contrefaçons de luxe livré.";
    CE_PRICE_ALCOHOL: "criminal_empire" "ce_alcohol_unit_price" 200 [0, DAILY] 0 "dollars" "Prime par caisse d'alcool hors taxe livrée.";
    CE_BONUS_PER_KM: "criminal_empire" "ce_distance_bonus_percent_per_km" 10 [0, 100] 0 "pour cent" "La prime augmente de tant pour chaque km entre le ramassage et la livraison (ligne droite).";
    CE_BONUS_MOST: "criminal_empire" "ce_distance_bonus_most_percent" 100 [0, 400] 0 "pour cent" "Le bonus de distance au plus.";
    CE_TIER1_PAY: "criminal_empire" "ce_tier1_pay_percent" 125 [100, 500] 0 "pour cent" "Prime d'un contrat de palier 1 (fiabilité suffisante), en part de la prime normale.";
    CE_TIER2_PAY: "criminal_empire" "ce_tier2_pay_percent" 150 [100, 500] 0 "pour cent" "Prime d'un contrat de palier 2.";
    CE_TIER1_RELIABILITY: "criminal_empire" "ce_tier1_reliability" 30 [0, 100] 0 "points" "Fiabilité qui débloque les contrats de palier 1 chez un partenaire.";
    CE_TIER2_RELIABILITY: "criminal_empire" "ce_tier2_reliability" 60 [0, 100] 0 "points" "Fiabilité qui débloque les contrats de palier 2.";
    CE_DEADLINE_BASE: "criminal_empire" "ce_deadline_base_hours" 3 [1, 48] 0 "heures de jeu" "Délai d'un contrat : cette base, plus le temps selon la distance.";
    CE_DEADLINE_PER_KM: "criminal_empire" "ce_deadline_hours_per_km" 1.0 [0, 12] 1 "heures de jeu" "Délai ajouté par km entre le ramassage et la livraison.";
    CE_MIN_KM: "criminal_empire" "ce_min_distance_km" 1.0 [0, 20] 1 "km" "Distance minimale entre le ramassage et la livraison d'un contrat.";
    CE_HEAT_PER_DELIVERY: "criminal_empire" "ce_heat_per_delivery" 8 [0, 100] 0 "points" "Chaleur gagnée à chaque livraison (sur 100).";
    CE_HEAT_PER_TIER: "criminal_empire" "ce_heat_per_tier" 2 [0, 100] 0 "points" "Chaleur en plus par palier du contrat livré.";
    CE_HEAT_DECAY: "criminal_empire" "ce_heat_decay_per_day" 5 [0, 100] 0 "points par jour de jeu" "Chaleur perdue chaque jour de jeu.";
    CE_STAR_PERCENT: "criminal_empire" "ce_star_chance_percent" 10 [0, 100] 0 "pour cent" "Chance d'étoiles à une livraison quand tout est calme ; doublée en Surveillance (25+), triplée en Enquête (50+), quadruplée au-delà. 0 : jamais.";
    CE_STARS: "criminal_empire" "ce_stars" 1 [1, 5] 0 "étoiles" "Le niveau de recherche donné à une livraison qui tourne mal.";
    CE_BRIBE_HEAT: "criminal_empire" "ce_contact_heat" 20 [0, 100] 0 "points" "Payer un contact : la chaleur retirée.";
    CE_BRIBE_PRICE: "criminal_empire" "ce_contact_price_per_level" 10_000 [0, MONEY] 0 "dollars" "Payer un contact : le prix, multiplié par le niveau de chaleur (Calme 1, Surveillance 2...). Payé depuis la caisse.";
    CE_RELIABILITY_START: "criminal_empire" "ce_reliability_start" 10 [0, 100] 0 "points" "Fiabilité de départ auprès de chaque partenaire.";
    CE_RELIABILITY_GAIN: "criminal_empire" "ce_reliability_gain" 6 [0, 100] 0 "points" "Fiabilité gagnée par contrat livré à temps.";
    CE_RELIABILITY_LOSS: "criminal_empire" "ce_reliability_loss" 12 [0, 100] 0 "points" "Fiabilité perdue par contrat raté, abandonné ou perdu.";
    CE_CASH_STEP: "criminal_empire" "ce_cash_step" 10_000 [100, MONEY] 0 "dollars" "Le montant des boutons Déposer et Retirer de la page Caisse.";
}

/// Every number's built-in value, in TABLE's order.
pub(crate) fn defaults() -> Vec<f64> {
    TABLE.iter().map(|t| t.default).collect()
}

/// A file read: each number, and one line per fault ("line 14: ...").
#[derive(Debug)]
pub(crate) struct Read {
    pub(crate) values: Vec<f64>,
    pub(crate) faults: Vec<String>,
    /// How many keys the file set (each key once).
    pub(crate) set: usize,
}

/// A number as the file writes it: whole numbers without a point.
fn shown(t: &Tunable, v: f64) -> String {
    if t.decimals == 0 { format!("{}", v as i64) } else { format!("{:.*}", usize::from(t.decimals), v) }
}

/// A line quoted in a fault: control characters as '?', at most 60 chars.
fn quoted(line: &str) -> String {
    let clean: String = line.chars().map(|c| if c.is_control() { '?' } else { c }).collect();
    if clean.chars().count() > 60 { clean.chars().take(57).collect::<String>() + "..." } else { clean }
}

/// The value text of a key as a number: a leading or trailing `$` and the
/// separators `,`, `_` and spaces are allowed ("$850,000", "850 000 $");
/// digits, one point and a sign otherwise.
fn number(text: &str) -> Option<f64> {
    let t: String = text.trim().trim_start_matches('$').trim_end_matches('$').chars().filter(|c| *c != ',' && *c != '_' && !c.is_whitespace()).collect();
    let body = t.strip_prefix(['-', '+']).unwrap_or(&t);
    if body.is_empty() || body == "." || !body.chars().all(|c| c.is_ascii_digit() || c == '.') || body.matches('.').count() > 1 {
        return None;
    }
    t.parse::<f64>().ok().filter(|v| v.is_finite())
}

/// Reads the file's text. Never fails: what it cannot use is a fault and the
/// built-in number stays.
pub(crate) fn parse(text: &str) -> Read {
    let mut values = defaults();
    let mut faults = Vec::new();
    let mut seen: Vec<Option<usize>> = vec![None; TABLE.len()];
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    for (n, raw) in text.split('\n').enumerate() {
        let n = n + 1;
        let line = raw.trim_end_matches('\r');
        let body = line.split('#').next().unwrap_or("").trim();
        if body.is_empty() || body.starts_with(';') {
            continue;
        }
        if body.starts_with('[') {
            if !body.ends_with(']') {
                faults.push(format!("line {n}: '{}' is not a section like [homes]; skipped", quoted(body)));
            }
            continue;
        }
        let Some((key, value)) = body.split_once('=') else {
            faults.push(format!("line {n}: '{}' is not a 'key = number' line; skipped", quoted(body)));
            continue;
        };
        let key = key.trim().to_ascii_lowercase();
        let Some(i) = TABLE.iter().position(|t| t.key == key) else {
            faults.push(format!("line {n}: '{}' is not a key JuiceMarket knows; skipped", quoted(key.as_str())));
            continue;
        };
        let t = &TABLE[i];
        let value = value.trim();
        let Some(mut v) = number(value) else {
            faults.push(format!("line {n}: '{}' is not a number; using {}", quoted(body), shown(t, t.default)));
            continue;
        };
        if t.decimals == 0 && v.fract() != 0.0 {
            faults.push(format!("line {n}: '{}' is not a whole number; using {}", quoted(body), shown(t, t.default)));
            continue;
        }
        let scale = 10f64.powi(i32::from(t.decimals));
        v = (v * scale).round() / scale;
        if v < t.min {
            faults.push(format!("line {n}: '{}' is below {}, the lowest allowed; using {}", quoted(body), shown(t, t.min), shown(t, t.min)));
            v = t.min;
        } else if v > t.max {
            faults.push(format!("line {n}: '{}' is above {}, the highest allowed; using {}", quoted(body), shown(t, t.max), shown(t, t.max)));
            v = t.max;
        }
        if let Some(m) = seen[i] {
            faults.push(format!("line {n}: '{key}' was set on line {m} too; using line {n}"));
        }
        seen[i] = Some(n);
        values[i] = v;
    }
    let set = seen.iter().filter(|s| s.is_some()).count();
    Read { values, faults, set }
}

/// The default file: every number with its text, unit, default and range,
/// in the sections' order.
pub(crate) fn default_file() -> String {
    let mut s = String::new();
    s.push_str("# Les réglages de JuiceMarket.\n");
    s.push_str("#\n");
    s.push_str("# Pour changer un nombre, modifie-le après le signe =. Enregistre le fichier, puis relance le jeu.\n");
    s.push_str("# L'argent est en dollars entiers. Écris 850000, pas 850 000 $ (les deux sont lus). 0 rend un prix gratuit.\n");
    s.push_str("# Un nombre hors de sa plage est ramené à la limite la plus proche.\n");
    s.push_str("# Si une ligne ne peut pas être lue, JuiceMarket utilise sa propre valeur pour cette clé. Le journal du jeu indique la ligne.\n");
    s.push_str("# Pour revenir aux valeurs de JuiceMarket, supprime ce fichier.\n");
    s.push_str("# Les nombres s'appliquent au prochain lancement. Ce que tu possèdes reste à toi.\n");
    for (section, about) in SECTIONS {
        s.push_str(&format!("\n\n[{section}]\n"));
        for l in about.lines() {
            s.push_str(&format!("# {l}\n"));
        }
        for t in TABLE.iter().filter(|t| t.section == *section) {
            s.push_str(&format!("\n# {} Unité : {}. Par défaut : {}. De {} à {}.\n", t.doc, t.unit, shown(t, t.default), shown(t, t.min), shown(t, t.max)));
            s.push_str(&format!("{} = {}\n", t.key, shown(t, t.default)));
        }
    }
    s
}

/// Where the file is looked for.
pub(crate) fn path() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("LARP_PANDAMART_INI") {
        return Some(PathBuf::from(p));
    }
    std::env::current_exe().ok().and_then(|e| e.parent().map(|d| d.join(FILE_NAME)))
}

/// The most fault lines logged; the rest are counted.
const FAULTS_LOGGED: usize = 40;

/// The file read (or the built-in numbers), logged.
#[cfg(not(test))]
fn load() -> Vec<f64> {
    let Some(path) = path() else {
        tracing::info!("config: no folder for {FILE_NAME}; PandaMart uses its own numbers");
        return defaults();
    };
    let bytes = match std::fs::read(&path) {
        Ok(b) => b,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            tracing::info!("config: no {} ({}); PandaMart uses its own numbers", FILE_NAME, path.display());
            return defaults();
        }
        Err(e) => {
            tracing::warn!("config: {} cannot be read ({e}); PandaMart uses its own numbers", path.display());
            return defaults();
        }
    };
    if bytes.len() > 1 << 20 {
        tracing::warn!("config: {} is {} bytes, more than 1 MB; not read; PandaMart uses its own numbers", path.display(), bytes.len());
        return defaults();
    }
    let read = parse(&String::from_utf8_lossy(&bytes));
    for f in read.faults.iter().take(FAULTS_LOGGED) {
        tracing::warn!("config: {f}");
    }
    if read.faults.len() > FAULTS_LOGGED {
        tracing::warn!("config: {} more lines with faults not logged", read.faults.len() - FAULTS_LOGGED);
    }
    let changed: Vec<String> = TABLE.iter().zip(&read.values).filter(|(t, v)| **v != t.default).map(|(t, v)| format!("{} = {} (built in {})", t.key, shown(t, *v), shown(t, t.default))).collect();
    tracing::info!(
        "config: {} read: {} keys set, {} lines with faults, {} numbers differ from the built-in ones: {}",
        path.display(),
        read.set,
        read.faults.len(),
        changed.len(),
        changed.join("; ")
    );
    read.values
}

#[cfg(test)]
fn load() -> Vec<f64> {
    defaults()
}

static VALUES: OnceLock<Vec<f64>> = OnceLock::new();

/// Reads the file now if it is not read yet (the shop's start calls this,
/// so the log shows it in order).
pub(crate) fn init() {
    let _ = VALUES.get_or_init(load);
}

/// The value of `k`.
pub(crate) fn get(k: K) -> f64 {
    debug_assert_eq!(TABLE[k as usize].id, k);
    VALUES.get_or_init(load).get(k as usize).copied().unwrap_or(TABLE[k as usize].default)
}

/// A whole number (money, counts, minutes).
pub(crate) fn int(k: K) -> i64 {
    get(k) as i64
}

/// Dollars: every money range fits a u32.
pub(crate) fn money(k: K) -> u32 {
    get(k).clamp(0.0, f64::from(u32::MAX - 1)) as u32
}

/// A percent as a share: 25 -> 0.25.
pub(crate) fn share(k: K) -> f64 {
    get(k) / 100.0
}

/// `n` and its noun: "1 minute", "15 minutes".
pub(crate) fn count(n: i64, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

/// A small number as a word, as the texts had it ("up to two days");
/// larger ones as numerals.
pub(crate) fn word(n: i64) -> String {
    const WORDS: [&str; 13] = ["zéro", "un", "deux", "trois", "quatre", "cinq", "six", "sept", "huit", "neuf", "dix", "onze", "douze"];
    usize::try_from(n).ok().and_then(|i| WORDS.get(i)).map_or_else(|| n.to_string(), |w| (*w).to_owned())
}

/// A text with the numbers of `home_life` filled in: `{meal}` and
/// `{shower}` become "15 minutes" and "20 minutes" (as configured).
pub(crate) fn fill(text: &str) -> String {
    text.replace("{meal}", &count(int(K::MEAL_MINUTES), "minute", "minutes")).replace("{shower}", &count(int(K::SHOWER_MINUTES), "minute", "minutes"))
}

/// A price in a list row's name, short: "$25k" for whole thousands, else
/// "$7,500" (the rows' names are cut at 31 characters).
pub(crate) fn short_money(v: u32) -> String {
    if v >= 1000 && v % 1000 == 0 { format!("{} k$", v / 1000) } else { crate::shopmoney::money(i64::from(v)) }
}

/// [h, m, s] for the title's ADD_TO_CLOCK_TIME from in-game minutes.
pub(crate) fn clock(minutes: i64) -> [u64; 3] {
    let m = minutes.max(0) as u64;
    [m / 60, m % 60, 0]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_table_is_whole() {
        for (i, t) in TABLE.iter().enumerate() {
            assert_eq!(t.id as usize, i, "{} is out of order", t.key);
            assert!(t.min <= t.default && t.default <= t.max, "{}: default {} outside {}..{}", t.key, t.default, t.min, t.max);
            assert!(SECTIONS.iter().any(|s| s.0 == t.section), "{}: section {} not listed", t.key, t.section);
            assert!(t.key.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_'), "{}: key not plain", t.key);
            assert_eq!(TABLE.iter().filter(|o| o.key == t.key).count(), 1, "{}: key twice", t.key);
            assert!(t.max <= MONEY as f64);
            let scale = 10f64.powi(i32::from(t.decimals));
            assert_eq!((t.default * scale).round() / scale, t.default, "{}: default has more digits than allowed", t.key);
        }
    }

    #[test]
    fn the_default_file_reads_back_as_the_defaults() {
        let text = default_file();
        let r = parse(&text);
        assert!(r.faults.is_empty(), "{:?}", r.faults);
        assert_eq!(r.set, TABLE.len());
        assert_eq!(r.values, defaults());
        // CRLF, a BOM, and LF without a last newline read the same.
        let crlf = format!("\u{feff}{}", text.replace('\n', "\r\n"));
        let r = parse(&crlf);
        assert!(r.faults.is_empty(), "{:?}", r.faults);
        assert_eq!(r.values, defaults());
        let r = parse(text.trim_end());
        assert!(r.faults.is_empty());
        assert_eq!(r.values, defaults());
    }

    #[test]
    fn the_shipped_file_is_the_default_file() {
        // apps\larp\pandamart.ini is what the play folder ships; written by
        // `larp pandamart-ini apps\larp\pandamart.ini` after a change here.
        let shipped = include_str!("../juicemarket.ini").to_owned();
        assert!(shipped.replace("\r\n", "\n") == default_file(), "apps/larp/juicemarket.ini is not the default file: write it again");
    }

    #[test]
    fn french_money_is_read() {
        let r = parse("[homes]\nvice_seven_condo = 900 000 $\npegassi_penthouse = $2,000,000\n");
        assert_eq!(r.values[K::HOME_VICE_SEVEN_CONDO as usize], 900_000.0);
        assert_eq!(r.values[K::HOME_PEGASSI_PENTHOUSE as usize], 2_000_000.0);
    }

    #[test]
    fn rentals_are_read_and_bounded() {
        let r = parse("[rentals]\nrent_key_lento_house = 5000\nresale_percent = 150\n");
        assert_eq!(r.values[K::RENT_KEY_LENTO_HOUSE as usize], 5000.0);
        assert_eq!(r.values[K::RESALE_PERCENT as usize], 100.0);
        assert_eq!(r.values[K::RENT_WAIT_DAYS as usize], 2.0);
        assert_eq!(r.values[K::RENT_PEGASSI_PENTHOUSE as usize], 25_000.0);
    }

    #[test]
    fn a_number_set_is_used_and_the_rest_stay() {
        let r = parse("[homes]\nvice_seven_condo = 900000\n[bribes]\nlook_away_minutes = 7   # longer\nlook_away_price = $30,000\n");
        assert!(r.faults.is_empty(), "{:?}", r.faults);
        assert_eq!(r.set, 3);
        assert_eq!(r.values[K::HOME_VICE_SEVEN_CONDO as usize], 900_000.0);
        assert_eq!(r.values[K::LOOK_MINUTES as usize], 7.0);
        assert_eq!(r.values[K::LOOK_PRICE as usize], 30_000.0);
        assert_eq!(r.values[K::HOME_PEGASSI_PENTHOUSE as usize], 2_500_000.0);
        // The key alone finds it, in any section or none; case does not matter.
        let r = parse("Vice_Seven_Condo=1\n");
        assert_eq!(r.values[K::HOME_VICE_SEVEN_CONDO as usize], 1.0);
        assert!(r.faults.is_empty());
        // Decimals where the key has them.
        let r = parse("sunrise_trailer_per_hour = 9.25\n");
        assert_eq!(r.values[K::OP_TRAILER_RATE as usize], 9.3);
    }

    #[test]
    fn values_are_clamped_to_their_range() {
        let r = parse("vice_seven_condo = -5\nsleep_hours = 99\nheat_stars = 0\nlook_away_price = 99999999999999999999999999\nclear_road_round_to = 0\n");
        assert_eq!(r.faults.len(), 5, "{:?}", r.faults);
        assert_eq!(r.values[K::HOME_VICE_SEVEN_CONDO as usize], 0.0);
        assert_eq!(r.values[K::SLEEP_HOURS as usize], 23.0);
        assert_eq!(r.values[K::HEAT_STARS as usize], 1.0);
        assert_eq!(r.values[K::LOOK_PRICE as usize], MONEY as f64);
        assert_eq!(r.values[K::ROAD_ROUND as usize], 1.0);
        assert!(r.faults[0].starts_with("line 1: 'vice_seven_condo = -5' is below 0"), "{}", r.faults[0]);
        assert!(r.faults[1].contains("above 23"), "{}", r.faults[1]);
    }

    #[test]
    fn bad_lines_keep_the_default_and_say_why() {
        let text = "[homes]\nvice_seven_condo = abc\nno_such_key = 5\njust words\n[broken\nsleep_hours = 7.5\nmeal_minutes =\nlook_away_price = inf\nlook_away_minutes = NaN\ncook = 1e3\nfridge_mid = 1.2.3\n";
        let r = parse(text);
        assert_eq!(r.values, defaults());
        assert_eq!(r.set, 0);
        assert_eq!(r.faults.len(), 10, "{:?}", r.faults);
        assert_eq!(r.faults[0], "line 2: 'vice_seven_condo = abc' is not a number; using 850000");
        assert!(r.faults[1].contains("'no_such_key' is not a key"));
        assert!(r.faults[2].contains("is not a 'key = number' line"));
        assert!(r.faults[3].contains("is not a section"));
        assert!(r.faults[4].contains("is not a whole number; using 8"));
    }

    #[test]
    fn duplicates_use_the_last_line() {
        let r = parse("look_away_price = 1000\nlook_away_price = 2000\n");
        assert_eq!(r.values[K::LOOK_PRICE as usize], 2000.0);
        assert_eq!(r.set, 1);
        assert_eq!(r.faults, vec!["line 2: 'look_away_price' was set on line 1 too; using line 2".to_owned()]);
    }

    #[test]
    fn any_content_is_read_without_a_fault_of_ours() {
        // Empty, only a BOM, only blank lines, garbage bytes, a huge line.
        for text in ["", "\u{feff}", "\n\n\r\n", "\u{0}\u{1}\u{7f}=\u{2}", "=", "= 5", "[", "]", "#", ";x = 1"] {
            let r = parse(text);
            assert_eq!(r.values, defaults(), "{text:?}");
        }
        let garbage: Vec<u8> = (0..20_000u32).map(|i| (i.wrapping_mul(2_654_435_761) >> 13) as u8).collect();
        let r = parse(&String::from_utf8_lossy(&garbage));
        assert_eq!(r.values.len(), TABLE.len());
        let big = format!("vice_seven_condo = {}", "9".repeat(300));
        let r = parse(&big);
        assert_eq!(r.values[K::HOME_VICE_SEVEN_CONDO as usize], MONEY as f64);
        assert!(r.faults[0].len() < 200);
        // Too long for a number at all (no finite value): the default.
        let long = format!("vice_seven_condo = {}", "9".repeat(5000));
        let r = parse(&long);
        assert_eq!(r.values[K::HOME_VICE_SEVEN_CONDO as usize], 850_000.0);
        assert!(r.faults[0].len() < 200);
    }

    #[test]
    fn texts() {
        assert_eq!(count(1, "minute", "minutes"), "1 minute");
        assert_eq!(count(15, "minute", "minutes"), "15 minutes");
        assert_eq!(word(2), "deux");
        assert_eq!(word(1), "un");
        assert_eq!(word(30), "30");
        assert_eq!(fill("Repas : {meal}. Douche : {shower}."), "Repas : 15 minutes. Douche : 20 minutes.");
        assert_eq!(short_money(25_000), "25 k$");
        assert_eq!(short_money(7_500), "7 500 $");
        assert_eq!(short_money(500), "500 $");
        assert_eq!(clock(45), [0, 45, 0]);
        assert_eq!(clock(150), [2, 30, 0]);
    }
}
