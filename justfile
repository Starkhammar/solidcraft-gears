wasm := "target/wasm32-unknown-unknown/release/gears_plugin.wasm"

build:
    cargo build --release --target wasm32-unknown-unknown -p gears-plugin
    wasm-tools component new {{wasm}} -o gears/gears.wasm

check:
    solidcraft-cli plugin check gears

test: build
    cargo test --workspace
    solidcraft-cli plugin test gears --require-cases

zip: build
    rm -f gears.zip
    cd gears && zip -r ../gears.zip plugin.json gears.wasm icons

# Remake the .sc designs the plugin cases start from (gears/tests/make/README.md).
test-designs: build
    #!/bin/sh
    set -e
    gears="$PWD/gears"
    approval=$(solidcraft-cli exec plugin.inspect "{\"path\": \"$gears\"}" | jq -r .approval)
    mkdir -p target/test-designs
    fill() { sed -e "s|@GEARS@|$gears|g" -e "s|@APPROVAL@|$approval|g" "gears/tests/make/$1.json" > "target/test-designs/$1.json"; }
    # --save keeps a .bak of a file it replaces, so each design is removed first
    rm -f gears/tests/one-spur.sc gears/tests/turned-d-spur.sc gears/tests/deleted-spur.sc gears/tests/renamed-body-spur.sc gears/tests/same-named-spur.sc gears/tests/turned-double-helical.sc
    fill one-spur && solidcraft-cli run target/test-designs/one-spur.json --quiet --save gears/tests/one-spur.sc
    fill turned-d-spur && solidcraft-cli run target/test-designs/turned-d-spur.json --quiet --save gears/tests/turned-d-spur.sc
    fill turned-double-helical && solidcraft-cli run target/test-designs/turned-double-helical.json --quiet --save gears/tests/turned-double-helical.sc
    for d in deleted-spur renamed-body-spur same-named-spur; do fill $d && solidcraft-cli run target/test-designs/$d.json --in gears/tests/one-spur.sc --quiet --save gears/tests/$d.sc; done
