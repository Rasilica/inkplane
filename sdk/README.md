# Inkplane plugin SDK

Select a text layer, open Plugins and load Headline.plugin.json. Apply the preset and undo once to restore the original layer. No plugin server is required.

From the source root, run `node tests/sdk.cjs` to check the same property validation used by the editor. To build a JSON preset, call `createPlugin(name, set)` from web/plugin-sdk.js. Save the returned value as UTF-8 JSON, up to 4 KiB. The name must be unique and contain 1–48 characters.

| Fields | Allowed values |
|---|---|
| color, gradient | #RRGGBB |
| stroke, opacity, shadow, blur | Integers 0–128, 0–100, 0–64, 0–64 respectively |
| rotation, tracking | Integers −360 to 360 and −100 to 100 |
| flipX, flipY | Boolean |
| fontSize, leading | Integers 1–1024 px and 50–300% respectively |
| font | serif, sans-serif, system-ui, monospace |
| alignText | left, center, right |

The editor accepts a subset of WebAssembly for one-shot RGB presets. See coral.rs and the build command in the main README. Modules cannot import functions or access the document. The editor installs only the resulting color.
