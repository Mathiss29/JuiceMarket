//! BuckMe extension: PandaMart can now book up to $1 billion into the
//! player's existing BuckMe account. See shopbuckme.rs. An above-limit
//! change uses the checked cash item under the inventory lock. The notes
//! below describe the original game request route, still used otherwise.
//!
//! The mod's ONE money route (merge of 2026-12-11; first written for the
//! businesses, business engineer, runs 104-109): every payment and every
//! income of the businesses and the drug empire is the title's own add
//! request on `currency_cash` 0x7c407083, processed by the title like any
//! purchase of its own.
//!
//! `currency_cash` has no row in the title's cost table [M, run 104]; the
//! shop's lent cost table (`shop::lend_costs`) gets one for it with two cost
//! records of ours (`lend_cash`): INCOME (a copy of the Sultan's free record,
//! no currency entry: the add gives the count asked for) and CHARGE (a copy
//! of the Sultan's cash record with one currency entry {cash, price + 1},
//! count 1: the title takes price + 1 from the payer stacks and gives $1
//! back). They are made only if the Sultan's cash record reads
//! {currency_cash, 5400}, the price the title charged for a Sultan (run 50),
//! which proves the layout [D: price = entry+4 x count, FUN_141907150; the
//! add gives record+4 x count, FUN_142ed2440]. Otherwise nothing is lent
//! and every payment says so.
//!
//! WHY THIS ROUTE and not the empire's stand-in (in-memory writes of the
//! stacks' counts, runs 180-185): every change of money goes through the
//! title's own request processor, which checks it, applies its own limits
//! (the wallet's $20,000, run 106; the BuckMe account's balance limit, run
//! 109), raises its own notices (the HUD's "+ $1,806", run 109) and keeps its
//! inventory and save bookkeeping as for its own purchases; a refused request
//! changes nothing and says why (a code). The count writes changed the
//! title's objects behind its back (under its command lock, through two
//! title functions called directly), ignored every limit, and only the
//! decrease was proven to reach a save (run 182). Its one advantage, paying
//! from the edited 1,500,000 stacks too, is lost: only the save's own stacks
//! pay (run 30: the edited ones are refused as payers).
//!
//! WHOSE money: the player's, found at run time from the inventory's tree
//! (`purse`: his wallet is the stack the title counts as his carried cash;
//! his accounts are the ones nearer to it than to the other character's
//! wallet), with the accounts measured as Jason's as a logged fallback. The
//! city save's display counts BuckMe (00fc0216, $400,000 at most, run 110),
//! the 33894998 account ($85,000 at most, run 114), the db44180c account (the
//! owner's 667 edited 1,500,000 stacks) and the wallet ($20,000 at most).
//!
//! CHARGES are taken in parts, each part by ONE stack in its own request (a
//! request with two payers was refused in run 114), each stack keeping 1:
//! the save's own stacks and the edited stack the title takes (run 114: one
//! did, d4b2cba1, the one income merges into), fullest first. The title
//! refuses to touch the other edited stacks (code 0xd99ba4c6: another item
//! holds their place, FUN_1408f8460); a stack refused so is marked and its
//! money is then moved, in memory and only for such stacks (the old rule),
//! into the edited stack the title takes, which the next part is charged
//! from by request. So any price up to the displayed total can be paid and
//! the displayed money goes down by exactly the price. A part that fails
//! otherwise ends the charge: what was taken is given back by income, the
//! caller gets the code (`Outcome::why`).
//!
//! INCOME goes into his accounts in turn (BuckMe first): what one does not
//! take (its limit) goes on into the next; what none takes is reported, and
//! each caller keeps it (a business's takings stay to collect; the empire
//! keeps it owed). One job is out at a time.

#[path = "shopbuckme.rs"]
pub(crate) mod buckme;
use crate::modaddr::Addr;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::time::Instant;

use crate::shop::{Item, call, joaat};

const COUNT_WITH_ITEMID: Addr = Addr(0x3e8_a820);
const GUID_FROM_ITEMID: Addr = Addr(0x3e8_a200);
/// The inventory's top item, where its collections and cash hang.
const TOP_ITEM: u32 = 0x48c5_8e62;
const TOP_SLOT: u32 = 0xa121_2100;
/// joaat("currency_cash").
pub(crate) const CASH: u32 = 0x7c40_7083;
/// Drug items the bag test adds: Pills, Cocaine, Weed (loot, carry max 99:
/// run 122).
pub(crate) const BAG_ITEMS: [u32; 7] = [0x8f9d_8cfa, 0xe60d_02f5, 0xbefb_879f, 0xc406_8de5, 0xed5f_ee9f, STASH_BAG, BAG_HOLDER];
/// The "Stash Bag" a character carries drugs in, and the item it sits in
/// [M run 129: the drugs' default placement is the character item's slot
/// 5e21b84f, an item add53a2d there, its slot 2a0de6f6 any item with slot
/// e2f17c38 (the Stash Bag fits 2a0de6f6 and has e2f17c38)].
pub(crate) const STASH_BAG: u32 = 0x8c70_3474;
pub(crate) const BAG_HOLDER: u32 = 0xadd5_3a2d;
/// Our two cost keys for currency_cash (not the title's).
pub(crate) const INCOME_KEY: u32 = joaat(b"larp_business_income");
pub(crate) const CHARGE_KEY: u32 = joaat(b"larp_business_charge");
/// The Sultan's price in cash (run 50).
const SULTAN_PRICE: u32 = 5_400;
/// A request not ended in this time is given up (its outcome read from the
/// cash then).
const TIMEOUT_S: u64 = 30;

/// Set when our cash costs are in the lent table; the address of the
/// CHARGE record's amount (written before each charge).
static CASH_READY: AtomicBool = AtomicBool::new(false);
static CHARGE_AMOUNT_AT: AtomicUsize = AtomicUsize::new(0);

unsafe extern "system" {
    fn GetCurrentProcess() -> isize;
    fn ReadProcessMemory(process: isize, at: usize, to: *mut u8, len: usize, read: *mut usize) -> i32;
}

/// `len` bytes at `at`, or none if any cannot be read.
fn read(at: usize, len: usize) -> Option<Vec<u8>> {
    if at < 0x1_0000 || at >> 47 != 0 || len == 0 || len > 0x10_0000 {
        return None;
    }
    let mut to = vec![0u8; len];
    let mut got = 0usize;
    // SAFETY: writes at most `len` bytes into `to`; fails, not faults.
    let ok = unsafe { ReadProcessMemory(GetCurrentProcess(), at, to.as_mut_ptr(), len, &mut got) };
    (ok != 0 && got == len).then_some(to)
}

fn u16_at(b: &[u8], at: usize) -> u16 {
    b.get(at..at + 2).map_or(0, |c| u16::from_le_bytes([c[0], c[1]]))
}
fn u32_at(b: &[u8], at: usize) -> u32 {
    b.get(at..at + 4).map_or(0, |c| u32::from_le_bytes([c[0], c[1], c[2], c[3]]))
}
fn u64_at(b: &[u8], at: usize) -> u64 {
    b.get(at..at + 8).map_or(0, |c| u64::from_le_bytes(c.try_into().unwrap_or_default()))
}

/// Cash as the mod shows it (juicemarket-logic's format).
pub(crate) fn money(v: i64) -> String {
    juicemarket_logic::money(v)
}

