<h1 align="center">Inkplane</h1>
<p align="center">Design posters and interface mockups offline in one HTML file.</p>

<p align="center">
<img alt="Version 0.2.0 beta 2" src="https://img.shields.io/badge/version-0.2.0--beta.2-805ad5">
<img alt="Rust 2024" src="https://img.shields.io/badge/Rust-2024-c46a37">
<img alt="WebAssembly" src="https://img.shields.io/badge/engine-WebAssembly-6553cd">
<img alt="MIT License" src="https://img.shields.io/badge/license-MIT-368469">
</p>

![Opening the template gallery and editing a jazz poster](docs/demo.gif)

**Unzip and open Inkplane.html.** Click **English ↗** in the left panel for a new English tab. [한국어 안내](README.ko.md)

**Offline package** · The editor needs no installation. Building the Figma converter and plugin examples requires the separate source tree.

## First project

Choose **Templates → Jazz Sessions**. Select JAZZ, change the text in the inspector and press Enter. Pick a fill color. Use **Save** for an editable project and **Export PNG** for the current frame. Check the file and click **Confirm download** to clear the unsaved warning. Use **Open** to resume from the downloaded JSON.

## Tools

- Draw rectangles, ellipses and Bézier paths. Combine two closed shapes.
- Crop photos, add text and apply gradients, masks or shadows.
- Group layers, snap to guides and arrange a frame in a row or column.
- Link components, color tokens and styles within one frame.
- Connect up to eight frames and test navigation in the prototype player.
- Import simple SVG shapes and export supported vector designs.

<details><summary>Keyboard shortcuts</summary>

| Action | Keys |
|---|---|
| Select / pan | V / Space + drag |
| Rectangle / ellipse / text / pen | R / O / T / P |
| Add to selection | Shift + click |
| Fit to window | 0 |
| Save / undo / redo | Ctrl or ⌘ + S / Z / Shift+Z |

</details>

## Layout and shared libraries

Group layers before enabling auto layout. Choose one direction for the frame and one for all groups. Fixed frames support cross-axis alignment and space between items.

Select a non-image layer, name a component or color token and open Shared library. Give component variants separate names. Applying a preset links to the existing definition in the frame if present. Save the library separately before closing the tab. Component entries include text.

## Local storage and limits

Projects including photos are limited to 50 MB. Autosave warns at 40 MB. Above the limit, undo edits until the file fits before saving. Older builds may reject large files.

Use a modern desktop browser with WebAssembly and Canvas 2D. WebGL 2 is optional. The browser stores up to five versions per opened document (50 total per editor path), including original images. Clear recovery history on shared computers. Save a project before switching browsers, language tabs or file locations. Recovery does not include undo history.

A frame supports up to 100,000 layers and 4096 × 4096 pixels. Large projects are also subject to file and memory limits. SVG support is partial.

## Import a Figma Design file

From the source tree run the separate Rust converter on a trusted local copy up to 16 MiB. Open the resulting JSON in Inkplane. The converter is outside the HTML and ZIP.

    cargo run --locked --manifest-path fig/Cargo.toml -- design.fig design.inkplane.json

For more than eight visible top-level frames or components, specify a selection before the input path, such as `--frames 9` or `--frames 2-9`. Numbering starts at 1. The converter reports skipped nodes and approximate effects per frame. It supports solid rectangles, ellipses, text with left, center or right alignment, PNG/JPEG rectangle fills and one closed straight polygon per path (up to 32 points). Components with multiple imported layers become flat groups. Links, fonts, clipping and corners may be lost. Layer blur and drop shadow use the last visible radius of each type, rounded and limited to 0–64. Shadow color and offset may differ. Rotation rounds to whole degrees. Linear gradients use the endpoint colors on a diagonal. Flipped and masked nodes are skipped. Large archives can consume substantial memory.

To append one frame (JSON up to 4 MiB) of rectangles, ellipses, text, centered PNG/JPEG fills at 100% zoom and closed straight polygons without strokes as a new page, use a trusted base file. The converter preserves opacity, two-color diagonal gradients, text content, size, bold and horizontal alignment. Tracking (px) and line spacing (%) round to integers. The default is Inter. Serif, sans-serif and monospace map to Times New Roman, Arial and Courier New. Adjacent groups, rotation and solid inside outlines are supported. System UI fonts, hidden layers and effects are rejected. **The output retains all base pages and private assets.** Start with a blank base for sharing. The converter checks the result by parsing it again. Desktop verification covered two lines of text with default line spacing only.

    cargo run --locked --manifest-path fig/Cargo.toml -- --append base.fig project.json new.fig

