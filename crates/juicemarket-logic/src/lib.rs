//! JuiceMarket's sums and save lines (rent, resale), kept free of the game
//! so they can be tested anywhere.

/// One in-game day, in the game clock's seconds.
pub const DAY: i64 = 86_400;

/// One home's rental: rented or not, when its rent was last collected (game
/// clock seconds) and money owed to the player that is not paid yet.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Rental {
    pub rented: bool,
    pub last: i64,
    pub pending: u32,
}

/// The rent waiting at game second `now`: `per_day` a day since `last`, at
/// most `cap_days` days of it; 0 when the clock is at or before `last`.
pub fn rent_due(per_day: u32, last: i64, now: i64, cap_days: i64) -> u32 {
    if now <= last {
        return 0;
    }
    let per_day = i64::from(per_day);
    let earned = per_day.saturating_mul(now - last) / DAY;
    let cap = per_day.saturating_mul(cap_days.max(0));
    u32::try_from(earned.clamp(0, cap)).unwrap_or(u32::MAX)
}

/// What a sale gives back: `percent` of `price`, rounded down.
pub fn resale(price: u32, percent: u32) -> u32 {
    let v = u64::from(price) * u64::from(percent.min(100)) / 100;
    u32::try_from(v).unwrap_or(u32::MAX)
}

/// The rent has been paid up to `now`.
pub fn collected(r: &mut Rental, now: i64) {
    r.last = now;
}

/// The save line of home `key`: `r <key> <rented 0/1> <last> <pending>`;
/// none when there is nothing to keep.
pub fn save_line(key: u32, r: &Rental) -> Option<String> {
    (r.rented || r.pending > 0).then(|| format!("r {key:08x} {} {} {}", u8::from(r.rented), r.last, r.pending))
}

/// A save line's words after `r`; none when they cannot be read.
pub fn parse_line(words: &[&str]) -> Option<(u32, Rental)> {
    let [key, rented, last, pending, ..] = words else { return None };
    let key = u32::from_str_radix(key, 16).ok()?;
    let rented = match *rented {
        "0" => false,
        "1" => true,
        _ => return None,
    };
    Some((key, Rental { rented, last: last.parse().ok()?, pending: pending.parse().ok()? }))
}

/// The rentals of a fixed list of homes, by key.
#[derive(Clone, Debug, Default)]
pub struct Book {
    homes: Vec<(u32, Rental)>,
}

impl Book {
    pub fn new(keys: &[u32]) -> Self {
        Self { homes: keys.iter().map(|&k| (k, Rental::default())).collect() }
    }

    pub fn get(&self, key: u32) -> Option<Rental> {
        self.homes.iter().find(|h| h.0 == key).map(|h| h.1)
    }

    pub fn get_mut(&mut self, key: u32) -> Option<&mut Rental> {
        self.homes.iter_mut().find(|h| h.0 == key).map(|h| &mut h.1)
    }

    /// One line per home with something to keep, in the list's order.
    pub fn save_lines(&self) -> Vec<String> {
        self.homes.iter().filter_map(|(k, r)| save_line(*k, r)).collect()
    }

    /// Every home back to nothing, then each line's home (words after `r`)
    /// that is on the list; other lines are skipped.
    pub fn restore<'a, I, W>(&mut self, lines: I)
    where
        I: IntoIterator<Item = W>,
        W: AsRef<[&'a str]>,
    {
        for h in &mut self.homes {
            h.1 = Rental::default();
        }
        for w in lines {
            if let Some((key, r)) = parse_line(w.as_ref()) {
                if let Some(slot) = self.get_mut(key) {
                    *slot = r;
                }
            }
        }
    }
}

/// Cash as the mod shows it, the French way: "7 000 $" (a plain space
/// between thousands: the game's and the phone's fonts both have it).
pub fn money(v: i64) -> String {
    let s = v.unsigned_abs().to_string();
    let mut out = String::new();
    for (n, c) in s.chars().enumerate() {
        if n > 0 && (s.len() - n) % 3 == 0 {
            out.push(' ');
        }
        out.push(c);
    }
    format!("{}{out} $", if v < 0 { "-" } else { "" })
}

/// The words of the game's prompt for an action line (shophud.rs): the
/// verb and at most what it acts on, as the game's own prompts. Amounts,
/// counts and names stay out of it:
///   "Entrer dans <maison>", "Sortir de <maison>"  -> "Entrer", "Sortir"
///   "Récupérer 8 336 $ (The Vault)"               -> "Récupérer l'argent"
///   "Déposer 100 000 $", "Retirer 1 000 $"         -> "Déposer l'argent", "Retirer l'argent"
///   "Charger 30 sachets de weed (jusqu'à ...)"      -> "Charger weed"
///   "Vendre les 24 pilules ici pour 9 000 $"       -> "Vendre pilules ici"
///   three words or fewer with no number stay as they are.
pub fn prompt_words(action: &str) -> String {
    let words: Vec<&str> = action.split_whitespace().collect();
    let Some(&verb) = words.first() else { return String::new() };
    let rest = &words[1..];
    let numeric = |w: &str| w.starts_with('$') || w.chars().next().is_some_and(|c| c.is_ascii_digit());
    if matches!(verb, "Entrer" | "Sortir") {
        return verb.to_owned();
    }
    if words.len() <= 3 && !words.iter().any(|w| numeric(w)) {
        return action.trim().to_owned();
    }
    if rest.first().is_some_and(|w| numeric(w)) && matches!(verb, "Récupérer" | "Déposer" | "Retirer") {
        return format!("{verb} l'argent");
    }
    let mut kept: Vec<&str> = Vec::new();
    for &w in rest {
        let lower = w.to_lowercase();
        if w.starts_with('(') || matches!(lower.as_str(), "pour" | "à" | "au" | "chez" | "depuis") {
            break;
        }
        if numeric(w) || matches!(lower.as_str(), "le" | "la" | "les" | "l'" | "un" | "une" | "des" | "du" | "de" | "d'") {
            continue;
        }
        kept.push(w);
    }
    let here = kept.last() == Some(&"ici");
    if here {
        kept.pop();
    }
    let mut out = verb.to_owned();
    if let Some(noun) = kept.last() {
        out.push(' ');
        out.push_str(noun);
    }
    if here {
        out.push_str(" ici");
    }
    out
}

/// A move of the phone app's cursor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dir {
    Up,
    Down,
    Left,
    Right,
}