/// Called by `shop::lend_costs` while it builds the longer cost table
/// (before sorting it): the row of `currency_cash` gets our two costs, made
/// from the records of `car`'s row (the Sultan's). Nothing is changed if
/// those records are not as expected.
///
/// # Safety
/// `car` is a row of the title's cost table (its pointer is read).
pub(crate) unsafe fn lend_cash(all: &mut Vec<[u8; 0x28]>, car: [u8; 0x28]) {
    let key_of = |e: &[u8; 0x28]| u32::from_le_bytes([e[0], e[1], e[2], e[3]]);
    let records_at = u64_at(&car, 0x18) as usize;
    let count = usize::from(u16_at(&car, 0x20));
    let Some(records) = read(records_at, count.min(16) * 0x30) else {
        tracing::warn!("money: the Sultan's cost records at {records_at:#x} cannot be read; no cash costs");
        return;
    };
    let record = |key: u32| (0..count.min(16)).map(|i| &records[i * 0x30..(i + 1) * 0x30]).find(|r| u32_at(r, 0) == key);
    let (Some(free), Some(cash)) = (record(crate::shop::FREE_KEY), record(crate::shop::COST_KEY)) else {
        tracing::warn!("money: the Sultan has no free or no cash cost; no cash costs");
        return;
    };
    let entries = read(u64_at(cash, 0x10) as usize, 8).unwrap_or_default();
    let valid = u32_at(free, 4) == 1 && u32_at(cash, 4) == 1 && u16_at(cash, 0x18) >= 1 && u32_at(&entries, 0) == CASH && u32_at(&entries, 4) == SULTAN_PRICE;
    tracing::info!(
        "money: Sultan's free record {:02x?}, cash record {:02x?}, its first entry {:x?}: layout {}",
        free,
        cash,
        &entries,
        if valid { "as expected" } else { "NOT as expected" }
    );
    if !valid {
        return;
    }
    // Our CHARGE record's one currency entry: {currency_cash, amount}.
    let entry: &'static mut [u32; 2] = Box::leak(Box::new([CASH, 0]));
    let mut income = [0u8; 0x30];
    income.copy_from_slice(free);
    income[0..4].copy_from_slice(&INCOME_KEY.to_le_bytes());
    income[0x18..0x1a].copy_from_slice(&0u16.to_le_bytes());
    income[0x28..0x2a].copy_from_slice(&0u16.to_le_bytes());
    let mut charge = [0u8; 0x30];
    charge.copy_from_slice(cash);
    charge[0..4].copy_from_slice(&CHARGE_KEY.to_le_bytes());
    charge[0x10..0x18].copy_from_slice(&(entry.as_ptr() as u64).to_le_bytes());
    charge[0x18..0x1a].copy_from_slice(&1u16.to_le_bytes());
    charge[0x28..0x2a].copy_from_slice(&0u16.to_le_bytes());
    // The title's own records for currency_cash, if it has a row, stay.
    let mut list: Vec<u8> = Vec::new();
    let existing = all.iter().position(|e| key_of(e) == CASH);
    if let Some(i) = existing {
        let at = u64_at(&all[i], 0x18) as usize;
        let n = usize::from(u16_at(&all[i], 0x20));
        if let Some(own) = read(at, n * 0x30) {
            list.extend_from_slice(&own);
        }
    }
    let n = list.len() / 0x30 + 2;
    list.extend_from_slice(&income);
    list.extend_from_slice(&charge);
    let list: &'static mut [u8] = Box::leak(list.into_boxed_slice());
    let mut row = existing.map_or(car, |i| all[i]);
    row[0..4].copy_from_slice(&CASH.to_le_bytes());
    row[0x18..0x20].copy_from_slice(&(list.as_ptr() as u64).to_le_bytes());
    row[0x20..0x22].copy_from_slice(&(n as u16).to_le_bytes());
    match existing {
        Some(i) => all[i] = row,
        None => all.push(row),
    }
    // The drug items and the Stash Bag get the same free record, so the
    // empire puts them in the player's bag by the game's own add request
    // (shopbag.rs); their own only cost is cash. LARP_EMPIRE_BAG=0: not lent.
    if std::env::var("LARP_EMPIRE_BAG").as_deref() != Ok("0") {
        for drug in BAG_ITEMS {
            let existing = all.iter().position(|e| key_of(e) == drug);
            let mut list: Vec<u8> = Vec::new();
            if let Some(i) = existing {
                let at = u64_at(&all[i], 0x18) as usize;
                let n = usize::from(u16_at(&all[i], 0x20));
                if let Some(own) = read(at, n * 0x30) {
                    list.extend_from_slice(&own);
                }
            }
            list.extend_from_slice(&income);
            let n = list.len() / 0x30;
            let list: &'static mut [u8] = Box::leak(list.into_boxed_slice());
            let mut row = existing.map_or(car, |i| all[i]);
            row[0..4].copy_from_slice(&drug.to_le_bytes());
            row[0x18..0x20].copy_from_slice(&(list.as_ptr() as u64).to_le_bytes());
            row[0x20..0x22].copy_from_slice(&(n as u16).to_le_bytes());
            match existing {
                Some(i) => all[i] = row,
                None => all.push(row),
            }
            tracing::info!("money: {drug:08x} has {n} costs now (our free record {INCOME_KEY:#x} added; it had a row: {})", existing.is_some());
        }
    }
    CHARGE_AMOUNT_AT.store(entry.as_ptr() as usize + 4, Ordering::Relaxed);
    CASH_READY.store(true, Ordering::Release);
    tracing::info!("money: currency_cash has {n} costs now ({} of the title's): income {INCOME_KEY:#x}, charge {CHARGE_KEY:#x}", n - 2);
}

/// # Safety
/// As `call`.
unsafe fn find(image: usize, inventory: u32, parent: [u32; 4], id: u32, slot: u32) -> Option<[u32; 4]> {
    let mut key = [0u32; 16];
    key[..4].copy_from_slice(&parent);
    let mut out = [0u32; 64];
    // SAFETY: by contract; both buffers are larger than what the native uses.
    let ok = unsafe { call(image + GUID_FROM_ITEMID, &[u64::from(inventory), key.as_mut_ptr() as u64, u64::from(id), u64::from(slot), out.as_mut_ptr() as u64]) };
    (ok[0] & 0xff != 0 && out[0] == 0x8000_0000).then(|| [out[0], out[1], out[2], out[3]])
}

/// Whether `inventory` is the player's and its top item is there (the
/// inventory is loaded).
///
/// # Safety
/// As `call`.
pub(crate) unsafe fn inventory_ready(image: usize, inventory: u32) -> bool {
    // SAFETY: by contract.
    inventory & 0xffff_fff0 == 0xc000_0000 && inventory >= 0xc000_0002 && unsafe { find(image, inventory, [0; 4], TOP_ITEM, TOP_SLOT) }.is_some()
}

/// The inventory's top item, if it is loaded.
///
/// # Safety
/// As `call`.
pub(crate) unsafe fn top_item(image: usize, inventory: u32) -> Option<[u32; 4]> {
    // SAFETY: by contract.
    unsafe { find(image, inventory, [0; 4], TOP_ITEM, TOP_SLOT) }
}

/// Every cash stack of the inventory.
///
/// # Safety
/// As `call`.
pub(crate) unsafe fn stacks(image: usize, inventory: u32) -> Vec<Item> {
    let mut found = Vec::new();
    // SAFETY: by contract.
    unsafe {
        if let Some(top) = find(image, inventory, [0; 4], TOP_ITEM, TOP_SLOT) {
            crate::shop::cash_items(image, inventory, top, 3, &mut found);
        }
    }
    found
}

/// The stacks that pay (the save's own GUIDs: run 30), fullest first.
pub(crate) fn good(all: &[Item]) -> Vec<Item> {
    let hi = crate::shop::personal_storage()[2];
    let mut g: Vec<Item> = all.iter().copied().filter(|c| c.guid[0] == 0x8000_0000 && c.guid[2] == hi && c.count > 0).collect();
    g.sort_by_key(|c| std::cmp::Reverse(c.count));
    g
}

pub(crate) fn total(all: &[Item]) -> i64 {
    all.iter().map(|c| c.count).sum()
}

/// The accounts the game's money display counts for Jason on the city save
/// [M]: 00fc0216 BuckMe (run 109: "+ $1,806" with the BuckMe icon), db44180c
/// (the 667 edited stacks) and 33894998; their sums are the display's bank
/// figure exactly (runs 181, 185, 110). Used ONLY when the run-time rule
/// (`purse`) finds nothing; logged then.
const KNOWN_ACCOUNTS: [u32; 3] = [0x00fc_0216, 0xdb44_180c, 0x3389_4998];
/// A stack holds at most this much (run 114: an add into a full 1,500,000
/// stack brought $1, into one at 1,499,899 the whole $100).
const STACK_MOST: i64 = 1_500_000;
/// The refusal of a request that touches an item whose place another item
/// holds [D: FUN_1408f8460 writes it when the item found at the operation's
/// place is not the operation's]: run 114, an edited stack other than the one
/// income merges into.
const PLACE_TAKEN: u32 = 0xd99b_a4c6;
/// The title's refusal "paid is not the price" (FUN_142ed29c0).
const PAID_SHORT: u32 = 0xab06_03bc;
/// Our own refusal: not enough money the game can take.
const NOT_ENOUGH: u32 = 0x0e0e_0001;

/// Where the player's money is.
struct Purse {
    /// Exclude guessed account ownership from direct BuckMe changes.
    confirmed: bool,
    /// Where income is added, in turn (one stack per account: an add goes
    /// to its parent and slot): his accounts that hold the save's own
    /// stacks, fullest first, then the others.
    into: Vec<Item>,
    /// Every stack of his money: his accounts' and his wallet.
    mine: Vec<Item>,
    /// His wallet stack.
    wallet: Option<[u32; 4]>,
    /// His wallet stack's count (0: none).
    pocket: i64,
    /// The item id of each account (by parent).
    ids: Vec<([u32; 4], u32)>,
    /// Places (parent, slot) holding 10 stacks or more: the owner's edited
    /// money (667 stacks of one account in one slot, run 114). Stacks the
    /// game makes in a session have a new GUID prefix (run 116: a31965c4),
    /// so a stack is not told by its GUID.
    crowded: Vec<([u32; 4], u32)>,
}

impl Purse {
    fn crowded(&self, c: &Item) -> bool {
        self.crowded.contains(&(c.parent, c.slot))
    }

