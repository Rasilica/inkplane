//! Every command with what it takes. The command line, the tools offered to language models
//! and the check for misspelled arguments all come from this list.

use super::value::Object;
use crate::doc::Result;
use serde_json::{Value, json};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    /// Changes nothing.
    Read,
    /// Changes the document and can be part of a transaction.
    Edit,
    /// Works on the session: history, selection, transactions.
    Control,
}

#[derive(Debug, Clone, Copy)]
pub struct Entry {
    pub name: &'static str,
    pub role: Role,
    pub about: &'static str,
    /// Lines of `name: type - about`. A `?` after the name marks an optional argument.
    params: &'static str,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Param {
    pub name: &'static str,
    pub kind: &'static str,
    pub about: &'static str,
    pub required: bool,
}

const fn entry(name: &'static str, role: Role, about: &'static str, params: &'static str) -> Entry {
    Entry { name, role, about, params }
}

use Role::{Control, Edit, Read};

pub const ENTRIES: &[Entry] = &[
    entry("get_document", Read, "Pages, counts and version of the document. Start here.", "library?: string - look at this open library instead"),
    entry("get_page", Read, "The layers of a page.", "id?: string - page, by default the current one\ndepth?: integer - levels below the page, 1 by default"),
    entry("get_selection", Read, "The selected layers with all their properties.", "depth?: integer - levels inside each layer, 0 by default"),
    entry("get_node", Read, "A layer with all its properties.", "id: string - layer\ndepth?: integer - levels inside it, 0 by default\noutline?: boolean - only kind, name and box\nlibrary?: string - look in this open library instead"),
    entry(
        "get_motion",
        Read,
        "What moves in the frame around a layer: its duration, and each animated layer with the keyframes of its fields. The same as the properties `timeline` of the frame and `motion` of the layers.",
        "id: string - the frame, or a layer in it\ntime?: number - also say what every animated field is at this second",
    ),
    entry("get_control", Read, "How a layer behaves as a control while a prototype plays (its property `behaviour`, such as {\"kind\": \"SWITCH\"}): the parts and the variants that were found for it, and what is missing. Kinds are BUTTON, TEXT_FIELD, TEXT_AREA, NUMBER_FIELD, TOGGLE, SWITCH, CHECKBOX, RADIO, RADIO_GROUP, TOGGLE_GROUP, SLIDER, PROGRESS, TABS, TAB, COLLAPSIBLE, ACCORDION, POPOVER, TOOLTIP, HOVER_CARD, MENU, SELECT and DIALOG. Parts are named by their layers: items, trigger, content, track, fill, thumb, text, mark, increase, decrease, close.", "id: string - layer"),
    entry("get_statuses", Read, "The statuses of the document, such as ready for development, and the frames, components and sections that have one. Give one with update_node and `status`: its id or name, or null.", "page?: string - only the layers of this page"),
    entry("get_slides", Read, "The frames of a page as slides, in the order they are shown: row by row, from left to right. The property `slide` of a frame says how it is shown.", "page?: string - page, the current one by default"),
    entry(
        "query_nodes",
        Read,
        "Find layers. All given conditions have to fit.",
        "in?: string - layer or page to search, or `document`; the current page by default\ntype?: any - kind such as TEXT, or a list of kinds\nname?: string - part of the name\ntext?: string - part of the characters\nfontFamily?: string - font used\ncolor?: string - solid color used in fills or strokes\ncomponent?: string - main component of an instance\nvisible?: boolean - state\nxpath?: string - XPath 1.0 with layer kinds as elements and properties as attributes, such as //FRAME[@name='Card']//TEXT[@fontSize > 20]\ninsideInstances?: boolean - search inside instances too\nfull?: boolean - all properties instead of an outline\nlimit?: integer - at most this many, 100 by default\noffset?: integer - skip this many\nlibrary?: string - look in this open library instead",
    ),
    entry(
        "find_text",
        Read,
        "Every place where texts hold some characters, inside instances too.",
        "find: string - characters to look for, never a pattern\nin?: string - layer or page to search, or `document`; the current page by default\nmatchCase?: boolean - tell capitals apart\nwholeWord?: boolean - only whole words\nnames?: boolean - look in the names of layers too\nlimit?: integer - at most this many, 200 by default\noffset?: integer - skip this many",
    ),
    entry(
        "analyze_design",
        Read,
        "What a page is made of and how often: colors with the variables and styles behind them, colors that are nearly the same, text styles, gaps and paddings, corner radii, and layers built alike that could become a component.",
        "id?: string - layer or page, or `document`; the current page by default\nparts?: array - only some of colors, texts, spacing, corners and repeats\nlimit?: integer - at most this many of each, 30 by default",
    ),
    entry("find_icons", Read, "Lucide icons by words such as `arrow left`, the best first. create_node makes one with type ICON.", "query: string - words\nlimit?: integer - at most this many, 20 by default\nsvg?: boolean - with their SVG"),
    entry("get_layout", Read, "Boxes [x, y, width, height] on the page of a layer and what is inside.", "id: string - layer\ndepth?: integer - levels inside it, 1 by default"),
    entry("get_styles", Read, "Shared styles.", "library?: string - of this open library instead"),
    entry("get_variables", Read, "Variable collections with modes and values.", "library?: string - of this open library instead"),
    entry("get_components", Read, "Components, their variants, properties and number of instances.", "library?: string - of this open library instead"),
    entry(
        "export_component_map",
        Read,
        "Components on a page, possible props and how often each screen uses them. Watch nextOffset for more.",
        "page?: string - name or id, the current page by default\nlimit?: integer - at most this many rows per list, 100 by default\noffset?: integer - skip this many rows of each list",
    ),
    entry("get_libraries", Read, "Libraries that are open or that the document took something from, and what has changed in them since.", ""),
    entry("get_fonts", Read, "Fonts the document uses, which of them are missing, and the fonts available.", ""),
    entry("get_vector", Read, "Points and segments of a vector layer.", "id: string - vector layer"),
    entry("export_tokens", Read, "Variables as design tokens or CSS custom properties, or with the text styles as a DESIGN.md that language models read.", "format?: JSON|CSS|DESIGN_MD - JSON by default\nname?: string - name of the design in a DESIGN.md"),
    entry(
        "get_markdown",
        Read,
        "What layers say as Markdown. A spec gives back the text it was made from, with what was changed on the canvas since. In other designs large texts become headings.",
        "id?: string - layer or page, the current page by default\nids?: array - or several layers\npictures?: boolean - put pictures into the text as data; otherwise they are named as image:hash",
    ),
    entry(
        "inspect_design",
        Read,
        "Problems in a layer or page: cut text, overlaps, layers outside their frame, uneven spacing, low contrast, colors and fonts that match no style, missing images and fonts, empty or hidden layers, small touch targets.",
        "id?: string - layer or page, the current page by default\nchecks?: array - only these checks\nlimit?: integer - at most this many problems, 200 by default",
    ),
    entry(
        "render_node",
        Read,
        "A picture of layers or of a page as PNG, to check how it looks. With a transaction it shows the changes that are not applied yet.",
        "id?: string - layer or page, the current page by default\nids?: array - or several layers\ntime?: number - as it is at this second of its motion\nmaxSize?: number - longest side in pixels, 1024 by default\nregion?: array - only [x, y, width, height] of the page\nbackground?: string - color behind it, white by default\ncompare?: boolean - also return the picture before the transaction, and where the two differ\nlibrary?: string - look in this open library instead",
    ),
    entry(
        "export_image",
        Read,
        "Layers as a file in base64. SVG, PDF and PPTX keep shapes and text; a PDF gets a page for each layer, and a PPTX a slide for each layer or each frame of a page. LOTTIE and DOTLOTTIE are animations of what moves, with text as shapes.",
        "id?: string - layer or page, the current page by default\nids?: array - or several layers\nformat?: PNG|JPG|WEBP|SVG|PDF|PPTX|LOTTIE|DOTLOTTIE - PNG by default\ntime?: number - as it is at this second of its motion\nscale?: number - pixels for each unit, 1 by default\nwidth?: number - or the width in pixels\nheight?: number - or the height in pixels\nmaxSize?: number - or the longest side in pixels\nquality?: integer - 1 to 100 for JPG\ncolorProfile?: DOCUMENT|SRGB|DISPLAY_P3 - color space of a PNG, JPG or WEBP, the document's by default\nbackground?: string - color behind it, transparent by default\ncropped?: boolean - without shadows and strokes outside the layer\noutlineText?: boolean - text in SVG as shapes, which look the same everywhere; true by default\nnames?: boolean - keep layer names as ids in SVG\nanimated?: boolean - an SVG that moves as its layers do, with text as shapes\nlibrary?: string - look in this open library instead",
    ),
    entry(
        "export_code",
        Read,
        "Layers as HTML with CSS, React, Vue, Storybook stories or the JSX create_from_jsx reads. Auto layout becomes flex or grid, shapes SVG. Says what looks different.",
        "id?: string - layer or page, the current page by default\nids?: array - or several layers\nformat?: HTML|REACT|VUE|CSS|STORYBOOK|DESIGN_JSX - HTML by default; STORYBOOK is a .stories.jsx module; DESIGN_JSX keeps the layers themselves for create_from_jsx\nstyles?: CSS|TAILWIND - CSS by default\nembed?: boolean - put pictures inside the code instead of naming them\ncomponent?: object - STORYBOOK only: an existing component by from and name (or default), with optional props mapping design names to prop names\npreview?: string - STORYBOOK only: module of definePreview, for CSF 4",
    ),
    entry(
        "create_node",
        Edit,
        "Create a layer, or a whole tree with `children`. Any property update_node knows can be given beside these.",
        "type: string - FRAME, SECTION, GROUP, COMPONENT, INSTANCE, RECTANGLE, ELLIPSE, POLYGON, STAR, LINE, ARROW, VECTOR, BOOLEAN_OPERATION, TEXT, SLICE, COMPONENT_SET with its components as children, SVG with the text of one in `svg`, ICON with the name of a Lucide icon in `icon`, or STICKY, SHAPE_WITH_TEXT and CONNECTOR with what create_sticky, create_shape and create_connector take\nparent?: string - layer or page, the current page by default\nindex?: integer - place among its siblings from the back, on top by default\nchildren?: array - layers inside, from back to front\nref?: string - name that returns the id in `refs` and can be used as $name later in a transaction\ninset?: array - instead of x and y, distances to the top, right, bottom and left side of the layer around, null for sides that do not matter\nsvgPath?: string - path data of a VECTOR\nfillRule?: NONZERO|EVENODD - what the path encloses, NONZERO by default\nslots?: array - what an INSTANCE shows in its slots, each {name, children}\ncolor?: any - of an ICON, given like fills; black by default\niconStroke?: number - line weight of an ICON on its grid of 24, 2 by default\n...",
    ),
    entry(
        "create_from_jsx",
        Edit,
        "Create layers from JSX such as <Frame name=\"Card\" flex=\"col\" gap={8} p={16} bg=\"#FFF\" rounded={12}><Text size={16} weight=\"bold\">Title</Text></Frame>. Nothing in it runs: values are texts, numbers, true, false, null, lists and objects. export_code with DESIGN_JSX writes layers this way.",
        "jsx: string - Elements: Frame, Text (with Span, Paragraph list=\"ordered|unordered\" level, br), Rectangle, Ellipse (startAngle, endAngle, innerRadius), Polygon and Star (points), Line, Arrow, Vector (d), Boolean (op), Group, Section, Icon (Lucide name, size, color), Svg (svg), Component, ComponentSet, Instance (of, a name or id; its properties as attributes, or in properties; overrides={{\"Row/Label\": {text: \"Hi\"}}}), Sticky, Shape (kind), Connector (from, to: the name or id of elements before it). Short names: w h (number, \"fill\", \"hug\"), minW maxW minH maxH, x y, position=\"absolute\", top right bottom left, flex=\"row|col\", gap rowGap columnGap wrap, justify=\"start|center|end|between\", items=\"start|center|end|baseline|stretch\", grow, p px py pt pr pb pl, grid columns=\"1fr 200 auto\" rows colStart rowStart colSpan rowSpan, bg, color, stroke strokeWidth strokeAlign strokeDash, rounded roundedTL.., shadow (as box-shadow), blur, backdropBlur, opacity, rotate flipX flipY, overflow, hidden, size font weight italic lineHeight letterSpacing textAlign textCase textDecoration truncate maxLines href, keyframes timeline. Any property update_node knows works too. Colors can be CSS colors or gradients, or variable(\"Name\"), which numbers take as well. Inside a Component text={property(\"Label\", \"Hi\")}, visible={property(..)} and of={property(..)} make properties of it\nparent?: string - layer or page, the current page by default\nindex?: integer - place among its siblings from the back, on top by default\nx?: number - position of all together\ny?: number - position",
    ),
    entry(
        "import_svg",
        Edit,
        "Turn an SVG into layers in a new frame: shapes as editable vectors, text as text. What cannot be kept is counted in `skipped`.",
        "svg: string - the file as text\nparent?: string - layer or page, the current page by default\nindex?: integer - place among the siblings\nx?: number - position\ny?: number - position\nname?: string - name of the frame",
    ),
    entry(
        "import_design",
        Edit,
        "Add a design saved by the first Inkplane as .inkplane.json, or loose layers in that format.",
        "document: any - the file as text or as an object\nparent?: string - layer or page, the current page by default\nx?: number - position\ny?: number - position\nname?: string - name of the new layer",
    ),
    entry(
        "import_web_page",
        Edit,
        "Turn supplied HTML into an editable web frame. No network or scripts. Its address (without query or fragment) and viewport are recorded.",
        "html: string - HTML or a saved web archive (MHTML)\nurl?: string - HTTP or HTTPS source; an archive has its own\nfiles?: array - sheets and pictures it names: {url, type, text or data (base64)}; find_web_files lists them\nwidth?: integer - 240 to 7680, default 1440\nheight?: integer - 240 to 4320, default 900\nname?: string - title\nparent?: string - page or frame\nx?: number - position, otherwise beside existing work\ny?: number - position",
    ),
    entry(
        "find_web_files",
        Read,
        "Addresses of style sheets and pictures that import_web_page with the same html, url, files and size would leave out. Ask again after adding sheets, which can name more.",
        "html: string - HTML or a web archive\nurl?: string - its address\nfiles?: array - those already there, as in import_web_page\nwidth?: integer - 240 to 7680, default 1440\nheight?: integer - 240 to 4320, default 900",
    ),
    entry(
        "import_file",
        Edit,
        "Add a file of another program as layers: Sketch, Pencil (.pen), Pixso (.pix), Lottie (.json or .lottie, which keeps moving), draw.io, Mermaid, Markdown, the JSX of create_from_jsx, or a web page (HTML with its CSS inside). Give its text, or its bytes as base64.",
        "text?: string - the file as text\ndata?: string - or the file as base64\nname?: string - name of the frame around a diagram\nparent?: string - layer or page, the current page by default\nx?: number - position\ny?: number - position\npages?: boolean - make pages of its pages, the default for a file with several\nwidth?: number - width of the window for a web page, 1440 by default",
    ),
    entry(
        "create_spec",
        Edit,
        "Write a document beside the designs: a frame with the headings, lists, tables, code and pictures of a Markdown text as editable layers. On a line of its own ::instance{component=\"Name\" variant=\"State=Hover\"} shows a component, and ::tokens{collection=\"Name\"} the variables of a collection. The front matter of a DESIGN.md (colors, typography, rounded, spacing) becomes variables and text styles.",
        "markdown: string - the text\nname?: string - name of the frame, the first heading by default\nparent?: string - layer or page, the current page by default\nx?: number - position\ny?: number - position\nwidth?: number - width of the frame, 720 by default",
    ),
    entry("set_spec", Edit, "Give a spec another text. Blocks that stay the same keep their layers, so start from what get_markdown returns.", "id: string - the frame of the spec\nmarkdown: string - the whole text"),
    entry("create_slide", Edit, "Add an empty slide that looks like the one before it.", "page?: string - page, the current one by default\nafter?: string - slide it comes after, the last one by default\nname?: string - name"),
    entry("set_statuses", Edit, "Choose the statuses layers of this document can have, in the order they are listed. `ready` and `done` are the two that Figma shows too.", "statuses: array - each with `name`, `color` and `id`; a new one needs no id\nmoves?: object - for the id of a status that is gone, the id its layers get instead. Otherwise they have none"),
    entry("arrange_slides", Edit, "Show the slides of a page in another order. They take each other's places on the page.", "ids: array - every slide of the page in the order wanted"),
    entry(
        "create_sticky",
        Edit,
        "Add a sticky note for a board. It grows with its text.",
        "text?: string - what it says\ncolor?: string - YELLOW by default, ORANGE, RED, PINK, VIOLET, BLUE, TEAL, GREEN, GRAY, WHITE or a color as #RRGGBB\nx?: number - position\ny?: number - position\nwidth?: number - 240 by default\nheight?: number - least height, 240 by default\nparent?: string - layer or page, the current page by default",
    ),
    entry(
        "create_shape",
        Edit,
        "Add a shape with a text in its middle, for diagrams. The property `board` of the frame names the shape, and can be set to another one.",
        "shape?: string - SQUARE by default, ROUNDED_RECTANGLE, ELLIPSE, DIAMOND, TRIANGLE_UP, TRIANGLE_DOWN, PARALLELOGRAM_RIGHT, PARALLELOGRAM_LEFT, TRAPEZOID, PENTAGON, HEXAGON, OCTAGON, STAR, PLUS, ARROW_LEFT, ARROW_RIGHT, CHEVRON, SPEECH_BUBBLE, SHIELD, ENG_DATABASE, ENG_QUEUE, ENG_FILE, ENG_FOLDER, PREDEFINED_PROCESS, INTERNAL_STORAGE, MANUAL_INPUT, DOCUMENT_SINGLE, DOCUMENT_MULTIPLE, SUMMING_JUNCTION or OR\ntext?: string - what it says\ncolor?: string - of the shape, a name create_sticky knows or #RRGGBB\nstrokeColor?: string - of its border\nx?: number - position\ny?: number - position\nwidth?: number - 200 by default\nheight?: number - least height, 120 by default\nparent?: string - layer or page, the current page by default",
    ),
    entry(
        "create_connector",
        Edit,
        "Join two layers with a line that follows them when they move. Its property `connector` says what it joins and how it runs, and can be set.",
        "from: any - layer it starts at, or a point {x, y} on the page\nto: any - layer it ends at, or a point\nfromSide?: AUTO|TOP|RIGHT|BOTTOM|LEFT - AUTO by default\ntoSide?: AUTO|TOP|RIGHT|BOTTOM|LEFT - AUTO by default\nline?: ELBOWED|STRAIGHT|CURVED - ELBOWED by default\nstartCap?: string - NONE by default, or a cap as strokeCap has them\nendCap?: string - ARROW_LINES by default\nlabel?: string - text on the line\ncolor?: string - of the line\nweight?: number - of the line, 2 by default",
    ),
    entry("set_label", Edit, "Write on a connector. Without a text its label goes.", "id: string - connector\ntext?: string - what the label says"),
    entry("add_next", Edit, "Add an empty note or shape beside one like it, with a connector between them.", "id: string - the sticky note or shape\nside?: TOP|RIGHT|BOTTOM|LEFT - RIGHT by default\ntext?: string - what the new one says"),
    entry(
        "create_mind_map",
        Edit,
        "Make a mind map from an indented text with one topic on each line. Topics keep their places beside the one they belong to when some are added, removed or get another text.",
        "outline: string - the topics, deeper ones indented further\ntitle?: string - first topic, when the text has several at the top\nx?: number - position of the first topic\ny?: number - position\nparent?: string - layer or page, the current page by default",
    ),
    entry("add_topic", Edit, "Add a topic to a mind map.", "to?: string - topic it belongs to\nafter?: string - or the topic it comes after\ntext?: string - what it says"),
    entry(
        "animate",
        Edit,
        "Give layers a common movement as keyframes, which can be changed afterwards. The frame on the page around them plays it.",
        "id?: string - layer\nids?: array - or several layers\npreset: FADE_IN|FADE_OUT|MOVE_IN|MOVE_OUT|SCALE_IN|SCALE_OUT|SPIN|PULSE|SHAKE|BOUNCE|BLINK|DRAW - the movement; DRAW lets the stroke draw itself\nstart?: number - second it begins, 0 by default\nduration?: number - seconds it takes\nstagger?: number - seconds each layer begins after the one before it\nside?: LEFT|RIGHT|TOP|BOTTOM - where MOVE_IN comes from and MOVE_OUT goes to, BOTTOM by default\ndistance?: number - how far, 40 by default\ntimes?: integer - turns of a SPIN, or how often the others happen\neasing?: any - as in set_keyframes",
    ),
    entry(
        "set_keyframes",
        Edit,
        "Set keyframes of one field of a layer, in place of those at the same moments. Between two keyframes the value follows the easing of the later one. Set how long the frame plays with its property `timeline`: {duration, loop, autoplay}.",
        "id?: string - layer\nids?: array - or several layers\nfield: string - x and y (away from its place), rotation (clockwise degrees), scaleX, scaleY, width, height, opacity, cornerRadius, strokeWeight, trimStart, trimEnd (part of the stroke that is drawn, 0 to 1), path (of a vector, as SVG path data), fills/0/color, fills/0/opacity, strokes/0/color, strokes/0/opacity, effects/0/color, effects/0/radius, effects/0/spread, effects/0/offsetX or effects/0/offsetY\nkeyframes: array - each {time, value, easing}. time is in seconds. Without value it is what the layer has at that moment. easing is INOUT_CUBIC by default, another name as in prototypes, HOLD, [x1, y1, x2, y2] or a spring {stiffness, damping, mass} that comes to rest at the keyframe\nreplace?: boolean - drop the other keyframes of the field",
    ),
    entry("remove_keyframes", Edit, "Take keyframes away.", "id?: string - layer\nids?: array - or several layers\nfield?: string - only of this field\ntimes?: array - only those at these seconds"),
    entry("create_page", Edit, "Add a page.", "name?: string - name\nindex?: integer - place among the pages"),
    entry(
        "update_node",
        Edit,
        "Set properties of layers. Layers inside an instance get an override.",
        "id?: string - layer\nids?: array - or several layers\nset: object - properties as get_node shows them\nexpect?: object - properties that must still have these values, or nothing is changed",
    ),
    entry("delete_node", Edit, "Delete layers. Inside an instance they are hidden.", "id?: string - layer\nids?: array - or several layers"),
    entry(
        "move_node",
        Edit,
        "Move layers by a distance, to another parent, or to another place in the order.",
        "id?: string - layer\nids?: array - or several layers\nby?: array - [x, y] in page units\nparent?: string - new parent; the layer stays where it is on the page\nindex?: integer - place among the siblings from the back",
    ),
    entry("reorder", Edit, "Move layers in front of or behind their siblings.", "id?: string - layer\nids?: array - or several layers\nto: FRONT|FORWARD|BACKWARD|BACK - direction"),
    entry(
        "duplicate_node",
        Edit,
        "Copy layers with everything inside.",
        "id?: string - layer\nids?: array - or several layers\nparent?: string - where the copies go, by default beside the originals\nindex?: integer - place among the siblings\nby?: array - [x, y] to move the copies by",
    ),
    entry(
        "set_text",
        Edit,
        "Replace a range of a text or style it. Offsets count UTF-16 units; without them the whole text is meant.",
        "id: string - text layer\nstart?: integer - first character\nend?: integer - after the last character\ntext?: string - new characters, which take the style before them\nstyle?: object - fontFamily, fontStyle, fontWeight, fontSize, fills, textDecoration and other text properties for the range",
    ),
    entry(
        "replace_text",
        Edit,
        "Put other characters in place of those found. Styles stay, components come before their instances, and locked layers are left alone.",
        "find: string - characters to look for, never a pattern\nwith: string - what comes in their place\nin?: string - layer or page, or `document`; the current page by default\nid?: string - only this layer\nids?: array - or only these layers\nstart?: integer - only the match at this place\nmatchCase?: boolean - tell capitals apart\nwholeWord?: boolean - only whole words\nkeepCase?: boolean - give the new characters the capitals of the old ones; on unless matchCase is",
    ),
    entry("group", Edit, "Group layers.", "ids: array - layers"),
    entry("frame_selection", Edit, "Put layers into a new frame.", "ids: array - layers"),
    entry("ungroup", Edit, "Dissolve groups and frames.", "id?: string - layer\nids?: array - or several layers"),
    entry("boolean", Edit, "Combine shapes so that they stay editable.", "ids: array - layers\noperation: UNION|SUBTRACT|INTERSECT|EXCLUDE - how"),
    entry("mask", Edit, "Use the lowest layer as a mask for the others, or switch masking of one layer.", "id?: string - layer\nids?: array - or several layers"),
    entry("flatten", Edit, "Turn layers into one vector.", "id?: string - layer\nids?: array - or several layers"),
    entry("outline_stroke", Edit, "Turn strokes into filled vectors.", "id?: string - layer\nids?: array - or several layers"),
    entry("split_segment", Edit, "Add a point to a vector.", "id: string - vector layer\nsegment: integer - number of the segment\nat?: number - place along it from 0 to 1"),
    entry("remove_vertex", Edit, "Remove points of a vector.", "id: string - vector layer\nvertices: array - numbers of the points"),
    entry("align", Edit, "Align layers to each other, or one layer to its parent.", "id?: string - layer\nids?: array - or several layers\nto: LEFT|CENTER|RIGHT|TOP|MIDDLE|BOTTOM - edge or center"),
    entry("distribute", Edit, "Space layers evenly.", "ids: array - layers\naxis: HORIZONTAL|VERTICAL - direction\ngap?: number - exact distance"),
    entry("flip", Edit, "Mirror layers.", "id?: string - layer\nids?: array - or several layers\naxis: HORIZONTAL|VERTICAL - direction"),
    entry("rotate", Edit, "Turn layers clockwise around their center.", "id?: string - layer\nids?: array - or several layers\nby: number - degrees"),
    entry("scale", Edit, "Resize layers with their strokes, text and effects.", "id?: string - layer\nids?: array - or several layers\nby: number - factor"),
    entry(
        "set_auto_layout",
        Edit,
        "Arrange the children of a frame in a row, column or grid. Without layoutMode it is read from where they stand.",
        "id?: string - frame\nids?: array - or several frames\nlayoutMode?: HORIZONTAL|VERTICAL|GRID|NONE - direction\nitemSpacing?: number - distance between children\npadding?: any - number or [top, right, bottom, left]\nprimaryAxisAlignItems?: MIN|CENTER|MAX|SPACE_BETWEEN - along the direction\ncounterAxisAlignItems?: MIN|CENTER|MAX|BASELINE - across it\nlayoutWrap?: WRAP|NO_WRAP - start new lines\ncounterAxisSpacing?: number - distance between lines\nlayoutSizingHorizontal?: FIXED|HUG|FILL - width\nlayoutSizingVertical?: FIXED|HUG|FILL - height\n...",
    ),
    entry("create_component", Edit, "Turn layers into main components.", "id?: string - layer\nids?: array - or several layers"),
    entry("combine_variants", Edit, "Make a set of variants out of components.", "ids: array - components"),
    entry("set_variant", Edit, "Set the variant properties of a component in a set.", "id: string - variant\nvalues: object - value by property, such as {\"State\": \"Hover\"}"),
    entry(
        "create_instance",
        Edit,
        "Place an instance of a component.",
        "component: string - component or set\nlibrary?: string - open library the component is from; it is copied when it is not here yet\nparent?: string - layer or page, the current page by default\nindex?: integer - place among the siblings\nx?: number - position\ny?: number - position\nset?: object - properties, such as componentProperties",
    ),
    entry(
        "import_from_library",
        Edit,
        "Copy components, styles or variables of an open library into the document, to use them here. What is here already is not copied again.",
        "library: string - open library\nids: array - what to copy, by its ids there",
    ),
    entry(
        "update_library",
        Edit,
        "Bring what the document took from a library up to date. Instances keep their own changes.",
        "library: string - open library\nfrom?: string - name the library had when things were taken from it, if it has another one now",
    ),
    entry("reset_instance", Edit, "Drop the overrides of instances or of layers inside them.", "id?: string - layer\nids?: array - or several layers"),
    entry("detach_instance", Edit, "Turn instances into plain layers.", "id?: string - instance\nids?: array - or several instances"),
    entry("expose_property", Edit, "Let instances set a property of a layer inside a component.", "id: string - layer inside the component\nproperty: visible|characters|mainComponent|slot - what. A slot is a frame whose layers each instance can replace\nname?: string - name of the property"),
    entry("create_style", Edit, "Create a shared style. Its look is given as for a layer: fills, effects, layoutGrids or text properties.", "type: FILL|TEXT|EFFECT|GRID - kind\nname: string - name, with / for folders\n..."),
    entry("set_color_profile", Edit, "Choose the color space of the document. Display P3 has stronger reds and greens than sRGB.", "profile: SRGB|DISPLAY_P3 - color space\nconvert?: boolean - change the numbers so colors look the same, true by default. Otherwise the numbers stay and colors look different"),
    entry("create_collection", Edit, "Create a variable collection.", "name: string - name\nmodes?: array - names of the modes, such as Light and Dark"),
    entry("edit_mode", Edit, "Add a mode to a collection, rename or remove one.", "collection: string - collection\nmode?: string - existing mode; without it a new one is added\nname?: string - new name\nremove?: boolean - remove it"),
    entry(
        "create_variable",
        Edit,
        "Create a variable.",
        "collection: string - collection\nname: string - name, with / for folders\ntype: COLOR|FLOAT|STRING|BOOLEAN - kind\nvalue?: any - value in every mode; {\"alias\": name} takes it from another variable, and {\"formula\": \"{space} * 2\"} works it out from others with + - * / == != < <= > >= and or not if(a, b, c) text(a) truthy(a)\nvalues?: object - value by mode\ndescription?: string - purpose",
    ),
    entry("set_variable", Edit, "Change a variable.", "id: string - id or name\nvalue?: any - value in the first mode, as for create_variable\nvalues?: object - value by mode\nname?: string - new name\ndescription?: string - purpose"),
    entry(
        "apply_design_tokens",
        Edit,
        "Create or update variables and styles from design tokens in the W3C format.",
        "tokens?: object - tokens for one mode\nmodes?: object - or tokens by mode\nmode?: string - mode for `tokens`\ncollection?: string - collection, `Tokens` by default",
    ),
    entry(
        "add_image",
        Control,
        "Keep a picture for fills. Use the returned hash as {\"type\": \"IMAGE\", \"image\": hash, \"scaleMode\": \"FILL\"}.",
        "data: string - PNG, JPEG, WebP or GIF in base64",
    ),
    entry(
        "make_picture",
        Control,
        "Make a picture for fills from a mesh of colors or from shader code. Use the returned hash as {\"type\": \"IMAGE\", \"image\": hash, \"scaleMode\": \"CROP\"}. It is drawn anew for the size of its layer.",
        "mesh?: object - {\"columns\": 2-16, \"rows\": 2-16, \"points\": [{\"color\": \"#RRGGBB\", \"at\"?: [x, y] from 0 to 1, \"left\"|\"right\"|\"up\"|\"down\"?: [dx, dy] of a handle}, …]} row by row\nshader?: object - {\"code\": \"half4 main(float2 p) { … }\" in SkSL or GLSL, with `uniform float2 size` for the size of the layer, \"values\"?: {uniform: number, list, color or boolean}}\nwidth?: number - width of the layer, for the picture other programs see\nheight?: number - height of the layer\ndraft?: boolean - other programs need not see it yet",
    ),
    entry(
        "vectorize",
        Control,
        "Trace how a layer looks, such as a picture, into vector shapes of plain colors in a frame that takes its place.",
        "id: string - layer to trace\ncolors?: integer - colors to keep, 2 to 64; 12 by default\nsimplify?: number - 0 keeps every speck and 1 only what is big; 0.1 by default\nsmooth?: number - 0 keeps corners and 1 rounds everything; 0.5 by default\ndropBackground?: boolean - leave out the color around the border\nkeep?: boolean - keep the layer below the shapes\npreview?: boolean - change nothing and return the shapes as SVG",
    ),
    entry("get_recipe", Read, "The mesh or the shader that a picture was made from, with what can be set in it.", "image: string - hash of the picture"),
    entry(
        "copy_nodes",
        Control,
        "Layers as clipboard text, with the components, styles, variables and pictures they need.",
        "id?: string - layer; the selection by default\nids?: array - or several layers",
    ),
    entry(
        "paste_nodes",
        Control,
        "Add layers from clipboard text made here or by Figma.",
        "html: string - clipboard text\nparent?: string - layer or page, the current page by default\nindex?: integer - place among the siblings\nat?: array - [x, y] on the page for their middle; without it they go where they were",
    ),
    entry("set_page", Control, "Show a page.", "id: string - page"),
    entry("set_selection", Control, "Select layers.", "ids: array - layers"),
    entry("undo", Control, "Take back the last step.", ""),
    entry("redo", Control, "Repeat the last step taken back.", ""),
    entry(
        "begin_transaction",
        Control,
        "Start changes that nobody sees until they are applied. Give the returned id as `transaction` to other commands.",
        "label?: string - name of the step",
    ),
    entry(
        "validate_changes",
        Control,
        "What a transaction changed and which problems it adds.",
        "transaction: string - transaction",
    ),
    entry(
        "apply_transaction",
        Control,
        "Apply a transaction as one step, or run a list of commands as one. Nothing is changed when a command fails, when a layer was changed meanwhile, or when new errors appear.",
        "transaction?: string - transaction to apply\ncommands?: array - or commands as {name, args}; $name stands for the id of an earlier layer made with that ref\nlabel?: string - name of the step\nbaseVersion?: integer - version the commands were made for\ndryRun?: boolean - only report\nallowProblems?: boolean - apply even with new errors",
    ),
    entry("rollback_transaction", Control, "Throw a transaction away.", "transaction: string - transaction"),
];