/// The cursor in a grid of `n` cells, `cols` a row, after a move: left and
/// right stay in the row, up and down change row, and it never leaves the
/// grid (a missing cell of the last row: its last cell).
pub fn grid_move(at: usize, n: usize, cols: usize, dir: Dir) -> usize {
    if n == 0 || cols == 0 {
        return 0;
    }
    let at = at.min(n - 1);
    let (row, col) = (at / cols, at % cols);
    let rows = n.div_ceil(cols);
    let to = match dir {
        Dir::Left if col > 0 => at - 1,
        Dir::Right if col + 1 < cols && at + 1 < n => at + 1,
        Dir::Up if row > 0 => at - cols,
        Dir::Down if row + 1 < rows => (at + cols).min(n - 1),
        _ => at,
    };
    to.min(n - 1)
}

/// The facts shown as chips on an item's page: the rent a day first, then
/// "label : value" lines, three at most.
pub fn chips(states: &[(String, String)], per_day: Option<&str>) -> Vec<String> {
    per_day.map(str::to_owned).into_iter().chain(states.iter().map(|(l, v)| format!("{l} : {v}"))).take(3).collect()
}

/// The page's main button: the first enabled one.
pub fn main_action(enabled: &[bool]) -> Option<usize> {
    enabled.iter().position(|&e| e)
}

/// The phone app's screens, for the key bar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Screen {
    Home,
    List { tabs: bool },
    Sheet { buy: bool },
}