    /// Where a charge's $1 goes back: the first account for income with
    /// room for it (an account at its most refuses the whole request: run
    /// 111, BuckMe full, state 6).
    fn give_into(&self) -> Option<Item> {
        let room = |c: &Item| {
            let id = self.ids.iter().find(|x| x.0 == c.parent).map_or(0, |x| x.1);
            !self.crowded(c) && cap_of(id).is_none_or(|m| self.account_total(c) + 1 < m)
        };
        self.into.iter().copied().find(room).or_else(|| self.into.first().copied())
    }

    /// What account `c`'s place holds in all.
    fn account_total(&self, c: &Item) -> i64 {
        self.mine.iter().filter(|m| m.parent == c.parent && m.slot == c.slot).map(|m| m.count).sum()
    }
}

/// The most an account's stack holds, where measured: BuckMe 400,000 (run
/// 110), 33894998 85,000 (run 114), an edited stack 1,500,000 (run 114).
fn cap_of(id: u32) -> Option<i64> {
    match id {
        buckme::ID => Some(buckme::NATIVE),
        0x3389_4998 => Some(85_000),
        0xdb44_180c => Some(STACK_MOST),
        _ => None,
    }
}

/// The chain of `guid` and its ancestors, the top first (10 levels at most).
///
/// # Safety
/// As `call`.
unsafe fn ancestors(image: usize, inventory: u32, guid: [u32; 4], cache: &mut Vec<([u32; 4], Option<Item>)>) -> Vec<[u32; 4]> {
    let mut chain = vec![guid];
    let mut at = guid;
    for _ in 0..10 {
        let item = match cache.iter().find(|c| c.0 == at) {
            Some(c) => c.1,
            None => {
                // SAFETY: by contract; the read native.
                let i = unsafe { crate::shop::get_item(image, inventory, at) };
                cache.push((at, i));
                i
            }
        };
        let Some(i) = item else { break };
        if i.parent == [0; 4] {
            break;
        }
        chain.push(i.parent);
        at = i.parent;
    }
    chain.reverse();
    chain
}

fn shared(a: &[[u32; 4]], b: &[[u32; 4]]) -> usize {
    a.iter().zip(b).take_while(|(x, y)| x == y).count()
}

/// The item id of `g`, through `cache`.
///
/// # Safety
/// As `call`.
unsafe fn item_id(image: usize, inventory: u32, g: [u32; 4], cache: &mut Vec<([u32; 4], Option<Item>)>) -> u32 {
    match cache.iter().find(|c| c.0 == g) {
        Some(c) => c.1.map_or(0, |i| i.id),
        None => {
            // SAFETY: by contract.
            let i = unsafe { crate::shop::get_item(image, inventory, g) };
            cache.push((g, i));
            i.map_or(0, |i| i.id)
        }
    }
}

/// The title's own bank figure for the player, the one its money display
/// shows [D: FUN_140b7c910 -> FUN_140b7c940: the counts of currency_cash in
/// the currency buckets 0x545aa73a and 0x3cc9bcdc of the local player's
/// entity, FUN_140b1ef00; each bucket's walk starts at the current
/// character's root, FUN_142eb7690]. The addresses were first seen in a
/// read-only reference's comment and checked in our own decompile (all11-13).
const PLAYER_INFO: Addr = Addr(0xab5_6e38);
const ENTITY_OF: Addr = Addr(0x50a_b0d0);
const BUCKET_COUNT: Addr = Addr(0xb1_ef00);
const BANK_FIGURE: Addr = Addr(0xb7_c910);
const BUCKETS: [u32; 2] = [0x545a_a73a, 0x3cc9_bcdc];
/// Their first bytes in this build (our Ghidra listing).
const PROLOGUES: [(Addr, &[u8]); 3] = [
    (BANK_FIGURE, &[0x48, 0x83, 0xec, 0x28, 0x48, 0x8b, 0x05, 0x1d, 0xa5, 0xfd, 0x09, 0x48]),
    (BUCKET_COUNT, &[0x56, 0x57, 0x53, 0x48, 0x81, 0xec, 0xa0, 0x00, 0x00, 0x00]),
    (ENTITY_OF, &[0x48, 0x83, 0xec, 0x28, 0xe8, 0x17, 0x00, 0x00, 0x00]),
];

/// The player's two bank buckets as the title counts them, or None.
///
/// # Safety
/// As `call`.
pub(crate) unsafe fn shown_bank(image: usize) -> Option<[i64; 2]> {
    type EntityOf = unsafe extern "C" fn(u32) -> usize;
    type BucketCount = unsafe extern "C" fn(usize, u32, u32) -> i64;
    type Lock = unsafe extern "C" fn(usize);
    static OK: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    let ok = *OK.get_or_init(|| {
        let bad: Vec<String> = PROLOGUES.iter().filter(|(at, b)| read(image + *at, b.len()).as_deref() != Some(*b)).map(|(at, _)| format!("{at:#x}")).collect();
        if !bad.is_empty() {
            tracing::warn!("money: the bank figure is not read: this build differs at {bad:?}");
        }
        bad.is_empty()
    });
    if !ok {
        return None;
    }
    let info = read_u64(image + PLAYER_INFO)? as usize;
    if info == 0 {
        return None;
    }
    let handle = read(info + 0x9c, 4).map(|b| u32_at(&b, 0))?;
    // SAFETY: functions of this build with these shapes (checked above);
    // the counts under the command lock, as COUNT_WITH_ITEMID takes them.
    unsafe {
        let entity_of: EntityOf = std::mem::transmute(image + ENTITY_OF);
        let count: BucketCount = std::mem::transmute(image + BUCKET_COUNT);
        let lock: Lock = std::mem::transmute(image + LOCK);
        let unlock: Lock = std::mem::transmute(image + UNLOCK);
        lock(image + COMMAND_LOCK);
        let entity = entity_of(handle);
        let r = (entity != 0).then(|| [count(entity, CASH, BUCKETS[0]), count(entity, CASH, BUCKETS[1])]);
        unlock(image + COMMAND_LOCK);
        r
    }
}

/// Runs 117/129: the primary bucket is under one character's bank holder,
/// the secondary is item 72151ac3. Never drop an alternative on a failed read.
fn bank_pair_matches(primary: u32, secondary: u32, items: &[Option<Item>]) -> Option<bool> {
    let mut holder = None;
    for (i, item) in items.iter().enumerate() {
        if (primary | secondary) >> i & 1 == 0 {
            continue;
        }
        let account = (*item)?;
        if account.id == 0 || account.parent == [0; 4] {
            return None;
        }
        let second = secondary >> i & 1 != 0;
        if second != (account.id == 0x7215_1ac3) {
            return Some(false);
        }
        if !second && *holder.get_or_insert(account.parent) != account.parent {
            return Some(false);
        }
    }
    Some(true)
}

#[test]
fn bank_reload_equal_balances() {
    let account = |id, holder| Some(Item { id, parent: [holder; 4], guid: [0; 4], count: 1, slot: 0 });
    // $1,500,006 + $2: both characters have a $400,000 account, and two accounts hold $2.
    let mut items = [
        account(0x3389_4998, 1), account(buckme::ID, 1), account(0xdb44_180c, 1),
        account(0xa61b_8949, 2), account(0x7215_1ac3, 3),
    ];
    assert_eq!(bank_pair_matches(0b00111, 0b10000, &items), Some(true));
    assert_eq!(bank_pair_matches(0b01101, 0b10000, &items), Some(false));
    assert_eq!(bank_pair_matches(0b10110, 0b00001, &items), Some(false));
    items[3] = None;
    assert_eq!(bank_pair_matches(0b01101, 0b10000, &items), None);
}

