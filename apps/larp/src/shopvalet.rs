//! The valet opens the chosen vehicle's Request page in My Vehicles.
//! The player confirms the game's delivery fee there. The game handles
//! the driver, the personal vehicle and its garage slot (run 781).

use crate::modaddr::Addr;
use larp_hle::settings::shop as menu;
use std::sync::{LazyLock, Mutex};

const INVENTORY_ID_FROM_PED: Addr = Addr(0x3e8_a2d0);
const COUNT_WITH_ITEMID: Addr = Addr(0x3e8_a820);
const FIRST: u32 = menu::valet::FIRST;

// The catalogue uses a spec item id. My Vehicles builds one row per
// vehicle and passes the low half of the model hash (run 655).
static VEHICLES: LazyLock<Vec<(u32, u64)>> = LazyLock::new(|| {
    include_str!("vehicles.tsv")
        .lines()
        .filter_map(|line| {
            let (key, name) = line.split_once('\t')?;
            let item = u32::from_str_radix(key.trim_start_matches("0x"), 16).ok()?;
            Some((item, crate::shoprooms::mm3(&name.trim().to_ascii_lowercase())))
        })
        .collect()
});

/// The full model key for matching a physical vehicle with its spec item.
pub(crate) fn vehicle_model(key: u32) -> Option<u64> {
    VEHICLES.iter().find(|v| v.0 == key).map(|v| v.1)
}

pub(crate) fn action_key(key: u32) -> Option<u32> {
    VEHICLES.iter().position(|v| v.0 == key).map(|i| FIRST + i as u32)
}

pub(crate) fn vehicle_key(action: u32) -> Option<u32> {
    VEHICLES.get(action.checked_sub(FIRST)? as usize).map(|v| v.0)
}

pub(crate) fn live(key: u32) -> menu::Live {
    menu::Live {
        button: Some("Call valet".into()),
        lines: vec!["Check the vehicle and your delivery credits in My Vehicles. Choose Request to confirm.".into()],
        disabled: action_key(key).is_none() || !crate::modsave::ready(),
        ..Default::default()
    }
}

static REQUEST: Mutex<Option<(u32, u64)>> = Mutex::new(None);

pub(crate) fn ask(key: u32) {
    if !crate::modsave::ready() || !menu::phone_app().0 || menu::screen() != menu::Screen::Home {
        menu::status("Open JuiceMarket on your phone to call the valet.");
        return;
    }
    *REQUEST.lock().unwrap_or_else(|e| e.into_inner()) = Some((key, crate::modsave::generation()));
}

/// # Safety
/// Called on the shop's script hook, as for shop::call.
pub(crate) unsafe fn tick(image: usize, original: usize) {
    let Ok(mut request) = REQUEST.try_lock() else { return };
    let Some((key, generation)) = request.take() else { return };
    drop(request);
    let Some(model) = vehicle_model(key).map(|m| m as u32) else { return };
    if !crate::modsave::ready() || generation != crate::modsave::generation() || image == 0 || original == 0 {
        return;
    }
    // SAFETY: the hook supplies both handlers. As in shopphone::live_tick,
    // read the player's current inventory rather than trust an old row.
    let count = unsafe {
        let me = crate::shop::call(original, &[]);
        if me[0] == 0 && me[1] == 0 {
            return;
        }
        let inventory = crate::shop::call(image + INVENTORY_ID_FROM_PED, &[me[0], me[1]])[0] as u32;
        if !crate::shopmoney::inventory_ready(image, inventory) {
            return;
        }
        crate::shop::call(image + COUNT_WITH_ITEMID, &[u64::from(inventory), u64::from(key), 0])[0] as i64
    };
    if count <= 0 {
        menu::status("This vehicle is no longer in My Vehicles.");
    } else if menu::valet::begin(model) {
        tracing::info!("valet: spec {key:#x}, model {model:#x}, owned {count}. Opening My Vehicles for the player to confirm.");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn valet_actions_are_distinct_from_vehicle_and_property_items() {
        assert!(!VEHICLES.is_empty());
        for &(key, _) in VEHICLES.iter() {
            let action = action_key(key).unwrap();
            assert_eq!(vehicle_key(action), Some(key));
            assert_eq!(vehicle_key(key), None);
            assert!(!crate::shop::HOUSES.contains(&action));
        }
        assert_eq!(vehicle_key(FIRST + VEHICLES.len() as u32), None);
    }
}
