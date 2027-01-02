<h1 align="center">Inkplane</h1>
<p align="center"><strong>Open .fig files on your Mac and edit layers with GPT.</strong></p>
<p align="center">
<a href="https://github.com/Rasilica/inkplane/releases/tag/v0.4.2"><img alt="Inkplane 0.4.2" src="https://img.shields.io/badge/Inkplane-0.4.2-6454ce?style=flat-square"></a>
<img alt="macOS 14+" src="https://img.shields.io/badge/macOS-14%2B-202437?style=flat-square">
<img alt="Rust and WebAssembly" src="https://img.shields.io/badge/Rust-WebAssembly-394daf?style=flat-square">
<a href="LICENSE"><img alt="MIT" src="https://img.shields.io/badge/license-MIT-087658?style=flat-square"></a>
</p>
<p align="center"><a href="https://github.com/Rasilica/inkplane/releases/download/v0.4.2/Inkplane-0.4.2.dmg"><strong>↓ Download for Mac</strong></a>　·　<a href="https://rasilica.github.io/inkplane/#source">Try the demo</a>　·　<a href="desktop/README.md">Installation</a>　·　<a href="README.ko.md">한국어</a></p>

<p align="center"><a href="https://rasilica.github.io/inkplane/"><img width="590" src="docs/orbit-night.webp" alt="Orbit — Night drive"></a></p>

**Apple Silicon · Intel**　Open the DMG and drag Inkplane to Applications. This build is not notarized by Apple.

## Your first design

1. Open a copy of a .fig file or download the [Orbit sample](docs/orbit.inkplane.json).
2. Pick a layer and edit it offline.
3. For GPT, connect Codex or the OpenAI API in the AI tab. With your consent, conversation history, document content and images may go to OpenAI.

```sh
open -a Inkplane
```

## Editor and developer tools

Edit nested frames, auto layout, components, variables, masks and prototypes. Save as .fig, .inkplane or .svg.

- **Motion**: edit keyframes on a timeline and export Lottie, dotLottie or an animated SVG.
- **Boards and slides**: draw sticky notes, connectors and mind maps. Present frames as slides or save them as PPTX.
- **Other formats**: FigJam, Figma Slides, Sketch, Pencil (.pen), Pixso, draw.io, Mermaid, Markdown, HTML and MHTML files become layers you can edit.
- **Code**: see the selected layers as HTML, React, Vue, Tailwind or Storybook code. Make layers from JSX, or run a script written for the Figma plugin API.
- **GPT editing** — Compare page checks before and after a change.

```sh
rustup target add wasm32-unknown-unknown
sh window.sh       # engine/target/Inkplane.html
sh engine/cli.sh   # engine/target/release/inkplane
```

`engine/target/Inkplane.html` works offline in a browser, with the engine and its Korean, Japanese and Chinese fonts inside. Documents are saved in the browser as you work. Use **Save** for a file.

```sh
inkplane new card.inkplane
inkplane export design.fig -o design.png --scale 2      # also JPG, WebP, SVG, PDF, PPTX, Lottie, HTML, JSX and Vue
inkplane export design.fig -o parts/ --format vue --watch   # a file for each layer, again when the design changes
inkplane check design.fig                               # clipped text, contrast, overlaps, missing fonts
inkplane live design.inkplane --window engine/target/Inkplane.html   # several windows edit one document
inkplane mcp design.inkplane --folder .                 # tools for a language model over standard input
```

Nothing is sent over the network unless you start `live`, join a document or set up one of the services above. The macOS app from the disk image also asks GitHub once a day whether there is a new version. A model reads parts of a document, tries changes on a draft, looks at the picture and applies them as one step that can be undone. Records that Inkplane does not edit are written back to `.fig` unchanged, and commands never replace a file unless you ask.

See [what works and how it was checked](docs/FEATURE-PARITY.md), [measurements](docs/PERFORMANCE.md), [structure and decisions](docs/RUST-MIGRATION.md) and [notices](docs/THIRD-PARTY-NOTICES.md) (in Korean). Test documents saved as `.fig` were opened in Figma on the web and [compared](docs/FIGMA-FIDELITY.md) in looks and structure. Some things still differ, such as emoji pictures and where the grains of noise fall, so keep the original.

[Build the Mac app](desktop/README.md) · [Web viewer](web/view/README.md) · Turn off automatic updates in the app menu.

## Legacy web editor · 0.2.0 Beta 3

![Editing a glass layer in the Orbit project](docs/editor.webp)