/// The accounts that make up the title's bank figure, one bucket at a time:
/// the only choice that matches both buckets exactly. An account counts
/// with all its stacks, or (an account of many stacks in one place) with the
/// one stack the title finds there: run 117, the figure $1,874,952 + $1,900
/// is 33894998 + BuckMe + ONE $1,500,000 edited stack, and the $1,900 stack.
/// None (logged) when the figure cannot be read or no single choice matches.
///
/// # Safety
/// As `call`.
unsafe fn by_bank_figure(image: usize, all: &[Item], parents: &[([u32; 4], u32)], wallet_kind: Option<u32>, cache: &[([u32; 4], Option<Item>)]) -> Option<(Vec<[u32; 4]>, String)> {
    // SAFETY: by contract.
    let [a, b] = unsafe { shown_bank(image) }?;
    // Each account: what it may count for (all its stacks, or one of them).
    let accounts: Vec<([u32; 4], Vec<i64>)> = parents
        .iter()
        .filter(|p| Some(p.1) != wallet_kind)
        .map(|p| {
            let counts: Vec<i64> = all.iter().filter(|c| c.parent == p.0).map(|c| c.count).collect();
            let mut ways = vec![counts.iter().sum::<i64>()];
            if counts.len() > 1 {
                ways.extend(counts.iter().copied());
            }
            ways.sort_unstable();
            ways.dedup();
            (p.0, ways)
        })
        .collect();
    if accounts.len() > 24 {
        return None;
    }
    // Every set of accounts (a bit mask) whose counts can add up to `want`,
    // none of them in `avoid`. Collect one extra result to detect truncation.
    const LIMIT: usize = 16;
    fn find(accounts: &[([u32; 4], Vec<i64>)], at: usize, want: i64, mask: u32, avoid: u32, out: &mut Vec<u32>) {
        if out.len() > LIMIT || want < 0 {
            return;
        }
        if want == 0 {
            out.push(mask);
            return;
        }
        if at == accounts.len() {
            return;
        }
        find(accounts, at + 1, want, mask, avoid, out);
        if avoid >> at & 1 == 0 {
            for w in &accounts[at].1 {
                find(accounts, at + 1, want - w, mask | 1 << at, avoid, out);
            }
        }
    }
    let mut pairs = Vec::new();
    let mut first = Vec::new();
    find(&accounts, 0, a, 0, 0, &mut first);
    if first.len() > LIMIT {
        return None;
    }
    for ma in first {
        let mut second = Vec::new();
        find(&accounts, 0, b, 0, ma, &mut second);
        if second.len() > LIMIT {
            return None;
        }
        pairs.extend(second.into_iter().map(|mb| (ma, mb)));
    }
    let mut picks: Vec<u32> = pairs.iter().map(|&(ma, mb)| ma | mb).collect();
    picks.sort_unstable();
    picks.dedup();
    if picks.len() > 1 {
        let items: Vec<_> = accounts.iter().map(|(g, _)| cache.iter().find(|c| c.0 == *g).and_then(|c| c.1)).collect();
        picks.clear();
        for (ma, mb) in pairs {
            if bank_pair_matches(ma, mb, &items)? && !picks.contains(&(ma | mb)) {
                picks.push(ma | mb);
            }
        }
    }
    let figure = format!("the title's bank figure {} (buckets {} + {})", money(a + b), money(a), money(b));
    static SAID: Mutex<Option<(i64, i64)>> = Mutex::new(None);
    if picks.len() != 1 {
        let mut said = SAID.lock().unwrap_or_else(|e| e.into_inner());
        if *said != Some((a, b)) {
            tracing::warn!("money: {figure}: {} ways to choose the accounts that make it up among {:?}", picks.len(), accounts.iter().map(|x| (format!("{:08x}:{:08x}", x.0[2], x.0[3]), x.1.iter().take(3).collect::<Vec<_>>())).collect::<Vec<_>>());
            *said = Some((a, b));
        }
        return None;
    }
    let m = picks[0];
    let chosen: Vec<[u32; 4]> = accounts.iter().enumerate().filter(|(i, _)| m >> i & 1 == 1).map(|x| x.1 .0).collect();
    let ids: Vec<String> = parents.iter().filter(|p| chosen.contains(&p.0)).map(|p| format!("{:08x}", p.1)).collect();
    Some((chosen, format!("by the bank figure: the title's two bank buckets are the accounts {ids:?}")))
}

/// The player's money, found at run time: his wallet is the stack the title
/// counts as his carried cash (COUNT_WITH_ITEMID); an account is his when
/// its place in the inventory's tree is nearer to his wallet than to any
/// other wallet (another character's: a stack in the same wallet item kind),
/// and nearer than the top item alone. When that finds no account but his
/// wallet's (the tree does not part them), the measured ids
/// (`KNOWN_ACCOUNTS`) are used, logged once; when neither, every stack (the
/// businesses' first rule), logged once.
///
/// # Safety
/// As `call`.
unsafe fn purse(image: usize, inventory: u32, all: &[Item]) -> Purse {
    let hi = crate::shop::personal_storage()[2];
    // SAFETY: by contract, throughout.
    unsafe {
        let pocket = call(image + COUNT_WITH_ITEMID, &[u64::from(inventory), u64::from(CASH), 0])[0] as i64;
        let wallet = all.iter().find(|c| c.count == pocket && c.guid[2] == hi).or_else(|| all.iter().find(|c| c.count == pocket)).copied();
        let mut cache = Vec::new();
        let mut parents: Vec<([u32; 4], u32)> = Vec::new();
        for c in all {
            if !parents.iter().any(|p| p.0 == c.parent) {
                let id = item_id(image, inventory, c.parent, &mut cache);
                parents.push((c.parent, id));
            }
        }
        let mut mine_parents: Vec<[u32; 4]> = Vec::new();
        let mut how = "no wallet found".to_owned();
        // 1. The accounts whose sum is the title's own bank figure.
        let wallet_kind = wallet.map(|w| item_id(image, inventory, w.parent, &mut cache));
        if let Some(found) = by_bank_figure(image, all, &parents, wallet_kind, &cache) {
            how = found.1;
            mine_parents = found.0;
            if let Some(w) = wallet {
                mine_parents.push(w.parent);
            }
        } else if let Some(w) = wallet {
            let wallet_kind = item_id(image, inventory, w.parent, &mut cache);
            let mine_chain = ancestors(image, inventory, w.parent, &mut cache);
            let mut others = Vec::new();
            for c in all.iter().filter(|c| c.parent != w.parent) {
                if item_id(image, inventory, c.parent, &mut cache) == wallet_kind {
                    others.push(ancestors(image, inventory, c.parent, &mut cache));
                }
            }
            for (p, _) in &parents {
                let chain = ancestors(image, inventory, *p, &mut cache);
                let me = shared(&chain, &mine_chain);
                let other = others.iter().map(|o| shared(&chain, o)).max().unwrap_or(1);
                if *p == w.parent || (me > 1 && me > other) {
                    mine_parents.push(*p);
                }
            }
            how = format!("by the inventory's tree from his wallet {:08x}:{:08x} ({} other wallets)", w.guid[2], w.guid[3], others.len());
        }
        let only_wallet = mine_parents.iter().all(|p| wallet.is_some_and(|w| w.parent == *p));
        let only_wallet = only_wallet && !how.starts_with("by the bank figure");
        if only_wallet {
            let known: Vec<[u32; 4]> = parents.iter().filter(|p| KNOWN_ACCOUNTS.contains(&p.1)).map(|p| p.0).collect();
            if known.is_empty() {
                mine_parents = parents.iter().map(|p| p.0).collect();
                how = format!("{how}; nothing parted, so every account (the first rule; fallback)");
            } else {
                mine_parents.extend(known);
                how = format!("{how}; the tree does not part the characters' accounts, so the accounts measured as Jason's (items {KNOWN_ACCOUNTS:08x?}; fallback)");
            }
        }
        let mine: Vec<Item> = all.iter().copied().filter(|c| mine_parents.contains(&c.parent) && c.count > 0).collect();
        let mut places: Vec<(([u32; 4], u32), usize)> = Vec::new();
        for c in &mine {
            match places.iter_mut().find(|x| x.0 == (c.parent, c.slot)) {
                Some(x) => x.1 += 1,
                None => places.push(((c.parent, c.slot), 1)),
            }
        }
        let crowded: Vec<([u32; 4], u32)> = places.iter().filter(|x| x.1 >= 10).map(|x| x.0).collect();
        // Income: one stack per account (not the wallet: it holds $20,000 at
        // most, run 106), the accounts of the save's own stacks first,
        // fullest first.
        let mut accounts: Vec<(Item, i64, bool)> = Vec::new();
        for c in &mine {
            if wallet.is_some_and(|w| w.parent == c.parent) {
                continue;
            }
            let own = !crowded.contains(&(c.parent, c.slot));
            match accounts.iter_mut().find(|a| a.0.parent == c.parent && a.0.slot == c.slot) {
                Some(a) => {
                    a.1 += c.count;
                    a.2 &= own;
                }
                None => accounts.push((*c, c.count, own)),
            }
        }
        accounts.sort_by_key(|a| (std::cmp::Reverse(a.2), std::cmp::Reverse(a.1)));
        static LOGGED: Mutex<String> = Mutex::new(String::new());
        let mut logged = LOGGED.lock().unwrap_or_else(|e| e.into_inner());
        if *logged != how {
            tracing::info!(
                "money: the player's money found {how}: {} stacks, {} in all; accounts for income in turn {:?}",
                mine.len(),
                money(total(&mine)),
                accounts.iter().map(|a| (format!("{:08x}:{:08x}", a.0.parent[2], a.0.parent[3]), a.1)).collect::<Vec<_>>()
            );
            *logged = how;
        }
        // With no account (the earliest save, run 118: $427 in the wallet and
        // no bank), income goes into the wallet's place.
        let mut into: Vec<Item> = accounts.into_iter().map(|a| a.0).collect();
        if into.is_empty() {
            into.extend(wallet);
        }
        Purse { confirmed: !only_wallet, into, mine, wallet: wallet.map(|w| w.guid), pocket: wallet.map_or(0, |w| w.count), ids: parents, crowded }
    }
}