/// The key bar at the foot of a screen.
pub fn hints(screen: Screen) -> &'static str {
    match screen {
        Screen::Home => "A Ouvrir · B Fermer",
        Screen::List { tabs: true } => "A Voir · B Retour · LB/RB Rayon",
        Screen::List { tabs: false } => "A Voir · B Retour",
        Screen::Sheet { buy: true } => "A Acheter · B Retour",
        Screen::Sheet { buy: false } => "A Choisir · B Retour",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const K: u32 = 0x2bfc_1c7d;

    #[test]
    fn rent_after_one_day() { assert_eq!(rent_due(3500, 0, DAY, 2), 3500); }
    #[test]
    fn rent_is_capped() { assert_eq!(rent_due(3500, 0, 10 * DAY, 2), 7000); }
    #[test]
    fn half_day_is_half() { assert_eq!(rent_due(3500, 0, DAY / 2, 2), 1750); }
    #[test]
    fn clock_going_back_gives_zero() { assert_eq!(rent_due(3500, 1000, 10, 2), 0); }
    #[test]
    fn collect_twice_pays_once() {
        let mut r = Rental { rented: true, last: 0, pending: 0 };
        let t = 3 * DAY;
        assert_eq!(rent_due(3500, r.last, t, 2), 7000);
        collected(&mut r, t);
        assert_eq!(rent_due(3500, r.last, t, 2), 0);
    }
    #[test]
    fn resale_70() {
        assert_eq!(resale(350_000, 70), 245_000);
        assert_eq!(resale(1, 70), 0);
        assert_eq!(resale(u32::MAX, 100), u32::MAX);
    }
    #[test]
    fn line_round_trip() {
        let r = Rental { rented: true, last: 1_797_200_000, pending: 0 };
        let line = save_line(K, &r).unwrap();
        assert_eq!(line, "r 2bfc1c7d 1 1797200000 0");
        let words: Vec<&str> = line.split_whitespace().skip(1).collect();
        assert_eq!(parse_line(&words), Some((K, r)));
    }
    #[test]
    fn pending_payout_survives_save() {
        let r = Rental { rented: false, last: 5, pending: 1200 };
        let line = save_line(K, &r).unwrap();
        let words: Vec<&str> = line.split_whitespace().skip(1).collect();
        assert_eq!(parse_line(&words), Some((K, r)));
    }
    #[test]
    fn nothing_to_keep() { assert_eq!(save_line(K, &Rental::default()), None); }
    #[test]
    fn money_groups_thousands() {
        assert_eq!(money(7000), "7 000 $");
        assert_eq!(money(1_234_567), "1 234 567 $");
        assert_eq!(money(-45), "-45 $");
        assert_eq!(money(0), "0 $");
    }
    #[test]
    fn book_saves_only_what_matters() {
        let mut b = Book::new(&[0x10, 0x20, 0x30]);
        b.get_mut(0x20).unwrap().rented = true;
        b.get_mut(0x30).unwrap().pending = 99;
        assert_eq!(b.save_lines(), vec!["r 00000020 1 0 0".to_owned(), "r 00000030 0 0 99".to_owned()]);
    }
    #[test]
    fn book_restore_resets_then_reads() {
        let mut b = Book::new(&[0x10, 0x20]);
        b.get_mut(0x10).unwrap().rented = true;
        b.restore([vec!["00000020", "1", "500", "0"], vec!["deadbeef", "1", "1", "1"], vec!["junk"]]);
        assert_eq!(b.get(0x10), Some(Rental::default()));
        assert_eq!(b.get(0x20), Some(Rental { rented: true, last: 500, pending: 0 }));
        assert_eq!(b.get(0xdead_beef), None);
    }
    #[test]
    fn prompt_words_in_french() {
        assert_eq!(prompt_words("Entrer dans Key Lento House"), "Entrer");
        assert_eq!(prompt_words("Sortir de Key Lento House"), "Sortir");
        assert_eq!(prompt_words("Récupérer 8 336 $ (The Vault)"), "Récupérer l'argent");
        assert_eq!(prompt_words("Déposer 100 000 $"), "Déposer l'argent");
        assert_eq!(prompt_words("Retirer 1 000 000 $"), "Retirer l'argent");
        assert_eq!(prompt_words("Charger 30 sachets de weed (jusqu'à 5 000 $)"), "Charger weed");
        assert_eq!(prompt_words("Vendre les 24 pilules ici pour 9 000 $"), "Vendre pilules ici");
        assert_eq!(prompt_words("Dormir et sauvegarder"), "Dormir et sauvegarder");
        assert_eq!(prompt_words("Faire du sport"), "Faire du sport");
        assert_eq!(prompt_words(""), "");
    }
    #[test]
    fn grid_moves_in_2_columns() {
        assert_eq!(grid_move(0, 6, 2, Dir::Right), 1);
        assert_eq!(grid_move(1, 6, 2, Dir::Down), 3);
        assert_eq!(grid_move(4, 6, 2, Dir::Up), 2);
        assert_eq!(grid_move(1, 6, 2, Dir::Left), 0);
    }
    #[test]
    fn grid_never_leaves() {
        assert_eq!(grid_move(1, 6, 2, Dir::Right), 1);
        assert_eq!(grid_move(5, 6, 2, Dir::Down), 5);
        assert_eq!(grid_move(3, 5, 2, Dir::Down), 4);
        assert_eq!(grid_move(0, 0, 2, Dir::Down), 0);
        assert_eq!(grid_move(0, 6, 2, Dir::Up), 0);
        assert_eq!(grid_move(9, 6, 2, Dir::Up), 3);
    }
    #[test]
    fn chips_keep_three() {
        let s = |a: &str, b: &str| (a.to_owned(), b.to_owned());
        let states = [s("Places de garage", "2"), s("Statut", "Louée"), s("Véhicules garés", "1"), s("Gardes", "3")];
        assert_eq!(chips(&states, Some("3 500 $ / jour")), vec!["3 500 $ / jour", "Places de garage : 2", "Statut : Louée"]);
        assert_eq!(chips(&states[..1], None), vec!["Places de garage : 2"]);
        assert_eq!(chips(&[], None), Vec::<String>::new());
    }
    #[test]
    fn main_action_none() {
        assert_eq!(main_action(&[false, false]), None);
        assert_eq!(main_action(&[false, true]), Some(1));
        assert_eq!(main_action(&[]), None);
    }
    #[test]
    fn hints_texts() {
        assert_eq!(hints(Screen::Home), "A Ouvrir · B Fermer");
        assert_eq!(hints(Screen::List { tabs: true }), "A Voir · B Retour · LB/RB Rayon");
        assert_eq!(hints(Screen::List { tabs: false }), "A Voir · B Retour");
        assert_eq!(hints(Screen::Sheet { buy: true }), "A Acheter · B Retour");
        assert_eq!(hints(Screen::Sheet { buy: false }), "A Choisir · B Retour");
    }
    #[test]
    fn bad_lines_are_ignored() {
        assert_eq!(parse_line(&["zz"]), None);
        assert_eq!(parse_line(&[]), None);
        assert_eq!(parse_line(&["2bfc1c7d", "x", "1", "0"]), None);
    }
}
