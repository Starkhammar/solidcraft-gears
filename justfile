wasm := "target/wasm32-unknown-unknown/release/gears_plugin.wasm"

build:
    cargo build --release --target wasm32-unknown-unknown -p gears-plugin
    wasm-tools component new {{wasm}} -o gears/gears.wasm

check:
    solidcraft-cli plugin check gears

test:
    cargo test --workspace
    solidcraft-cli plugin test gears --require-cases

zip: build
    rm -f gears.zip
    mkdir -p gears/icons
    cd gears && zip -r ../gears.zip plugin.json gears.wasm icons