/// Commands a language model gets as tools of their own. It looks up the others.
pub const TOOLS: &[&str] = &[
    "get_document", "get_page", "get_selection", "get_node", "query_nodes", "get_layout", "get_styles", "get_variables", "get_components", "export_component_map",
    "inspect_design", "render_node", "create_node", "update_node", "delete_node", "move_node", "duplicate_node", "set_text", "set_auto_layout",
    "create_component", "create_instance", "apply_design_tokens", "import_svg", "import_web_page", "create_from_jsx", "export_code", "begin_transaction", "validate_changes", "apply_transaction",
    "rollback_transaction", "undo",
];

impl Entry {
    pub fn params(&self) -> impl Iterator<Item = Param> {
        self.params.lines().filter(|line| *line != "...").map(|line| {
            let (name, rest) = line.split_once(": ").unwrap_or((line, "any"));
            let (kind, about) = rest.split_once(" - ").unwrap_or((rest, ""));
            Param { name: name.trim_end_matches('?'), kind, about, required: !name.ends_with('?') }
        })
    }

    /// Whether it also takes the properties of a layer.
    pub fn is_open(&self) -> bool {
        self.params.ends_with("...")
    }

    /// Input schema for a language model.
    pub fn schema(&self) -> Value {
        let mut properties = Object::new();
        for param in self.params() {
            let mut one = match param.kind {
                "any" => json!({}),
                kind if kind.contains('|') => json!({"type": "string", "enum": kind.split('|').collect::<Vec<_>>()}),
                // Some services refuse a list which does not say what is in it.
                "array" => json!({"type": "array", "items": {}}),
                kind => json!({"type": kind}),
            };
            one["description"] = param.about.into();
            properties.insert(param.name.into(), one);
        }
        if self.role != Role::Control {
            properties.insert("transaction".into(), json!({"type": "string", "description": "work on this open transaction"}));
        }
        let required: Vec<_> = self.params().filter(|p| p.required).map(|p| p.name).collect();
        json!({"type": "object", "properties": properties, "required": required, "additionalProperties": self.is_open()})
    }

    /// Complain about missing and unknown arguments.
    pub fn check(&self, given: &Object) -> Result<()> {
        let missing = self.params().find(|p| p.required && given.get(p.name).is_none_or(Value::is_null));
        if let Some(missing) = missing {
            return Err(format!("{} needs `{}`: {}", self.name, missing.name, missing.about));
        }
        if given.get("transaction").is_some_and(|v| !v.is_string()) {
            return Err("transaction has to be the id of an open transaction".into());
        }
        if self.is_open() {
            return Ok(());
        }
        let known = |key: &str| (key == "transaction" && self.role != Role::Control) || self.params().any(|p| p.name == key);
        match given.keys().find(|key| !known(key)) {
            Some(key) => {
                let names: Vec<_> = self.params().map(|p| p.name).collect();
                Err(format!("{} has no argument `{key}`; it takes {}", self.name, if names.is_empty() { "none".into() } else { names.join(", ") }))
            }
            None => Ok(()),
        }
    }
}

pub fn entry_for(name: &str) -> Option<&'static Entry> {
    ENTRIES.iter().find(|e| e.name == name)
}