/// The add request for `count` of currency_cash with our cost `cost`, put
/// beside `best` (a stack: its parent and slot), paid by `payers` (none:
/// nothing paid).
///
/// # Safety
/// As `call`.
unsafe fn cash_request(image: usize, inventory: u32, count: u32, cost: u32, best: Option<Item>, payers: &[[u32; 4]]) -> Result<u64, String> {
    let Some(best) = best else {
        return Err("Aucun compte bancaire trouvé. Rien n'a été prélevé.".into());
    };
    let request_struct = crate::shop::add_struct_paid(CASH, count, best.parent, best.slot, cost, payers);
    // SAFETY: by contract; the struct is ours and lives on.
    let request = unsafe { call(image + crate::shop::ADD_REQUEST, &[u64::from(inventory), request_struct as u64]) }[0] & 0xffff_ffff;
    tracing::info!(
        "money: add request {request:#x}: {count} of currency_cash, cost {}, into {:08x}:{:08x} slot {:08x} (beside stack {:08x}:{:08x} of {}), paid by {}",
        if cost == CHARGE_KEY { "CHARGE" } else { "INCOME" },
        best.parent[2],
        best.parent[3],
        best.slot,
        best.guid[2],
        best.guid[3],
        best.count,
        if payers.is_empty() { "none".to_owned() } else { payers.iter().map(|g| format!("{:08x}:{:08x}", g[2], g[3])).collect::<Vec<_>>().join(", ") }
    );
    if request == 0 { Err("Le jeu a refusé le paiement. Rien n'a été prélevé.".into()) } else { Ok(request) }
}

/// A charge of `price` paid by `payer` (one stack), $1 of it given back
/// beside `into`.
///
/// # Safety
/// As `call`; the cash costs are lent.
unsafe fn charge_request(image: usize, inventory: u32, price: u32, into: Option<Item>, payer: [u32; 4]) -> Result<u64, String> {
    let at = CHARGE_AMOUNT_AT.load(Ordering::Relaxed);
    if at == 0 {
        return Err("Les paiements ne sont pas encore prêts. Réessaie dans un instant.".into());
    }
    // SAFETY: our leaked entry; the title reads it while processing this request.
    unsafe {
        *(at as *mut u32) = price + 1;
        cash_request(image, inventory, 1, CHARGE_KEY, into, &[payer])
    }
}

/// A test's own add request on currency_cash (shopprobe.rs): `count` with
/// our cost `charge` (Some(price): CHARGE taking price + 1) or INCOME
/// (None), beside stack `into`, paid by `payers`. The request id.
///
/// # Safety
/// As `start`.
pub(crate) unsafe fn raw_request(image: usize, inventory: u32, count: u32, charge: Option<u32>, into: Item, payers: &[[u32; 4]]) -> Result<u64, String> {
    // SAFETY: by contract, throughout.
    unsafe {
        if !lent(image) {
            return Err("no cash costs".into());
        }
        let cost = match charge {
            Some(price) => {
                let at = CHARGE_AMOUNT_AT.load(Ordering::Relaxed);
                if at == 0 {
                    return Err("no charge record".into());
                }
                *(at as *mut u32) = price + 1;
                CHARGE_KEY
            }
            None => INCOME_KEY,
        };
        cash_request(image, inventory, if charge.is_some() { 1 } else { count }, cost, Some(into), payers)
    }
}

/// The state and refusal code of request `id`, or None when its record is
/// gone (the title's two lookups, as `shop::request_state`).
///
/// # Safety
/// As `call`.
pub(crate) unsafe fn request_end(image: usize, inventory: u32, id: u64) -> Option<(i32, u32)> {
    // SAFETY: the title's two lookups, which only read; on a script thread.
    unsafe {
        let inventories = *((image + Addr(0xa92_2bd8)) as *const usize);
        let find_inventory: extern "C" fn(usize, u32) -> usize = std::mem::transmute(image + Addr(0xb4_4d50));
        let find_request: extern "C" fn(usize, u32) -> usize = std::mem::transmute(image + Addr(0xc3_8260));
        let inv = find_inventory(inventories, inventory);
        if inv == 0 {
            return None;
        }
        let record = find_request(*((inv + 0x10) as *const usize), id as u32);
        (record != 0).then(|| (*((record + 0xec) as *const i32), *((record + 0xc) as *const u32)))
    }
}

// The old rule, for the stacks the title refuses to touch (PLACE_TAKEN)
// only: their money is moved in memory, under the title's command lock, into
// a stack of the same money the title does take (the empire's stand-in wallet
// of runs 180-185). The total does not change; the price is then taken from
// that stack by request.

/// The inventories (`*(image+0xa922bd8)`), FUN_140b44d50(that, id) -> the
/// inventory object, its item map at +0x10, and FUN_145416470(map, key*)
/// -> the item object [D: FUN_143ea7e90]: +0x18 count (i64), +0x38 the
/// definition (+8 its item id).
const INVENTORIES: Addr = Addr(0xa92_2bd8);
const FIND_INVENTORY: Addr = Addr(0xb4_4d50);
const FIND_ITEM: Addr = Addr(0x541_6470);
const FIND_ITEM_PROLOGUE: [u8; 14] = [0x48, 0x83, 0x3a, 0x00, 0x74, 0x18, 0x48, 0x83, 0x7a, 0x08, 0x00, 0x49, 0x89, 0xd0];
const COMMAND_LOCK: Addr = Addr(0xaad_44e0);
const LOCK: Addr = Addr(0x4b40);
const UNLOCK: Addr = Addr(0x4d9_dab0);

fn read_u64(at: usize) -> Option<u64> {
    read(at, 8).map(|b| u64_at(&b, 0))
}

/// This build, and the title function called directly, are what the
/// offsets are for.
fn checked(image: usize) -> bool {
    static OK: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *OK.get_or_init(|| {
        let names = crate::shopnames::build_check(image);
        let find = read(image + FIND_ITEM, FIND_ITEM_PROLOGUE.len()).as_deref() == Some(&FIND_ITEM_PROLOGUE[..]);
        if names.is_err() || !find {
            tracing::warn!("money: the count writes are off: build {names:?}, item lookup as expected {find}");
        }
        names.is_ok() && find
    })
}

/// The title's object of cash stack `s`, if it is what it should be: its id
/// is currency_cash and its count the one the inventory native read.
///
/// # Safety
/// As `call`.
unsafe fn cash_object(image: usize, inventory: u32, s: &Item) -> Option<usize> {
    unsafe { cell_for_cash(image, inventory, s, None) }
}

/// Verify the currency, identity and starting balance under one command
/// lock. Only a verified BuckMe transaction supplies a replacement count.
unsafe fn cell_for_cash(image: usize, inventory: u32, s: &Item, replacement: Option<i64>) -> Option<usize> {
    type FindInventory = unsafe extern "C" fn(usize, u32) -> usize;
    type FindItem = unsafe extern "C" fn(usize, *const u64) -> usize;
    type Lock = unsafe extern "C" fn(usize);
    if !checked(image) {
        return None;
    }
    // The lookup's key [D: FUN_1410ff7b0]: the GUID's words as two u64s.
    let key = [u64::from(s.guid[0]) << 32 | u64::from(s.guid[1]), u64::from(s.guid[2]) << 32 | u64::from(s.guid[3])];
    // SAFETY: functions of this build with these shapes (`checked`); the lock
    // as the natives take it.
    unsafe {
        let inventories = read_u64(image + INVENTORIES)? as usize;
        if inventories == 0 {
            return None;
        }
        let lock: Lock = std::mem::transmute(image + LOCK);
        let unlock: Lock = std::mem::transmute(image + UNLOCK);
        let find_inventory: FindInventory = std::mem::transmute(image + FIND_INVENTORY);
        let find_item: FindItem = std::mem::transmute(image + FIND_ITEM);
        lock(image + COMMAND_LOCK);
        let inv = find_inventory(inventories, inventory);
        let map = if inv == 0 { 0 } else { read_u64(inv + 0x10).unwrap_or(0) as usize };
        let obj = if map == 0 { 0 } else { find_item(map, key.as_ptr()) };
        let ok = obj != 0 && obj.is_multiple_of(8)
            && read_u64(obj + 0x38).and_then(|p| read((p as usize).checked_add(8)?, 4))
                .is_some_and(|b| u32_at(&b, 0) == CASH)
            && read_u64(obj + 0x18) == Some(s.count as u64);
        if ok && let Some(value) = replacement {
            ((obj + 0x18) as *mut i64).write_volatile(value);
        }
        unlock(image + COMMAND_LOCK);
        ok.then_some(obj)
    }
}

