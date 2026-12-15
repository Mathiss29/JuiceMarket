#!/usr/bin/env bash
# JuiceMarket: build the DLL (cross-compiled with cargo-xwin) and lay out
# dist/juicemarket/mods/ ready to copy beside vodka.exe.
# Usage: CATALOG=<PandaMart main branch>/PandaMartDLL/mods/catalog bash scripts/jm-package.sh
set -euo pipefail
cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.."
: "${CATALOG:?set CATALOG to the PandaMart catalog folder (204 photos)}"
target=x86_64-pc-windows-msvc
cargo xwin build -p phonemod --release --target "$target"
out=dist/juicemarket
rm -rf "$out"
mkdir -p "$out/mods"
cp "target/$target/release/juicemarket.dll" "$out/mods/"
cp apps/larp/juicemarket.ini "$out/mods/"
cp -r "$CATALOG" "$out/mods/catalog"
[[ -f docs/jm/LISEZMOI.txt ]] && cp docs/jm/LISEZMOI.txt "$out/"
for f in LICENSE docs/jm/LICENSE-PandaMart-MIT.txt; do [[ -f $f ]] && cp "$f" "$out/"; done
n=$(find "$out/mods/catalog" -type f | wc -l)
echo "packaged $out: juicemarket.dll, juicemarket.ini, catalog ($n files)"
