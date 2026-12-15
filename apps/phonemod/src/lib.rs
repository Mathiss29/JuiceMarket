//! The phone mod as a DLL for a loader's mods folder. Stock LARP loads every
//! `.asi` and `.dll` in its `mods` folders with `LoadLibraryW` before it maps
//! the title, and gives a mod nothing else (phone-mod\PATCH.md 1.3). This DLL
//! starts a thread, waits for the title, finds every address the mod uses in
//! whatever exe the user has (crates\modsig), and runs the mod's own files,
//! the same files larp compiles in (apps\larp\src), with `larp_hle`,
//! `larp_loader` and `larp_gpu` given by the DLL's stand-ins.

// The mod's files carry test switches and probes a player build never uses.
#![allow(dead_code, unused_imports, clippy::all)]

#[path = "../../larp/src/business.rs"]
mod business;
// Criminal Empire (crates\ce-logic for its rules).
#[path = "../../larp/src/ce_contracts.rs"]
mod ce_contracts;
#[path = "../../larp/src/ce_main.rs"]
mod ce_main;
#[path = "../../larp/src/ce_phone.rs"]
mod ce_phone;
#[path = "../../larp/src/ce_world.rs"]
mod ce_world;
#[path = "../../larp/src/homerent.rs"]
mod homerent;
#[path = "../../larp/src/modaddr.rs"]
mod modaddr;
#[path = "../../larp/src/modsave.rs"]
mod modsave;
#[path = "../../larp/src/shop.rs"]
mod shop;
#[path = "../../larp/src/shopbag.rs"]
mod shopbag;
#[path = "../../larp/src/shopclock.rs"]
mod shopclock;
#[path = "../../larp/src/shopconfig.rs"]
mod shopconfig;
#[path = "../../larp/src/shopempire.rs"]
mod shopempire;
#[path = "../../larp/src/shopentry.rs"]
mod shopentry;
#[path = "../../larp/src/shopgoto.rs"]
mod shopgoto;
#[path = "../../larp/src/shopmap.rs"]
mod shopmap;
#[path = "../../larp/src/shopmoney.rs"]
mod shopmoney;
#[path = "../../larp/src/shopnames.rs"]
mod shopnames;
#[path = "../../larp/src/shopprobe.rs"]
mod shopprobe;
#[path = "../../larp/src/shopprompt.rs"]
mod shopprompt;
#[path = "../../larp/src/shophud.rs"]
mod shophud;
#[path = "../../larp/src/shophudprobe.rs"]
mod shophudprobe;
#[path = "../../larp/src/shopphone.rs"]
mod shopphone;
#[path = "../../larp/src/shopphonepage.rs"]
mod shopphonepage;
#[path = "../../larp/src/shopphotos.rs"]
mod shopphotos;
#[path = "../../larp/src/phonegrid.rs"]
mod phonegrid;
#[path = "../../larp/src/memscan.rs"]
mod memscan;
#[path = "../../larp/src/shoprooms.rs"]
mod shoprooms;
#[path = "../../larp/src/shophome.rs"]
mod shophome;
#[path = "../../larp/src/shoppacks.rs"]
mod shoppacks;
#[path = "../../larp/src/shopstash.rs"]
mod shopstash;
#[path = "../../larp/src/shopvoice.rs"]
mod shopvoice;
#[path = "../../larp/src/shopvalet.rs"]
mod shopvalet;

mod front;
mod world;
mod xinput;

use std::ffi::c_void;

use windows_sys::Win32::Foundation::HINSTANCE;
use windows_sys::Win32::System::LibraryLoader::DisableThreadLibraryCalls;
use windows_sys::Win32::System::SystemServices::DLL_PROCESS_ATTACH;

#[unsafe(no_mangle)]
extern "system" fn DllMain(module: HINSTANCE, reason: u32, _: *mut c_void) -> i32 {
    if reason == DLL_PROCESS_ATTACH {
        // SAFETY: our own module handle.
        unsafe { DisableThreadLibraryCalls(module) };
        front::attach(module as usize);
    }
    1
}