/// Moves `amount` from the refused stacks `from` (each kept at 1 at least)
/// into stack `to` (kept under `cap`), in memory, under the command lock.
/// With no `from`, the amount is added (a refund that no account took).
/// What was moved.
///
/// # Safety
/// As `call`.
unsafe fn move_value(image: usize, inventory: u32, to: &Item, cap: i64, from: &[Item], amount: i64) -> i64 {
    type Lock = unsafe extern "C" fn(usize);
    let amount = amount.min(cap - 1 - to.count).max(0);
    // SAFETY: by contract.
    let Some(target) = (unsafe { cash_object(image, inventory, to) }) else {
        tracing::warn!("money: the stack {:08x}:{:08x} to move value into is not as expected; nothing moved", to.guid[2], to.guid[3]);
        return 0;
    };
    let mut plan = Vec::new();
    let mut left = amount;
    if from.is_empty() {
        left = 0;
    }
    for s in from {
        if left == 0 {
            break;
        }
        let take = (s.count - 1).max(0).min(left);
        if take == 0 {
            continue;
        }
        // SAFETY: by contract.
        let Some(obj) = (unsafe { cash_object(image, inventory, s) }) else { continue };
        plan.push((obj, s.count, s.count - take, *s));
        left -= take;
    }
    let moved = amount - left;
    if moved == 0 {
        return 0;
    }
    let mut done = false;
    // SAFETY: each object was found and checked just now on this thread;
    // the count cell is the i64 at +0x18 the read native returns.
    unsafe {
        let lock: Lock = std::mem::transmute(image + LOCK);
        let unlock: Lock = std::mem::transmute(image + UNLOCK);
        lock(image + COMMAND_LOCK);
        let cell = (target + 0x18) as *mut i64;
        if cell.read_volatile() == to.count && plan.iter().all(|p| ((p.0 + 0x18) as *const i64).read_volatile() == p.1) {
            for &(obj, _, becomes, _) in &plan {
                ((obj + 0x18) as *mut i64).write_volatile(becomes);
            }
            cell.write_volatile(to.count + moved);
            done = true;
        }
        unlock(image + COMMAND_LOCK);
    }
    if !done {
        tracing::warn!("money: the counts changed under the move; nothing moved");
        return 0;
    }
    tracing::info!(
        "money: {} moved in memory into {:08x}:{:08x} ({} -> {}) from stacks the title refuses to touch: {}",
        money(moved),
        to.guid[2],
        to.guid[3],
        to.count,
        to.count + moved,
        plan.iter().map(|p| format!("{:08x}:{:08x} {} -> {}", p.3.guid[2], p.3.guid[3], p.1, p.2)).collect::<Vec<_>>().join(", ")
    );
    moved
}

/// A refund that no account took in full: the rest written into the
/// player's edited stacks that have room (the old rule; they are where a
/// charge of that size took it from).
///
/// # Safety
/// As `call`.
unsafe fn put_back(image: usize, inventory: u32, rest: i64, id: u64) -> i64 {
    // SAFETY: by contract, throughout.
    unsafe {
        let all = stacks(image, inventory);
        let p = purse(image, inventory, &all);
        let mut targets: Vec<Item> = p.mine.iter().copied().filter(|c| p.crowded(c) && c.count < STACK_MOST).collect();
        targets.sort_by_key(|c| c.count);
        let mut left = rest;
        for c in targets {
            if left == 0 {
                break;
            }
            left -= move_value(image, inventory, &c, STACK_MOST + 1, &[], left.min(STACK_MOST - c.count));
        }
        if left > 0 {
            tracing::warn!("money: #{id}: {} of a refund found no room in the edited stacks", money(left));
        } else {
            tracing::info!("money: #{id}: {} of a refund put back into the edited stacks", money(rest));
        }
        rest - left
    }
}

/// What is asked of the title.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Ask {
    /// Take this much.
    Charge(u32),
    /// Give this much.
    Income(u32),
}

/// How a request ended.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Outcome {
    pub(crate) ask: Ask,
    /// The record's last state (5 done, 6 refused), none if it was gone.
    pub(crate) state: Option<i32>,
    pub(crate) code: u32,
    /// All cash before and after.
    pub(crate) before: i64,
    pub(crate) after: i64,
}

impl Outcome {
    pub(crate) fn delta(&self) -> i64 {
        self.after - self.before
    }

    /// The title took the price exactly.
    pub(crate) fn charged(&self) -> bool {
        matches!(self.ask, Ask::Charge(p) if self.delta() == -i64::from(p)) && self.state != Some(6)
    }

    /// The title took something (not exactly the price: a fault to report).
    pub(crate) fn charged_some(&self) -> bool {
        matches!(self.ask, Ask::Charge(_)) && self.delta() < 0
    }

    /// What came in of an income, 0 up to the amount asked.
    pub(crate) fn paid_in(&self) -> i64 {
        match self.ask {
            Ask::Income(a) => self.delta().clamp(0, i64::from(a)),
            Ask::Charge(_) => 0,
        }
    }

    /// Why a charge failed, for the player.
    pub(crate) fn why(&self) -> String {
        match self.code {
            NOT_ENOUGH => "pas assez d'argent".into(),
            0 => "le jeu n'a pas répondu".into(),
            // The code is in the log.
            _ => "le jeu a refusé le paiement".into(),
        }
    }
}

/// A charge under way: taken in parts, each part by one stack.
struct Plan {
    /// For a mixed purchase, settle this only after the native part succeeds.
    deferred: Option<(Item, i64)>,
    price: i64,
    paid: i64,
    /// The part out: its stack and amount.
    part: Option<(Item, i64)>,
    /// Edited stacks this charge may still try (each try that is refused
    /// costs a request).
    tries: u32,
    /// The parts taken: (stack, amount), for a refund in place.
    taken: Vec<(Item, i64)>,
}

enum Work {
    /// `fail`: a refund of a charge that failed so (its ask, state, code):
    /// the job ends with that.
    Income { next: Vec<Item>, fail: Option<(Ask, Option<i32>, u32)> },
    Charge(Plan),
    /// A charge that failed is given back: the failure's state and code.
    Refund { state: Option<i32>, code: u32 },
}

struct Job {
    id: u64,
    who: &'static str,
    ask: Ask,
    inventory: u32,
    request: u64,
    /// All cash before the first request, and before this one.
    before: i64,
    before_this: i64,
    since: Instant,
    work: Work,
}

static JOB: Mutex<Option<Job>> = Mutex::new(None);
static DONE: Mutex<Vec<(u64, Outcome, Instant)>> = Mutex::new(Vec::new());
static NEXT_ID: AtomicU64 = AtomicU64::new(1);
/// How many requests have ended (modsave samples the state after each).
static ENDED: AtomicU64 = AtomicU64::new(0);
/// This session: the stacks the title refused to touch (PLACE_TAKEN), and the
/// edited stacks it did take a part from.
static FROZEN: Mutex<Vec<[u32; 4]>> = Mutex::new(Vec::new());
static TAKES: Mutex<Vec<[u32; 4]>> = Mutex::new(Vec::new());
/// Stacks of other accounts the title refused to touch this session: not
/// asked again.
static SKIP: Mutex<Vec<[u32; 4]>> = Mutex::new(Vec::new());

/// No request out and no outcome waiting for its owner: money and the
/// owners' state agree now.
pub(crate) fn idle() -> bool {
    // An outcome nobody took within 2 s (its owner let it go: a load) does
    // not count.
    JOB.try_lock().is_ok_and(|j| j.is_none()) && DONE.try_lock().is_ok_and(|d| d.iter().all(|x| x.2.elapsed().as_secs() >= 2))
}

/// How many requests have ended so far.
pub(crate) fn ended() -> u64 {
    ENDED.load(Ordering::Acquire)
}

/// Our two costs are in the table (lent now if not yet).
///
/// # Safety
/// As `call`.
unsafe fn lent(image: usize) -> bool {
    if !CASH_READY.load(Ordering::Acquire) {
        // SAFETY: by contract (the database is loaded: the player has an inventory).
        unsafe { crate::shop::lend_costs(image) };
    }
    CASH_READY.load(Ordering::Acquire)
}

/// Our cost records are lent (lent now if not yet), for a test's own requests.
///
/// # Safety
/// As `call`.
pub(crate) unsafe fn raw_ready(image: usize) -> bool {
    // SAFETY: by contract.
    unsafe { lent(image) }
}

