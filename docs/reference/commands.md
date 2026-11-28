# Plugin world

The plugin is built against WIT world `command-plugin` (package `craft:plugin@0.2.0`). That world
imports `forms`, so no other world is needed: `WasmHost::open_form` calls `forms::open`.
