//! The mod's game-free files, compiled on their own so their tests run
//! anywhere (the mod itself only builds for Windows).
#![allow(dead_code)]

#[path = "../../../apps/larp/src/shopconfig.rs"]
mod shopconfig;

/// shopconfig's only other name: the same function as the mod's.
mod shopmoney {
    pub(crate) fn money(v: i64) -> String {
        juicemarket_logic::money(v)
    }
}

/// `JM_WRITE_INI=1 cargo test -p jm-host-tests write_ini`: writes
/// apps/larp/juicemarket.ini from the table (the shipped default file).
#[test]
fn write_ini() {
    if std::env::var_os("JM_WRITE_INI").is_some() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../apps/larp/juicemarket.ini");
        std::fs::write(path, shopconfig::default_file()).expect("write juicemarket.ini");
    }
}