/// The next part of a charge: its request, stack and amount, or why none
/// can be made. `tries` counts the edited stacks this charge may still try.
///
/// # Safety
/// As `call`.
unsafe fn next_part(image: usize, inventory: u32, remaining: i64, tries: &mut u32, deferred: Option<(Item, i64)>) -> Result<(u64, Item, i64), String> {
    // SAFETY: by contract, throughout.
    unsafe {
        let all = stacks(image, inventory);
        let mut p = purse(image, inventory, &all);
        if let Some((reserved, _)) = deferred {
            p.mine.retain(|c| c.guid != reserved.guid);
            p.into.retain(|c| c.guid != reserved.guid);
        }
        let into = p.give_into();
        let frozen = FROZEN.lock().unwrap_or_else(|e| e.into_inner()).clone();
        let skip = SKIP.lock().unwrap_or_else(|e| e.into_inner()).clone();
        let takes = TAKES.lock().unwrap_or_else(|e| e.into_inner()).clone();
        let edited = |c: &Item| p.crowded(c);
        let id_of = |c: &Item| p.ids.iter().find(|x| x.0 == c.parent).map_or(0, |x| x.1);
        // How much more a stack may hold: an edited stack the title takes up
        // to 1,500,000; another account up to its measured most, less 1 for
        // the charge's $1 (an account over its most refuses every request:
        // run 117, BuckMe at $1,499,999, code 0x59cd03f1).
        let room = |c: &Item| {
            if edited(c) {
                if takes.contains(&c.guid) { STACK_MOST - 1 - c.count } else { 0 }
            } else {
                cap_of(id_of(c)).map_or(0, |m| m - 2 - p.account_total(c))
            }
        };
        // An edited stack not tried yet: the last in the inventory's order
        // first (run 114's payable one was).
        let untried = p.mine.iter().rev().copied().find(|c| edited(c) && c.count >= 3 && !frozen.contains(&c.guid) && !takes.contains(&c.guid));
        let send = |c: Item, tries: &mut u32| -> Result<(u64, Item, i64), String> {
            if edited(&c) && !takes.contains(&c.guid) {
                *tries = tries.saturating_sub(1);
            }
            // A charge takes amount + 1 and gives $1 back as a stack of its
            // own: the paying stack keeps 1 (an emptied stack is deleted by
            // the title, run 116).
            let amount = remaining.min(c.count - 2);
            let r = charge_request(image, inventory, amount as u32, into, c.guid)?;
            Ok((r, c, amount))
        };
        // 1. The one edited stack the title takes (which one differs from
        //    session to session: runs 114-117), tried a few times a session.
        if !p.mine.iter().any(|c| takes.contains(&c.guid)) && *tries > 0 {
            if let Some(c) = untried {
                return send(c, tries);
            }
        }
        // 2. The stacks the title takes, fullest first. Not the wallet: the
        //    title refuses it as a named payer (run 116, code 0xc9ba8f18).
        let mut usable: Vec<Item> = p.mine.iter().copied().filter(|c| c.count >= 3 && Some(c.guid) != p.wallet && !frozen.contains(&c.guid) && !skip.contains(&c.guid) && (!edited(c) || takes.contains(&c.guid))).collect();
        usable.sort_by_key(|c| std::cmp::Reverse(c.count));
        if let Some(c) = usable.first().copied() {
            return send(c, tries);
        }
        // 3. Those are spent: money of the edited stacks the title does not
        //    take is moved in memory into a stack it takes, within that
        //    stack's limit (the old rule, for those stacks only), and the
        //    part is taken from there by request.
        let mut sources: Vec<Item> = p.mine.iter().copied().filter(|c| edited(c) && !takes.contains(&c.guid) && c.count >= 3).collect();
        sources.sort_by_key(|c| std::cmp::Reverse(c.count));
        let target = p.mine.iter().copied().filter(|c| Some(c.guid) != p.wallet && !skip.contains(&c.guid) && room(c) > 0).max_by_key(|c| room(c));
        let have: i64 = p.mine.iter().map(|c| (c.count - 2).max(0)).sum();
        let (Some(to), false) = (target, sources.is_empty()) else {
            // 4. The wallet, by the title's own choice of payer (a request
            //    naming no payer takes the wallet, run 114; naming it is
            //    refused, run 116).
            if p.pocket - 2 >= remaining && !skip.contains(&p.wallet.unwrap_or_default()) {
                let w = p.mine.iter().copied().find(|c| Some(c.guid) == p.wallet).expect("the wallet is among his stacks");
                let at = CHARGE_AMOUNT_AT.load(Ordering::Relaxed);
                *(at as *mut u32) = remaining as u32 + 1;
                let r = cash_request(image, inventory, 1, CHARGE_KEY, into.or(Some(w)), &[])?;
                return Ok((r, w, remaining));
            }
            return Err(format!("Pas assez d'argent. Il te manque {}.", money((remaining - have).max(1))));
        };
        let want = room(&to).min((remaining + 2 - to.count).max(1));
        let moved = move_value(image, inventory, &to, to.count + room(&to) + 1, &sources, want.max(1));
        if moved == 0 {
            return Err("Le jeu a refusé le paiement.".into());
        }
        let to = Item { count: to.count + moved, ..to };
        send(to, tries)
    }
}

/// Asks the title for `ask` on behalf of `who` (for the log); the ticket to
/// collect the outcome with ([`take`]), or why not (nothing asked then).
///
/// # Safety
/// On the hook's script thread, inside a native call; `inventory` is the
/// player's.
pub(crate) unsafe fn start(image: usize, inventory: u32, ask: Ask, who: &'static str) -> Result<u64, String> {
    let mut job = JOB.lock().unwrap_or_else(|e| e.into_inner());
    if job.is_some() {
        return Err("Un autre paiement est en cours. Réessaie dans un instant.".into());
    }
    // SAFETY: by contract, throughout.
    unsafe {
        if !lent(image) {
            return Err("Les paiements ne sont pas encore prêts. Réessaie dans un instant.".into());
        }
        let all = stacks(image, inventory);
        let before = total(&all);
        let mut p = purse(image, inventory, &all);
        let mut deferred = None;
        // The sleep nudge has to use a native request to trigger its save.
        if who != "a save after sleeping" && let Some(c) = buckme::account(&p) {
            if let Some(delta) = buckme::change(c.count, ask) {
                match ask {
                    Ask::Income(0) | Ask::Charge(0) => {}
                    Ask::Income(_) if delta == 0 => return Err("Ton compte BuckMe est plein.".into()),
                    Ask::Charge(price) if -delta < i64::from(price) => deferred = Some((c, delta)),
                    _ => {
                        if !buckme::apply(image, inventory, c, delta) {
                            return Err("Impossible de vérifier ton solde BuckMe. Réessaie.".into());
                        }
                        let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
                        let after = before + delta;
                        let outcome = Outcome { ask, state: Some(5), code: 0, before, after };
                        tracing::info!("money: #{id} for {who} ended: {ask:?} via BuckMe, cash {} -> {} ({})",
                            money(before), money(after), money(delta));
                        remember_outcome(id, outcome);
                        return Ok(id);
                    }
                }
            }
            p.into.sort_by_key(|item| item.guid != c.guid);
        }
        let (request, work) = match ask {
            Ask::Income(0) => return Err("Rien à payer.".into()),
            // A price of $0 (pandamart.ini can set one): done at once, as a
            // charge taken exactly; nothing is asked of the title.
            Ask::Charge(0) => {
                let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
                tracing::info!("money: #{id} for {who}: a price of $0; nothing taken");
                remember_outcome(id, Outcome { ask, state: Some(5), code: 0, before, after: before });
                return Ok(id);
            }
            Ask::Income(amount) => {
                let r = cash_request(image, inventory, amount, INCOME_KEY, p.into.first().copied(), &[])?;
                (r, Work::Income { next: p.into.iter().skip(1).copied().collect(), fail: None })
            }
            Ask::Charge(price) => {
                let have: i64 = p.mine.iter().map(|c| (c.count - 2).max(0)).sum();
                if have < i64::from(price) {
                    return Err(format!("Pas assez d'argent. Il te manque {}.", money(i64::from(price) - have)));
                }
                // Tries for the one edited stack the title takes (a refusal
                // costs one request, 30 ms); without it the money goes through
                // BuckMe within its limit.
                let mut tries = 2;
                let price = i64::from(price) + deferred.map_or(0, |(_, delta)| delta);
                let (r, payer, amount) = next_part(image, inventory, price, &mut tries, deferred)?;
                (r, Work::Charge(Plan { deferred, price, paid: 0, part: Some((payer, amount)), tries, taken: Vec::new() }))
            }
        };
        let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
        tracing::info!("money: #{id} for {who}: {ask:?} asked (request {request:#x}); cash before {}", money(before));
        *job = Some(Job { id, who, ask, inventory, request, before, before_this: before, since: Instant::now(), work });
        Ok(id)
    }
}

/// The outcome of ticket `id` once the request has ended.
pub(crate) fn take(id: u64) -> Option<Outcome> {
    let mut done = DONE.lock().unwrap_or_else(|e| e.into_inner());
    let i = done.iter().position(|d| d.0 == id)?;
    Some(done.remove(i).1)
}

/// What a job does after one of its requests ended.
enum Next {
    Settled(i64),
    /// Another request is out.
    Sent(u64),
    /// The job is over: its final state and code.
    Over(Option<i32>, u32),
}