## Collaborate

A temporary disconnect gets up to ten seconds to recover. If the session ends, save both copies and create a fresh invitation from the preferred copy. If autosave fails, guests must save and confirm the download before joining. Recover the previous document from history or the downloaded file. When the same host invites the same guest again in the original tabs, the guest can opt to merge offline layer properties. When both copies support acknowledgements, this includes edits that failed to reach the host before disconnection. The host wins conflicts. Adding or deleting layers since the start of parallel editing, or undoing or replacing a document while offline, disables this merge.

Save both documents first. On the same network open Collaborate and create an invitation. Share codes only with a trusted peer as they include network information. Your peer applies the invitation and returns the generated reply for you to apply. WebRTC needs a direct connection. The guest document is replaced. Hidden layers are shared and both browsers keep recovery copies.

One photo-free frame, one writer by default. Use Editing → Pass control to switch. Incoming edits reset undo history. Above 1,000,000 bytes per message or on congestion the connection closes and the last change may stay local. Save both copies after disconnecting.

Before inviting, choose **Edit together** to share cursors and selections and add, delete, move or edit layers. Deletion wins over concurrent changes. No groups, links, automatic layout or undo. Changes to separate layers coexist. Different properties on the same layer merge. For the same property the higher logical edit counter wins, with ties going to the host. Use the same version on both devices.

## Share a plugin

Save this as UTF-8 JSON. Select a non-image layer, load the file in Plugins and click Apply. Linked styles may also update. Use Save JSON to share the preset.

    {"version":1,"name":"Teal","set":{"color":"#008877","stroke":0}}

Search eight local presets by name or property, preview and add them once per name, or provide any combination of color, stroke (0–128), opacity (0–100), shadow and blur (0–64), gradient (end color #RRGGBB), rotation (integer degrees from −360 to 360), flipX and flipY (booleans). Typography supports font (serif, sans-serif, monospace, system-ui), fontSize (1–1024 px), leading (50–300%), tracking (−100 to 100) and alignText (left, center, right). From the source tree, use the same validator in Node.js to create a preset.

    node -e "console.log(JSON.stringify(require('./web/plugin-sdk.js').createPlugin('Glow',{shadow:20})))" > Glow.plugin.json

Maximum 4 KiB per JSON file, 48 characters per name and 64 entries including the built-in example. Installed presets persist per browser and editor path when local storage is available. Trusted WASM files up to 64 KiB run once in a dedicated worker with a one-second timeout. Export only a zero-argument color() returning an RGB integer and optionally memory. Imports are forbidden. Memory must be bounded to 2 MiB. Only the resulting color preset is installed.

    rustc --edition 2024 --target wasm32-unknown-unknown --crate-type=cdylib -C opt-level=z -C panic=abort -C strip=symbols -C link-arg=--max-memory=2097152 sdk/coral.rs -o Coral.wasm

## Architecture

```mermaid
flowchart LR
  UI[Browser controls] --> Engine[Rust / WebAssembly]
  Engine --> Canvas[Canvas 2D]
  Engine --> GPU[WebGL 2 batches]
  Engine --> Project[Project JSON]
  Canvas --> PNG[PNG export]
```

For large frames of plain rectangles and ellipses, the editor reuses a WebGL raster between selections. Drag previews, unsupported effects and PNG output use Canvas 2D.

## Build from source

Install Rust with the wasm32-unknown-unknown target, Node.js and Git.

    cargo test --locked
    sh build.sh
    node tests/sdk.cjs

Run `sh candidate.sh` in a clean source checkout with Gitleaks and cached Cargo dependencies to test, scan and package locally. Open target/Inkplane.html. Run sh package.sh with zip, unzip, shasum and Rust library notices installed to generate Inkplane-0.2.0-beta.2.zip and its SHA-256 file. Third-party notices apply to their respective libraries. Inkplane is distributed under the [MIT license](LICENSE).