[Glass](#glass-and-rounded-corners) · [Layout](#layout-and-shared-libraries) · [Figma import](#import-a-figma-design-file) · [Collaboration](#collaborate) · [Design agent](#design-agent) · [Build](#build-from-source)

**Try Orbit** · Open the [sample project](https://rasilica.github.io/inkplane/orbit.inkplane.json), click **Play**, then follow **After dark → Daybreak → Start over**. Close the player to edit all 111 layers across three frames, from the wave paths to the glass lens.

The Rust design agent and Figma converter are separate builds from source. The editor ZIP works on its own.

<details id="poster-demo">
<summary>Watch the poster editing demo</summary>

![Changing the title and color of a poster](docs/demo.gif)

</details>

## First project

Choose **Templates → Jazz Sessions**. Select JAZZ, change the text in the inspector and press Enter. Pick a fill color. Use **Save** for an editable project and **Export PNG** for the current frame. Check the file and click **Confirm download** to clear the unsaved warning. Use **Open** to resume from the downloaded JSON.

## Tools

- Draw rectangles, ellipses and Bézier paths. Combine two closed shapes.
- Crop photos, add text and apply gradients, masks or shadows.
- Group layers, snap to guides and arrange a frame in a row or column.
- Link components, color tokens and styles within one frame.
- Connect up to eight frames and test navigation in the prototype player.

  Choose a frame number to skip intermediate screens. Numbers refer to positions, so check links after deleting frames. Missing and self targets do nothing. Back or Backspace retraces up to 100 visits. Home and End jump to the first and last frame. Optional auto advance runs every 1, 3 or 5 seconds and stops on the last frame or on close.
- Import simple SVG shapes and export supported vector designs.

### Glass and rounded corners

Open **Templates → Tide Watch** and select an empty spot inside the chart. Under **Transform and effects → Glass**, choose Clear, Frosted, Smoke, Crystal, Magnifier or Vibrant. Move the panel across the water to see the background through it. The tide readings are illustrative.

Open **Templates → Glass Lab** to compare frosted, vibrant, magnified and monochrome glass over the same wave. Double-click the center of a pane to select its glass layer. Copy its style with **⌘/Ctrl + Alt + C** and paste it onto another shape with **⌘/Ctrl + Alt + V**. The captions describe the initial settings.

In **Templates → Chroma**, drag the lens across the spectrum. The reflections and cast shadow move with it. Double-click the center or search for `Lens / Glass` with **⌘/Ctrl+F** to adjust just the glass. This fictional exhibition poster has 64 editable layers, including 44 Bézier curves.

- Adjust backdrop blur, refraction, highlight and tint. Tint mixes in the layer fill. Choose Off to restore it. Glass works on filled rectangles and ellipses with zero stroke and layer blur. Rectangles and photos also support a corner radius.
- A layer can store `style.radius` (0–8192) and `style.glass`, for example `{"blur":8,"refraction":76,"highlight":90,"tint":24}`. All four fields are required integers. Blur ranges from 0 to 64 and the others from 0 to 100.
- Pick **Crystal** and move the panel over a bright line. Increase **Dispersion** to split the colors along the refracted edge. At zero refraction, dispersion has no effect. **Light angle** follows the shape, clockwise from the right (0°) toward the bottom (90°).
- Two optional integers in `style.glass` control these effects. Omit `lightAngle` (0–359) to light the shape from the top left (225°). Omit `dispersion` (0–100) for the original unsplit colors.
- **Magnifier** enlarges the background to 145% around the shape’s center. The shape and border stay the same size. Select `Lens / Glass` in **Chroma** and adjust **Zoom %**. Set `style.glass.magnification` to an integer from 100 to 300, or omit it for 100%.
- Use **Vibrant** to bring color back into a blurred background. **Saturation %** adjusts the background before refraction and tint. Set `style.glass.saturation` to 0 for grayscale, 100 for the original colors, or up to 200 for more intensity. Omit it for 100%.
- The outline is drawn at output resolution. Clear loupe magnifies the background to 150%. Unfiltered magnification samples at display resolution. Other panes sample up to once per design pixel. Both use at most 768 pixels per side. Reflections and refraction can vary with zoom. Keep the editable JSON in this version or export a PNG. SVG can embed the rendered glass as an image. The .fig exporter cannot preserve it.

### Borders

Select a filled rectangle, ellipse or image and turn on **Border**. For an outline-only shape, first set its stroke width to 0. Choose a color, width (1–128), opacity (1–100%) and placement (**Inside**, **Center** or **Outside**). The border stays sharp over blurred fills and glass. A mask clips the border. Outside edges extend beyond the layer without changing its layout size.

Try the glass panel in **Tide Watch**. Its `style.border` is `{"color":"#c1e9ff","width":1,"opacity":22,"align":"inside"}`. Layer opacity and blending apply separately to the fill and the border. SVG can round-trip a centered border on a plain rectangle or ellipse at 100% layer opacity. For other placements or effects, use PNG for appearance and JSON for editing.

### Inner shadows

Select a filled rectangle, ellipse or photo and turn on **Inner shadow**. For a recessed button, try X 0, Y 4, blur 8 and 35% opacity. A positive X casts inward from the left, a positive Y from the top. Increase the spread for a thicker rim. The shadow follows the frame of a photo, including its rounded corners. A border sits above it.

Use `style.innerShadow` in a project or `innerShadow` in an AI edit. All six keys are required, for example `{"color":"#142238","opacity":44,"x":4,"y":-2,"blur":6,"spread":1}`. Use whole numbers for opacity (1–100%), offsets (−128 to 128), blur and spread (0–64). Save as JSON to keep editing, or export PNG to share the result. SVG flattens this effect into an image. The Rust .fig exporter preserves one editable inner shadow on supported shapes. Check its direction and intensity after conversion.

### Gradients and blending

Open **Templates → Phase Shift** and select the record. Set the first color under **Fill** and the last color next to **Gradient**. **Add stop** splits the widest gap. Place up to six interior colors at distinct positions from 1% to 99%. Adding a stop to a two-color diagonal changes it to a linear fill. **Blend** offers 15 modes, including Multiply, Screen and Overlay. Choose Normal to remove blending.

Set **Start alpha %**, **End alpha %** or the alpha next to a stop to fade a color without fading the entire layer. In **Phase Shift**, select the ticket behind “Listening Room” to see a highlight fade to clear glass. A fully transparent stop still shows the blurred backdrop. In a `gradient` object, `startOpacity`, `endOpacity` and each stop’s `opacity` take whole percentages from 0 to 100. Omitted values default to 100. For example, `{"kind":"linear","angle":0,"end":"#ffffff","endOpacity":0,"stops":[]}` fades from the layer color to transparent white.

Select one visible layer with a linear, radial or angular fill. Press **G** or choose **Edit on canvas**. Drag an endpoint to turn a linear gradient, the outer handle to resize a radial fill, or the spoke to rotate an angular fill. Drag a center or a color stop to reposition it. Release to apply one edit. **Esc** cancels a drag and exits without deselecting. For overlapping handles, zoom in or use the numeric fields.

Linear and angular fills measure degrees clockwise from the right. Radial and angular centers use percentages of the layer bounds. A radial size of 100% sets the radius to half the longer side. Angular fills and the Phase Shift and Field Radio templates require `createConicGradient`. Opening a document with unsupported angular fills leaves the current project intact. Save JSON to keep these effects editable or PNG for the rendered result. SVG flattens advanced gradients and blend modes into an image. The .fig exporter cannot preserve them.

Open **Templates → Field Radio** to edit a product illustration. Each speaker hole, dial mark and button is a separate layer. Double-click a part to edit it inside its group. An agent can find the frequency display without reading the whole file with `{"outline":{"name":"Tuner / Frequency","fields":["name","text"]}}`.

Press **I** or click the eyedropper beside the color field. Hover over the artboard to see the visible color after blending, gradients and glass. Click to apply it to one selected layer, or clear the selection first to paint the background. **Esc** cancels. Sampling stays inside the artboard.

<details><summary>Keyboard shortcuts</summary>

| Action | Keys |
|---|---|
| Select / pan | V / Space + drag |
| Rectangle / ellipse / text / pen | R / O / T / P |
| Add to selection | Shift + click |
| Pick a color / cancel | I / Esc |
| Find a layer / rename selection | Ctrl or ⌘ + F / F2 |
| Copy / paste style | Ctrl or ⌘ + Alt (Option) + C / V |
| Fit to window | 0 |
| Save / undo / redo | Ctrl or ⌘ + S / Z / Shift+Z |

</details>

## Layout and shared libraries

- Enable **Wrap overflowing items** on a fixed frame. Set separate line and group gaps or leave either blank to inherit the main gap. Align members within a group and justify each line when spread and hug are off. Groups stay together, alignment and spacing apply per line, and oversized items may extend outside the frame.
- In free layout, use **On frame resize** to pin each axis to either edge, center a layer or stretch it between margins. An invalid resize leaves the whole frame unchanged.
- On a path, X and Y are local anchor positions and ΔX and ΔY control the symmetric handle in pixels. Select a two-shape result to change its operation. **Exclude** keeps only the non-overlapping areas.
- **Liquid** combines a 108% lens with refraction, dispersion and saturation. Optional WebGL 2 preview applies to glass without backdrop blur. Colors may vary slightly. Export, sampling and fallback rendering use Rust.
- Link layers of the same type as `Button / Default` and `Button / Active`. **Switch variant** lists up to 256 siblings from the frame and the loaded library. Keep a separate instance or library entry for each state you want to reuse. Local values take priority.
- **Wrap to width** inserts hard breaks using measured font and tracking. It preserves paragraphs and breaks long words at grapheme boundaries. It may remove trailing spaces. The result must fit 250 UTF-16 code units.
- Choose an anchor on a single untransformed path to split its next straight edge, delete the point or toggle symmetric handles. Masks include ellipses, diamonds and hexagons.

Press **Ctrl/⌘ + F** or click the magnifier in Layers. Search visible layers in the current frame by name or text, starting at the top of the stack. Use ↑ and ↓ to navigate, Enter to select just that layer, and Esc to cancel. The search ignores ASCII letter case.

Select a single layer and press **F2** or use **Layer name** in the Design panel. Enter applies the name and Esc cancels. Use up to 80 characters on one line. Clear the name to show the original text or shape label again. Renaming a layer leaves the text on the canvas and the names of linked instances unchanged.

Click a layer to select its group. To edit just that layer, double-click it on the canvas or in the layer list, or hold ⌘ / Ctrl and click. **Edit layer** (Enter) picks the top layer of the selected group. Press Esc or use **Back to group** to select the group again. Delete, duplicate and reorder are unavailable while editing one member. Visibility still applies to the whole group.

Use **Copy style** on one visible layer, then select one or more layers and choose **Paste**. This copies the fill, stroke width, effects, opacity, blend mode and corner radius. Text, fonts, transforms, masks and names stay with each target. The copy stays in the current tab, including when you open another document. It never uses the system clipboard.

Images and hidden layers are excluded. Detach linked targets first. If any layer cannot accept the style, the selection stays unchanged. Undo reverts the whole paste in one step when history is available.

Group layers before enabling auto layout. Choose one direction for the frame and one for all groups. Fixed frames support cross-axis alignment and space between items.

For a theme, link a layer to the color token `Ink`. In **Shared library**, register the same base name with variants `Day` and `Night`. **Apply theme to frame** uses the selected suffix on all matching base links, including components and hidden instances. Undo reverses the entire change. A theme can update up to 4,096 layers. Auto layout reflows when sizes change. Use **Color source** to refer to another library color and reapply the theme after editing it. Missing or circular references leave the old library intact.

Select a non-image layer, name a component or color token and open Shared library. Give component variants separate names. Applying a preset links to the existing definition in the frame if present. Save the library separately before closing the tab. Component entries include text.

## Local storage and limits

Save writes plain JSON. When reading a project or a snapshot, treat omitted style fields as defaults. For example, a missing `opacity` means 100%, while `opacity: 0` makes the layer transparent. Existing files with explicit defaults still open.

In supported browsers, **Save compressed (.gz)** writes a gzip copy that Open can read directly. Decompress it first for JSON-only tools. Both the input and expanded project must fit within 50 MB, including photos. Compression leaves hidden content and photos accessible. Autosave warns at 40 MB. Above the limit, undo edits until the file fits before saving. Older builds may reject large files.

Use a modern desktop browser with WebAssembly and Canvas 2D. WebGL 2 is optional. The browser stores up to five versions per opened document (50 total per editor path), including original images. Clear recovery history on shared computers. Save a project before switching browsers, language tabs or file locations. Recovery does not include undo history. A download starts immediately. If a recovery write is pending, the editor waits for that attempt to finish before enabling download confirmation.

To inspect a backup without loading it, enable **Compare with current document without restoring** and select a version. The counts cover layer positions with different serialized data, frames with different settings and changed image assets. Reordering layers or changing serialization can affect the totals.

A frame supports up to 100,000 layers and 4096 × 4096 pixels. Large projects are also subject to file and memory limits. SVG support is partial.

## Save SVG with effects

**Save SVG** asks before flattening layers. If you agree, it embeds one PNG from the background through the topmost visible layer that requires rasterization. Shapes and text above it remain vectors. Cancel to skip the download. The limit is 16 million frame pixels and 12 MB of PNG data. Keep the project JSON for editing. Inkplane cannot reopen SVG files containing images.

## Import a Figma Design file

> **Open .fig files directly in the new editor.** The legacy converter below can exhaust memory while decompressing files. Never use it with untrusted input. [RUSTSEC-2026-0344](https://rustsec.org/advisories/RUSTSEC-2026-0344.html)

From the source tree run the separate Rust converter on a trusted local copy up to 16 MiB. Open the resulting JSON in Inkplane. The converter is outside the HTML and ZIP.

A single selected frame can contain up to 100,000 direct children if all are flat solid rectangles, ellipses or short vector paths without strokes or effects. Other imports are limited to 20,000 visited nodes per frame, including the frame itself. Large conversions may use considerably more memory than the input file size.

    cargo run --locked --manifest-path fig/Cargo.toml -- design.fig design.inkplane.json

A filled rectangle, ellipse or image can keep one visible inner shadow with editable color, opacity, offset, blur and spread. Offsets within ±128 and blur and spread within 0–64 round to whole pixels. Stacked or out-of-range inner shadows are skipped.

The converter carries over supported layer names, including non-Latin text. Names longer than 80 characters, names with surrounding whitespace and names containing control characters or line breaks are omitted and counted. Check names for private information before sharing a project.

For more than eight visible top-level frames or components, specify a selection before the input path, such as `--frames 9` or `--frames 2-9`. Numbering starts at 1. The converter reports skipped nodes and approximate effects per frame. It supports solid rectangles, ellipses, text with left, center or right alignment, PNG/JPEG rectangle fills and one closed straight polygon per path (up to 32 points). Components with multiple imported layers become flat groups. A plain opaque frame fill becomes the artboard background, so repeated conversions keep the same layer count. Rectangles and image fills keep a uniform whole-pixel corner radius up to 8192. A rectangle, ellipse or image with an opaque fill can keep one solid border, 1–128 whole pixels wide, aligned inside, center or outside. Check the omitted stroke count for dashed or uneven edges. Links, fonts, clipping and individual corner radii may be lost. Layer blur and drop shadow use the last visible radius of each type, rounded and limited to 0–64. Shadow color and offset may differ. Rotation rounds to whole degrees. Linear gradients use the endpoint colors on a diagonal. Flipped and masked nodes are skipped. Large archives can consume substantial memory.

To append one frame (JSON up to 4 MiB) of rectangles, ellipses, text, centered PNG/JPEG fills at 100% zoom and closed straight polygons without strokes as a new page, use a trusted base file. The converter preserves opacity, two-color diagonal gradients, text content, size, bold and horizontal alignment. Tracking (px) and line spacing (%) round to integers. The default is Inter. Serif, sans-serif and monospace map to Times New Roman, Arial and Courier New. Adjacent groups, rotation, uniform corners and solid inside outlines are supported. On filled shapes, use 100% layer opacity and adjust border opacity separately. For a version 2 project, only the active frame is appended. System UI fonts map to Inter, so check text widths. Hidden layers, glass, blur, shadows and blend modes are rejected. **The output retains all base pages and private assets.** Start with a blank base for sharing. The converter checks the result by parsing it again. Desktop verification covered two lines of text with default line spacing only.

    cargo run --locked --manifest-path fig/Cargo.toml -- --append base.fig project.json new.fig

## Collaborate

In simultaneous editing mode, open the collaboration dialog for the last 32 edits. Select an entry to jump to its first visible target if available. The list stores counts and session IDs only. It clears on disconnect and cannot restore previous versions.

**Revert my last single-layer edit** is available after a local property change. It preserves unrelated peer edits and refuses to overwrite a newer edit to the same field. It retains one previous layer locally during the session. Deleted layers cannot be reverted.

A temporary disconnect gets up to ten seconds to recover. If the session ends, save both copies and create a fresh invitation from the preferred copy. If autosave fails, guests must save and confirm the download before joining. Recover the previous document from history or the downloaded file. When the same host invites the same guest again in the original tabs, the guest can opt to merge offline layer properties. When both copies support acknowledgements, this includes edits that failed to reach the host before disconnection. The host wins conflicts. Adding or deleting layers since the start of parallel editing, or undoing or replacing a document while offline, disables this merge.

Save both documents first. On the same network open Collaborate and create an invitation. Share codes only with a trusted peer as they include network information. Your peer applies the invitation and returns the generated reply for you to apply. WebRTC needs a direct connection. The guest document is replaced. Hidden layers are shared and both browsers keep recovery copies.

One photo-free frame, one writer by default. Use Editing → Pass control to switch. Incoming edits reset undo history. Above 1,000,000 bytes per message or on congestion the connection closes and the last change may stay local. Save both copies after disconnecting.

Before inviting, choose **Edit together** to share cursors and selections and add, delete, move or edit layers. Deletion wins over concurrent changes. No groups, links, automatic layout or undo. Changes to separate layers coexist. Different properties on the same layer merge. For the same property the higher logical edit counter wins, with ties going to the host. Use the same version on both devices.

## Share a plugin

Save this as UTF-8 JSON. Select a non-image layer, load the file in Plugins and click Apply. Linked styles may also update. Use Save JSON to share the preset.

To apply a plugin in one operation, select up to 4,096 visible, unlinked non-image layers. Only the specified properties change. One incompatible layer cancels the batch. Undo once to revert the batch when editing alone.

    {"version":1,"name":"Teal","set":{"color":"#008877","stroke":0}}

Search eight local presets by name or property, preview and add them once per name, or provide any combination of color, stroke (0–128), opacity (0–100), shadow and blur (0–64), gradient (end color #RRGGBB), rotation (integer degrees from −360 to 360), flipX and flipY (booleans). Typography supports font (serif, sans-serif, monospace, system-ui), fontSize (1–1024 px), leading (50–300%), tracking (−100 to 100) and alignText (left, center, right). From the source tree, use the same validator in Node.js to create a preset.

    node -e "console.log(JSON.stringify(require('./web/plugin-sdk.js').createPlugin('Glow',{shadow:20})))" > Glow.plugin.json

Maximum 4 KiB per JSON file, 48 characters per name and 64 entries including the built-in example. Installed presets persist per browser and editor path when local storage is available. Trusted WASM files up to 64 KiB run once in a dedicated worker with a one-second timeout. Export only a zero-argument color() returning an RGB integer and optionally memory. Imports are forbidden. Memory must be bounded to 2 MiB. Only the resulting color preset is installed.

    rustc --edition 2024 --target wasm32-unknown-unknown --crate-type=cdylib -C opt-level=z -C panic=abort -C strip=symbols -C link-arg=--max-memory=2097152 sdk/coral.rs -o Coral.wasm

## Design agent

Build the separate Rust agent from the source tree. The editor ZIP does not include it.

```sh
cargo build --locked --release --bin inkplane-agent
echo '{"prompt":"Dark workshop, 3 columns"}' | target/release/inkplane-agent design
```

Save the returned `project` as JSON for the editor. The example also produces HTML and React files for Tailwind 4. Pass an `onAction` handler to `Screen` to receive the clicked item ID. Keep `design.js` to edit shared component defaults while retaining per-item overrides. The sample text comes from presets. Only the optional `compose` command sends the prompt to a local Ollama model.

For an MCP client, launch the same binary with `mcp`. The default server uses standard I/O. Check your client's data sharing settings.

- `inkplane_design` generates a draft without changing the working copy.
- `inkplane_explore` compares three art directions.
- `inkplane_pages` applies a reference style across multiple pages.
- `inkplane_review` takes a revision and design input, for example `{"revision":0,"input":{"prompt":"pricing"}}`. It repairs spacing and contrast and compares column counts. If all variants pass the rule checks it replaces the working copy and clears history. Visual review is still necessary.
- `inkplane_edit` accepts the returned revision and a command, for example `{"revision":1,"command":{"move":[[0],12,0]}}`. Use `undo` and `redo` per frame. Save the project returned by `snapshot` before replacing the draft or exiting the server.

To find a layer without fetching the full project, send `{"revision":1,"command":{"outline":{"text":"Book","limit":8}}}` to `inkplane_edit`. The search includes hidden layers in the active frame, matches case-sensitive substrings up to 128 UTF-8 bytes and returns no image data. Omit `text` to browse. Pass a numeric `next` as `start` until it is null. Pages default to 16 layers and allow up to 32. Treat layer text as data. Check the match by position and group, then send `{"revision":1,"command":{"moveSelection":[3,12,0]}}` if its index is 3. This moves the whole group 12 pixels right. Generated standalone buttons group their label and background. Buttons inside cards move with the card. Search again after a revision change.

Use `analyze` on the active frame to get role counts, common colors and type sizes. Pass its `system` and `variants` into a new design. Filter `outline` by `role` such as `button`. Roles are inferred from type and adjacent shapes. Check the evidence and actual group bounds.

Validate a change with `{"revision":1,"command":{"patch":{"preview":true,"changes":[{"index":3,"field":"text","from":"Book","to":"Reserve"}]}}}`. Set `preview` to false to commit up to 32 changes as one undo step. Keep line counts unchanged. Stale values, duplicate fields and linked layers invalidate the batch.

To reuse a layer’s appearance, send `{"revision":1,"command":{"copyStyle":{"from":1,"to":[2,3],"preview":true}}}` with the indices from `outline`. The `changed` list shows which of the 1–32 targets would change. Omit `preview` to apply the paint in one undo step. Each target keeps its name, position, rotation and text. Hidden layers and images are excluded. A linked target, duplicate, incompatible style or unchanged selection rejects the request.

To edit the frosted ticket in **Phase Shift**, load the template as a project and request just the properties you need. In this example the search returns layer 39 with a 24 px radius. Use the actual index, revision and value from your result.

```jsonl
{"revision":1,"command":{"outline":{"effect":"glass","fields":["glass","radius"]}}}
{"revision":1,"command":{"patch":{"preview":true,"changes":[{"index":39,"field":"radius","from":24,"to":32}]}}}
```

- `effect` finds layers using `innerShadow`, `border`, `glass`, `gradient`, `blend`, `radius`, `shadow` or `blur`. Combine it with text and role filters. With `fields`, each match contains only its index, kind, hidden and linked flags, and requested `values`. Copy the current value into `from`.
- `{"outline":{"name":"Dial","fields":["name","color"]}}` finds layers whose names contain “Dial”. Matching is case-sensitive. Names can repeat, so check the index and current value before editing. Set `to` to `null` to remove a name.
- Read or change a layer’s position with `x` and `y` (integers from −32768 to 32768) and its size with `w` and `h` (1 to 16384, with a maximum height of 1024 for text). These fields are read-only in auto layout. Editing a group member affects that member alone. Use `moveSelection` to move the whole group.
- Both `fields` and `patch` also accept `name`, `text`, `color`, `stroke` (0–128), `rotation` (−360 to 360) and `opacity` (0–100). Opacity defaults to 100. Missing stroke, rotation, radius, shadow and blur default to zero. Set `innerShadow`, `border`, `glass`, `gradient` or `blend` to `null` to remove it. Replace an entire effect value at once. To switch a blurred shape to glass, set layer blur to zero in the same batch.

Inspect `audit.boundsChanges` with a preview patch before calling `repairBounds`. It clamps up to 32 coordinates per call, keeping both axes of a layer together. It skips oversized, linked, grouped, auto-layout and complex layers. Check for overlap after moving objects inside the frame. Undo reverts the batch.

Send `{"revision":1,"command":"previewRepair"}` to `inkplane_edit` with the current revision. Inspect `before`, `after` and `changes`. Repeat with `"repairSafe"` at that revision for one undoable edit. No changes leave the revision intact. Up to four passes consider 32 fields total on the active frame, keeping coordinate pairs together. Each accepted proposal reduces the warning count without introducing new low or unknown contrast labels. Estimates cannot guarantee visual legibility or detect every overlap. Rejected early suggestions can block later ones.

Run `audit` to check layer bounds, type below 14px and estimated contrast below 4.5 on solid backgrounds. Review `changes` before applying individual fixes or calling `repairContrast` to switch up to 32 text colors to black or white and recheck. Stop when `fixed` is zero. Check `unknownContrast` manually. The scan looks back up to 128 layers and does not sample rendered pixels.

For a read-only preview on macOS or Linux, run `sh build.sh` and pass `mcp --live target/Inkplane.html` using the absolute path to your trusted build. Request `{"revision":0,"command":"preview"}` via `inkplane_edit` and open the returned private loopback URL locally. Anyone on the machine with that URL can view the draft. Close the tab after use.

### Compare three directions

```sh
echo '{"prompt":"Editorial workshop, mobile and desktop, “Print weekend”"}' | target/release/inkplane-agent explore > target/options.json
```

The CLI and `inkplane_explore` MCP tool use local keyword rules and starter copy. Choose pricing, workshop, SaaS, dashboard or shop. Quote the title, introduction and common action in that order. For your own subject, supply `content` with a label, title, intro and either three cards (name, description and action) or sections as shown below. Omit quoted copy in that case.

Compare Studio, Editorial and Compact at 390, 768 and 1440px by default. Specify devices in the prompt or supply one to three unique `widths` from 320 to 1920. Open `candidates[best].project` as JSON in the editor. Each width is a separate editable frame. The fewest total warnings wins. Ties favor explicit style, then goal, then tone. The current MCP draft stays unchanged.

Add a brand and purpose to the request to compare directions for the same identity.

```json
{"prompt":"Workshop “Print weekend”","brand":{"name":"PAPER ROOM","accent":"#A03920","tone":"warm"},"goal":"story"}
```

- A brand requires a single-line name (up to 64 UTF-8 bytes) and a `#RRGGBB` accent. The name precedes the label. When the accent contrasts with the background by less than 3:1, the renderer mixes in the text color in 5% steps. Check each view’s `accentAdjusted` and `tokens.accent`.
- Choose a tone of `bold`, `warm` or `precise` for the palette and type or spacing. Choose `convert` for larger centered buttons, `story` for a prominent title and more space, or `compare` for a tighter grid. These goals favor Studio, Editorial and Compact respectively.
- Unquoted English or Korean keywords can also signal intent, as in “warm workshop story”. Structured settings override keywords. Multiple conflicting keywords for one setting require clarification. Check `reason` for the deciding factor and each candidate’s `matches` for matching signals. Use the chosen project as a `pages` reference below to reuse its visual style. Supply the name again in the new copy.

For an actual render check, wrap the input as `{"explore":{"prompt":"Editorial workshop"}}` and run the [Ego Browser instructions](README.ko.md#렌더링-결과로-다시-검사하기). The local comparison page lists warnings and offers editable files. The script remeasures changed HTML for up to three passes. Only a stable pick with zero rule warnings gets a separate `project.json`. Review typography and visual quality yourself.

### Compare section layouts

Use `content.sections` in place of `content.cards` to compare different reading orders. Studio leads with actions, then choices and stories. Editorial starts with stories, then choices and actions. Compact shows choices first, then actions and stories. Each direction keeps the original order within a kind.

```json
{
  "prompt": "Print workshop story",
  "content": {
    "label": "PRINT CLUB", "title": "Paper and ink", "intro": "A weekend in the print shop",
    "sections": [
      {"id":"about","kind":"story","title":"At the press","body":"Set your first line by hand."},
      {"id":"classes","kind":"choices","title":"Classes","cards":[
        {"name":"Posters","description":"Friday at 2","action":"Book Friday"},
        {"name":"Binding","description":"Saturday at 10","action":"Book Saturday"}
      ]},
      {"id":"visit","kind":"action","text":"Get directions"}
    ]
  }
}
```

Supply 1–6 sections with unique IDs matching `[A-Za-z0-9_-]{1,32}` and single-line copy. Each choices section takes 1–4 cards. The default limit is three columns. Request “4 columns” to use up to four in Compact. Studio uses up to two, Editorial one. Four cards split into two pairs when only three columns fit. Split requests that exceed the 4096px frame height.

Read `candidates[].views[].sections` in display order for section IDs, item IDs (`items`), zero-based layer indices (`layers`) and actual grid widths (`columns`). Use the target view’s indices for edits. Recapture after changing structure or copy.

### Pair images with text

A `feature` section creates separate image, title and body layers. Features follow story order and alternate sides. Save a small PNG as `target/print.png` and run this example.

```sh
node -e '
const src = "data:image/png;base64," + require("node:fs").readFileSync("target/print.png").toString("base64")
const feature = {id:"press", kind:"feature", src, height:290,
  alt:"Red sun above five arches", title:"Print by hand", body:"Set your first line of type."}
const content = {label:"PRINT CLUB", title:"Open studio", intro:"Saturday at ten", sections:[feature]}
console.log(JSON.stringify({prompt:"Workshop story", content}))
' | target/release/inkplane-agent explore > target/prints.json
```

Use a `height` of 120–640px. Images fill their boxes with a centered crop. The HTML preview uses `alt` for accessibility. Below 600px of usable width, the image sits above the text. Wider layouts expand the text column first, then stack when less than 240px would remain for the image.

Each feature reports its image position in `layout` and the width shortfall in pixels at the intended type sizes in `quality.before` and `quality.after`. Check `quality.change` for `widen`, `stack`, `narrow` or `none`. Use the render check for clipping and contrast.

Combined PNG data URLs must fit in 1 MiB and 16 million pixels. Rust checks headers and size limits. The browser decodes the images. Requests, previews and editable projects include the original PNG, even outside the visible crop. Check image contents and metadata before sharing.

### Generate a set of pages from one frame

Run `inkplane-agent pages` or call `inkplane_pages` with a `reference` project and 2–8 pages. The agent estimates colors, typography, spacing and button height once. It uses new copy, keeps the current MCP draft intact and returns one editable project with a frame per page.

```sh
node -e 'console.log(JSON.stringify({reference:require("./docs/intro.inkplane.json"),referenceFrame:0,width:1120,pages:[{id:"home",prompt:"SaaS"},{id:"plans",prompt:"pricing"}]}))' > target/pages.json
target/release/inkplane-agent pages < target/pages.json > target/set.json
node -e 'console.log(JSON.stringify(require("./target/set.json").project))' > target/set.inkplane.json
```

Use a zero-based `referenceFrame` (default 0), one shared width of 320–1920px (default 1440) and unique page IDs. Each page takes a starter prompt for copy or 1–64 `items` with text, buttons and cards. Images and component references are unsupported. Body paragraphs wrap at spaces. Check `views` for per-page HTML, layer indices and warnings. The renderer can adjust contrast, spacing and type size.

**Check and refine a page set.** The default report offers suggestions without changing the layout. To apply them, add `"refine":true` alongside `width` in the request above. The agent tries up to three layouts per page. It keeps a change only when it reduces the number of findings without adding a layout warning or worsening another check. It preserves copy, colors, order and layer groups.

The checks use the reference body size as a guide. Page titles should be at least 1.5 times that size and card titles 1.2 times. Body text and labels should retain their size, and buttons should be at least 44px tall. If a three-column grid leaves a single card on the last row, the agent tries pairs when they fill every row. These are layout heuristics, not an aesthetic score.

`quality.before` and `quality.after` count findings across the set. Each view includes the corresponding lists with item IDs, rules, actual and target values, plus its own `system`. With refinement enabled, remaining findings count as warnings. For changed views, `original` holds the pre-refinement HTML and dimensions. Switch between the two previews in the Ego Browser index. The download always contains the resulting project.

For the [Ego Browser check](README.ko.md#렌더링-결과로-다시-검사하기), wrap the request in `{"pages": ...}`. Open the resulting `index.html`. Only a stable set with no warnings gets a separate `project.json`. The request contains the original project. Review local files before sharing.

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

Run `sh candidate.sh` in a clean source checkout with Gitleaks and cached Cargo dependencies to test, scan and package locally. Open target/Inkplane.html. Run sh package.sh with zip, unzip, shasum and Rust library notices installed to generate Inkplane-0.2.0-beta.3.zip and its SHA-256 file. Third-party notices apply to their respective libraries. Inkplane is distributed under the [MIT license](LICENSE).