/// After a charge's part ended: the next part, or the end, or the refund
/// of what was taken when it cannot be finished.
///
/// # Safety
/// As `call`.
unsafe fn charge_next(image: usize, job: &mut Job, this: i64, state: Option<i32>, code: u32) -> Next {
    let (id, inventory) = (job.id, job.inventory);
    let Work::Charge(plan) = &mut job.work else { return Next::Over(state, code) };
    let (payer, amount) = plan.part.take().expect("a part is out");
    let failed: Option<u32> = if this == -amount {
        plan.paid += amount;
        plan.taken.push((payer, amount));
        // Remembered: a stack the title takes (what matters for the owner's
        // crowded stacks; harmless for the others).
        let mut t = TAKES.lock().unwrap_or_else(|e| e.into_inner());
        if !t.contains(&payer.guid) {
            t.push(payer.guid);
        }
        None
    } else if this == 0 && state == Some(6) {
        // Refused, nothing moved: not asked again this session. An edited
        // stack's money is then moved by the old rule (`next_part`).
        // SAFETY: by contract.
        let crowded = unsafe { purse(image, inventory, &stacks(image, inventory)) }.crowded(&payer);
        tracing::info!("money: #{id}: the title will not touch stack {:08x}:{:08x} (code {code:#x}{}){}", payer.guid[2], payer.guid[3], if code == PLACE_TAKEN { ": another item holds its place" } else { "" }, if crowded { "; its money is left to the old rule" } else { "; not asked again" });
        if crowded {
            FROZEN.lock().unwrap_or_else(|e| e.into_inner()).push(payer.guid);
        } else {
            SKIP.lock().unwrap_or_else(|e| e.into_inner()).push(payer.guid);
        }
        None
    } else {
        tracing::warn!("money: #{id}: the part of {} from {:08x}:{:08x} failed: state {state:?} code {code:#x}, cash moved {}", money(amount), payer.guid[2], payer.guid[3], money(this));
        plan.paid += (-this).max(0);
        Some(if code == 0 { PAID_SHORT } else { code })
    };
    let remaining = plan.price - plan.paid;
    let failed = match failed {
        Some(c) => Some(c),
        None if remaining == 0 => {
            if let Some((c, delta)) = plan.deferred {
                // SAFETY: the original inventory and exact count must still match.
                if unsafe { buckme::apply(image, inventory, c, delta) } {
                    return Next::Settled(delta);
                }
                // Credit the entire native part back if BuckMe changed.
                Some(PAID_SHORT)
            } else {
                return Next::Over(Some(5), 0);
            }
        }
        // SAFETY: by contract.
        None => match unsafe { next_part(image, inventory, remaining, &mut plan.tries, plan.deferred) } {
            Ok((r, c, a)) => {
                plan.part = Some((c, a));
                tracing::info!("money: #{id}: {} of {} taken; the next part, {}, from {:08x}:{:08x}", money(plan.paid), money(plan.price), money(a), c.guid[2], c.guid[3]);
                return Next::Sent(r);
            }
            Err(why) => {
                tracing::warn!("money: #{id}: {why}");
                Some(NOT_ENOUGH)
            }
        },
    };
    let code = failed.unwrap_or(PAID_SHORT);
    let paid = plan.paid;
    let taken = std::mem::take(&mut plan.taken);
    job.work = Work::Refund { state: Some(6), code };
    if paid <= 0 {
        return Next::Over(Some(6), code);
    }
    // Given back in memory where it was taken, each stack within its limit
    // (run 117: a part put back into BuckMe after money had been moved into
    // it took BuckMe over its $400,000); the rest into the edited stacks it
    // came from (the old rule); only what has no room by an income request.
    let mut rest = paid;
    // SAFETY: by contract.
    let now = unsafe { stacks(image, inventory) };
    // SAFETY: by contract.
    let p = unsafe { purse(image, inventory, &now) };
    for (s, a) in taken {
        if let Some(c) = now.iter().find(|c| c.guid == s.guid) {
            let id_of = p.ids.iter().find(|x| x.0 == c.parent).map_or(0, |x| x.1);
            let room = if p.crowded(c) { STACK_MOST - c.count } else { cap_of(id_of).map_or(a, |m| m - 1 - p.account_total(c)) };
            let put = a.min(room).max(0);
            if put > 0 {
                // SAFETY: by contract.
                rest -= unsafe { move_value(image, inventory, c, c.count + put + 1, &[], put) };
            }
        }
    }
    if rest > 0 {
        // SAFETY: by contract.
        rest -= unsafe { put_back(image, inventory, rest, id) };
    }
    tracing::info!("money: #{id}: {} of the {} taken put back in memory", money(paid - rest), money(paid));
    if rest <= 0 {
        return Next::Over(Some(6), code);
    }
    job.work = Work::Income { next: p.into.iter().skip(1).copied().collect(), fail: Some((job.ask, Some(6), code)) };
    job.ask = Ask::Income(rest as u32);
    job.before = job.before - rest;
    // SAFETY: by contract.
    match unsafe { cash_request(image, inventory, rest as u32, INCOME_KEY, p.into.first().copied(), &[]) } {
        Ok(r) => {
            tracing::info!("money: #{id}: the other {} is given back by income", money(rest));
            Next::Sent(r)
        }
        Err(e) => {
            tracing::warn!("money: #{id}: {} taken could not be given back: {e}", money(rest));
            Next::Over(Some(6), code)
        }
    }
}

/// On every call of the shop's hook while a request is out: its end (its
/// record is gone a moment after it ends, so it is looked at on every call),
/// and the job's next request if it has one.
///
/// # Safety
/// As [`start`].
pub(crate) unsafe fn tick(image: usize) {
    let Ok(mut guard) = JOB.try_lock() else { return };
    let Some(job) = guard.as_mut() else { return };
    // SAFETY: by contract.
    let end = unsafe { request_end(image, job.inventory, job.request) };
    let timed_out = job.since.elapsed().as_secs() >= TIMEOUT_S;
    let (state, code) = match end {
        Some((st, _)) if st != 5 && st != 6 && !timed_out => return,
        Some((st, code)) => (Some(st), code),
        None => (None, 0),
    };
    // SAFETY: by contract.
    let after = total(&unsafe { stacks(image, job.inventory) });
    let this = after - job.before_this;
    let charging = matches!(job.work, Work::Charge(_));
    let next = match &mut job.work {
        // SAFETY: by contract.
        _ if charging => unsafe { charge_next(image, job, this, state, code) },
        Work::Income { next, fail } => {
            let fail = *fail;
            let Ask::Income(amount) = job.ask else { return };
            let rest = i64::from(amount) - (after - job.before).clamp(0, i64::from(amount));
            if rest > 0 && !next.is_empty() {
                tracing::info!(
                    "money: #{} came in short (state {state:?} code {code:#x}: this account took {}, {} of {} so far); the rest {} goes on into the next account",
                    job.id,
                    money(this),
                    money(after - job.before),
                    money(i64::from(amount)),
                    money(rest)
                );
                let into = next.remove(0);
                // SAFETY: by contract.
                match unsafe { cash_request(image, job.inventory, rest as u32, INCOME_KEY, Some(into), &[]) } {
                    Ok(r) => Next::Sent(r),
                    Err(e) => {
                        tracing::warn!("money: #{}: the rest not sent on: {e}", job.id);
                        Next::Over(state, code)
                    }
                }
            } else {
                if rest > 0 && (job.who.contains("refund") || fail.is_some()) {
                    // SAFETY: by contract.
                    unsafe { put_back(image, job.inventory, rest, job.id) };
                }
                match fail {
                    Some((ask, st, c)) => {
                        job.ask = ask;
                        Next::Over(st, c)
                    }
                    None => Next::Over(state, code),
                }
            }
        }
        Work::Refund { state, code } => {
            // What no account took back is put back into the edited stacks
            // (where it can only have come from), in memory.
            let rest = job.before - after;
            if rest > 0 {
                // SAFETY: by contract.
                unsafe { put_back(image, job.inventory, rest, job.id) };
            }
            Next::Over(*state, *code)
        }
        Work::Charge(_) => Next::Over(state, code),
    };
    let (state, code, after) = match next {
        Next::Sent(r) => {
            job.request = r;
            job.before_this = after;
            job.since = Instant::now();
            return;
        }
        Next::Settled(delta) => (Some(5), 0, after + delta),
        Next::Over(state, code) => (state, code, after),
    };
    let job = guard.take().expect("a job is out");
    drop(guard);
    let o = Outcome { ask: job.ask, state, code, before: job.before, after };
    tracing::info!(
        "money: #{} for {} ended: {:?}, state {state:?} code {code:#x}{}, cash {} -> {} ({})",
        job.id,
        job.who,
        job.ask,
        if timed_out { " (timed out)" } else { "" },
        money(o.before),
        money(o.after),
        money(o.delta())
    );
    remember_outcome(job.id, o);
}

fn remember_outcome(id: u64, outcome: Outcome) {
    let mut done = DONE.lock().unwrap_or_else(|e| e.into_inner());
    if done.len() >= 16 {
        done.remove(0);
    }
    done.push((id, outcome, Instant::now()));
    ENDED.fetch_add(1, Ordering::AcqRel);
}

/// The phone app's money line (shopphone.rs): the player's money as the
/// one payment rule sees it (`purse`: his accounts and his wallet; what
/// every purchase pays from), and of it what the save's own stacks hold
/// (the ones that can pay: run 30).
///
/// # Safety
/// As `call`.
pub(crate) unsafe fn phone_money(image: usize, inventory: u32) -> (i64, i64) {
    // SAFETY: by contract.
    let all = unsafe { stacks(image, inventory) };
    // SAFETY: by contract.
    let purse = unsafe { purse(image, inventory, &all) };
    // The game's money display shows his accounts' stacks, all of them,
    // without the wallet (FINDINGS run 117: the display adds all 667 edited
    // stacks; the title's own bank walk, `shown_bank`, counts one a place).
    let wallet = purse.wallet.and_then(|w| purse.mine.iter().find(|c| c.guid == w)).map_or(0, |c| c.count);
    (total(&purse.mine) - wallet, total(&good(&purse.mine)))
}
