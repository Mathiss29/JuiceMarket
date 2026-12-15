//! The DLL's start: settings, log, the title, the addresses, the hooks.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// Called from `DllMain`: the settings go into the environment now (the
/// mod's files read their switches there), the rest on a thread of its own.
pub fn attach(module: usize) {
    // One copy per process: a second (as phonemod.asi and as xinput1_4.dll
    // both) stays a plain XInput forwarder.
    let name: Vec<u16> = format!("Local\\phonemod-{}", std::process::id()).encode_utf16().chain(Some(0)).collect();
    // SAFETY: a named mutex of our own, kept for the process's life.
    let first = unsafe {
        let m = windows_sys::Win32::System::Threading::CreateMutexW(std::ptr::null(), 0, name.as_ptr());
        !m.is_null() && windows_sys::Win32::Foundation::GetLastError() != windows_sys::Win32::Foundation::ERROR_ALREADY_EXISTS
    };
    if !first {
        return;
    }
    let dir = dll_dir(module).unwrap_or_else(|| PathBuf::from("."));
    apply_settings(&dir);
    let _ = std::thread::Builder::new().name("phonemod".into()).spawn(move || run(&dir));
}

fn dll_dir(module: usize) -> Option<PathBuf> {
    larp_hle::runtime::image_path(module).and_then(|p| p.parent().map(Path::to_path_buf))
}

/// `phonemod.ini` beside the DLL: `NAME=value` lines for the mod's
/// switches (`LARP_*`, `PHONEMOD_*`; `#` starts a comment). A name already
/// set in the environment keeps its value. The shop is on unless the file
/// or the environment says `LARP_SHOP=0`. The window fallback uses Y on the phone home screen.
fn apply_settings(dir: &Path) {
    let mut pairs = vec![("LARP_SHOP".to_owned(), "1".to_owned()), ("PHONEMOD_PHONE_SCREEN".to_owned(), "1".to_owned())];
    for (key, name) in [("LARP_SHOP_PICTURES", "catalog"), ("LARP_PANDAMART_INI", "juicemarket.ini")] {
        let path = dir.join(name);
        if path.exists() { pairs.push((key.into(), path.to_string_lossy().into_owned())); }
    }
    if let Ok(text) = std::fs::read_to_string(dir.join("phonemod.ini")) {
        for line in text.lines() {
            let line = line.split('#').next().unwrap_or("").trim();
            if let Some((k, v)) = line.split_once('=') {
                let k = k.trim();
                if k.starts_with("LARP_") || k.starts_with("PHONEMOD_") {
                    pairs.retain(|(n, _)| n != k);
                    pairs.push((k.to_owned(), v.trim().to_owned()));
                }
            }
        }
    }
    for (k, v) in pairs {
        if std::env::var_os(&k).is_none() {
            // SAFETY: in DllMain, while the loader loads its mods on its main
            // thread and before it starts the title's threads.
            unsafe { std::env::set_var(k, v) };
        }
    }
}

/// Where the log, the per-save files and the panel dumps go: the loader's
/// data folder when the environment names one (`LARP_DATA_DIR`: per test
/// run in our harness), else the DLL's own folder.
fn home(dir: &Path) -> PathBuf {
    std::env::var_os("LARP_DATA_DIR").map_or_else(|| dir.to_path_buf(), PathBuf::from)
}

fn init_log(dir: &Path) {
    let path = std::env::var_os("PHONEMOD_LOG").map_or_else(|| home(dir).join("phonemod.log"), PathBuf::from);
    if let Ok(file) = std::fs::File::create(&path) {
        let _ = tracing_subscriber::fmt().with_writer(std::sync::Mutex::new(file)).with_ansi(false).with_target(true).try_init();
    }
}

fn run(dir: &Path) {
    init_log(dir);
    tracing::info!("phonemod {}: loaded", env!("CARGO_PKG_VERSION"));
    if std::env::var("LARP_SHOP").as_deref() != Ok("1") {
        tracing::info!("phonemod: off (LARP_SHOP is not 1)");
        return;
    }
    let started = Instant::now();
    let base = loop {
        if let Some(b) = larp_hle::title::find() {
            break b;
        }
        if started.elapsed() > Duration::from_secs(600) {
            tracing::warn!("phonemod: no title image appeared in 10 minutes: off");
            return;
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    let file = larp_hle::runtime::image_path(base);
    tracing::info!("phonemod: the title is at {base:#x} after {} ms ({})", started.elapsed().as_millis(), file.as_deref().map_or("no file".into(), |f| f.display().to_string()));
    crate::modaddr::set_in_dll(crate::world::tick);
    if let Err(e) = crate::modaddr::init(base, file.as_deref(), true) {
        tracing::warn!("phonemod: off: {e}");
        return;
    }
    match larp_hle::input::install(base) {
        Ok(()) => {}
        Err(e) => tracing::warn!("phonemod: input: {e}; the shop page cannot be opened from the pad"),
    }
    if let Ok(d) = std::env::var("PHONEMOD_PANEL_DUMP") {
        larp_hle::overlay::dump_to(home(dir).join(d));
    }
    match larp_hle::modules::xgamesave::install(base, home(dir).join("phonemod-saves")) {
        Ok(()) => {}
        Err(e) => tracing::warn!("phonemod: saves: {e}; businesses and the empire are not kept per save"),
    }
    crate::shop::install(base);
    tracing::info!("phonemod: on after {} ms; {}", started.elapsed().as_millis(), crate::modaddr::summary());
    // The page on the phone's own screen (PHONEMOD_PHONE_SCREEN=1), once the
    // loader's device exists: after the world began.
    if std::env::var("PHONEMOD_PHONE_SCREEN").as_deref() == Ok("1") {
        while larp_gpu::frametimes::world_began_at().is_none() {
            std::thread::sleep(Duration::from_secs(1));
        }
        if let Err(e) = larp_hle::phonescreen::install() {
            tracing::warn!("phonemod: phone screen: {e}; the page stays in its window");
        }
    }
    // The input counts now and then, for the log.
    loop {
        std::thread::sleep(Duration::from_secs(60));
        let (reads, changed) = larp_hle::input::counts();
        tracing::info!("phonemod: {reads} pad reads seen, {changed} changed for the shop; {} pages copied to the phone; {}", larp_hle::phonescreen::copies(), crate::modaddr::summary());
        if std::env::var("PHONEMOD_PHONE_SCREEN").as_deref() == Ok("1") {
            tracing::info!("phone screen: {}", larp_hle::phonescreen::seen());
        }
    }
}
