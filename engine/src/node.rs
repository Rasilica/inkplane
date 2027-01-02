//! The node model. Every property group that most nodes leave empty sits behind an `Arc`,
//! so copying a node for a transaction shares everything that did not change.

use crate::id::Id;
use kurbo::{Affine, Point, Rect, Size};
use std::{ops::Range, sync::Arc};

pub type Text = Arc<str>;

/// Defines a fieldless enum with its `.fig` spelling. Unknown spellings are kept out of the
/// model on purpose: the raw record still carries them.
macro_rules! wire_enum {
    ($(#[$m:meta])* $name:ident { $($(#[$v:meta])* $variant:ident = $wire:literal),+ $(,)? }) => {
        $(#[$m])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
        pub enum $name { $($(#[$v])* $variant),+ }
        impl $name {
            pub const ALL: &'static [$name] = &[$($name::$variant),+];
            pub fn wire(self) -> &'static str { match self { $($name::$variant => $wire),+ } }
            pub fn from_wire(text: &str) -> Option<Self> {
                match text { $($wire => Some($name::$variant),)+ _ => None }
            }
        }
    };
}


wire_enum!(Kind {
    Document = "DOCUMENT",
    Page = "CANVAS",
    #[default]
    Frame = "FRAME",
    Group = "GROUP",
    Section = "SECTION",
    Component = "SYMBOL",
    Instance = "INSTANCE",
    Rectangle = "ROUNDED_RECTANGLE",
    Ellipse = "ELLIPSE",
    Polygon = "REGULAR_POLYGON",
    Star = "STAR",
    Line = "LINE",
    Vector = "VECTOR",
    Boolean = "BOOLEAN_OPERATION",
    Text = "TEXT",
    Slice = "SLICE",
    Variable = "VARIABLE",
    VariableSet = "VARIABLE_SET",
    /// Any other type of the format. Its raw record is preserved.
    Other = "NONE",
});

wire_enum!(Blend {
    #[default]
    PassThrough = "PASS_THROUGH",
    Normal = "NORMAL",
    Darken = "DARKEN",
    Multiply = "MULTIPLY",
    LinearBurn = "LINEAR_BURN",
    ColorBurn = "COLOR_BURN",
    Lighten = "LIGHTEN",
    Screen = "SCREEN",
    LinearDodge = "LINEAR_DODGE",
    ColorDodge = "COLOR_DODGE",
    Overlay = "OVERLAY",
    SoftLight = "SOFT_LIGHT",
    HardLight = "HARD_LIGHT",
    Difference = "DIFFERENCE",
    Exclusion = "EXCLUSION",
    Hue = "HUE",
    Saturation = "SATURATION",
    Color = "COLOR",
    Luminosity = "LUMINOSITY",
});

wire_enum!(PaintKind {
    #[default]
    Solid = "SOLID",
    Linear = "GRADIENT_LINEAR",
    Radial = "GRADIENT_RADIAL",
    Angular = "GRADIENT_ANGULAR",
    Diamond = "GRADIENT_DIAMOND",
    Image = "IMAGE",
    /// Any paint this engine does not draw. The raw record keeps it.
    Other = "PATTERN",
});
wire_enum!(ScaleMode { #[default] Fill = "FILL", Fit = "FIT", Stretch = "STRETCH", Tile = "TILE" });
wire_enum!(EffectKind {
    #[default]
    DropShadow = "DROP_SHADOW",
    InnerShadow = "INNER_SHADOW",
    LayerBlur = "FOREGROUND_BLUR",
    BackgroundBlur = "BACKGROUND_BLUR",
    Noise = "NOISE",
    Texture = "GRAIN",
    Glass = "GLASS",
});
wire_enum!(StrokeAlign { #[default] Center = "CENTER", Inside = "INSIDE", Outside = "OUTSIDE" });
wire_enum!(Cap {
    #[default]
    None = "NONE",
    Round = "ROUND",
    Square = "SQUARE",
    LineArrow = "ARROW_LINES",
    TriangleArrow = "ARROW_EQUILATERAL",
    Diamond = "DIAMOND_FILLED",
    Triangle = "TRIANGLE_FILLED",
    Circle = "CIRCLE_FILLED",
});
wire_enum!(Join { #[default] Miter = "MITER", Bevel = "BEVEL", Round = "ROUND" });
wire_enum!(MaskKind { #[default] Alpha = "ALPHA", Outline = "OUTLINE", Luminance = "LUMINANCE" });
wire_enum!(Constraint {
    #[default]
    Min = "MIN",
    Center = "CENTER",
    Max = "MAX",
    Stretch = "STRETCH",
    Scale = "SCALE",
});
wire_enum!(BooleanOp {
    #[default]
    Union = "UNION",
    Intersect = "INTERSECT",
    Subtract = "SUBTRACT",
    Exclude = "XOR",
});
wire_enum!(Axis { #[default] Horizontal = "HORIZONTAL", Vertical = "VERTICAL", Grid = "GRID" });
wire_enum!(Justify {
    #[default]
    Min = "MIN",
    Center = "CENTER",
    Max = "MAX",
    /// Figma writes its “space between” under this older name.
    Between = "SPACE_EVENLY",
    BetweenCss = "SPACE_BETWEEN",
    Around = "SPACE_AROUND",
    EvenlyCss = "SPACE_EVENLY_CSS",
});
wire_enum!(Align {
    #[default]
    Min = "MIN",
    Center = "CENTER",
    Max = "MAX",
    Baseline = "BASELINE",
});
wire_enum!(SelfAlign {
    #[default]
    Auto = "AUTO",
    Min = "MIN",
    Center = "CENTER",
    Max = "MAX",
    Stretch = "STRETCH",
    Baseline = "BASELINE",
});
wire_enum!(TextResize { #[default] None = "NONE", WidthAndHeight = "WIDTH_AND_HEIGHT", Height = "HEIGHT" });
wire_enum!(AlignH { #[default] Left = "LEFT", Center = "CENTER", Right = "RIGHT", Justified = "JUSTIFIED" });
wire_enum!(AlignV { #[default] Top = "TOP", Center = "CENTER", Bottom = "BOTTOM" });
wire_enum!(TextCase {
    #[default]
    Original = "ORIGINAL",
    Upper = "UPPER",
    Lower = "LOWER",
    Title = "TITLE",
    SmallCaps = "SMALL_CAPS",
    SmallCapsForced = "SMALL_CAPS_FORCED",
});
wire_enum!(Decoration { #[default] None = "NONE", Underline = "UNDERLINE", Strikethrough = "STRIKETHROUGH" });
wire_enum!(Unit { #[default] Raw = "RAW", Pixels = "PIXELS", Percent = "PERCENT" });
wire_enum!(ListKind { #[default] Plain = "PLAIN", Ordered = "ORDERED_LIST", Unordered = "UNORDERED_LIST" });
wire_enum!(StyleKind {
    #[default]
    None = "NONE",
    Fill = "FILL",
    Text = "TEXT",
    Effect = "EFFECT",
    Grid = "GRID",
});
wire_enum!(GuideAlign { #[default] Stretch = "STRETCH", Min = "MIN", Center = "CENTER", Max = "MAX" });
wire_enum!(GuideKind { #[default] Columns = "COLUMNS", Rows = "ROWS", Grid = "GRID" });
wire_enum!(VarKind { #[default] Float = "FLOAT", Color = "COLOR", String = "STRING", Boolean = "BOOLEAN" });
wire_enum!(PropKind {
    #[default]
    Bool = "BOOL",
    Text = "TEXT",
    Swap = "INSTANCE_SWAP",
    Variant = "VARIANT",
    Slot = "SLOT",
});
wire_enum!(PropField {
    #[default]
    Visible = "VISIBLE",
    Text = "TEXT_DATA",
    Swap = "OVERRIDDEN_SYMBOL_ID",
    Slot = "SLOT_CONTENT_ID",
});
wire_enum!(ExportFormat { #[default] Png = "PNG", Jpeg = "JPEG", Svg = "SVG", Pdf = "PDF" });
wire_enum!(TrackKind { #[default] Flex = "FLEX", Fixed = "FIXED", Hug = "HUG" });
wire_enum!(GridAlign { #[default] Auto = "AUTO", Min = "MIN", Center = "CENTER", Max = "MAX" });

/// Row-major 2×3 matrix in `f32`, the precision the format stores.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Matrix(pub [f32; 6]);

impl Matrix {
    pub const IDENTITY: Matrix = Matrix([1.0, 0.0, 0.0, 0.0, 1.0, 0.0]);

    pub fn affine(self) -> Affine {
        let [a, c, e, b, d, f] = self.0.map(f64::from);
        Affine::new([a, b, c, d, e, f])
    }

    pub fn from_affine(affine: Affine) -> Self {
        let [a, b, c, d, e, f] = affine.as_coeffs();
        // Adding zero turns −0.0 into 0.0, so equal placements compare and save equally.
        Self([a, c, e, b, d, f].map(|v| v as f32 + 0.0))
    }

    pub fn at(x: f64, y: f64) -> Self {
        Self::from_affine(Affine::translate((x, y)))
    }

    pub fn x(self) -> f64 {
        self.0[2].into()
    }

    pub fn y(self) -> f64 {
        self.0[5].into()
    }

    pub fn moved_to(self, x: f64, y: f64) -> Self {
        let mut out = self;
        out.0[2] = x as f32;
        out.0[5] = y as f32;
        out
    }

    /// Clockwise rotation in degrees, ignoring a flip.
    pub fn rotation(self) -> f64 {
        f64::from(self.0[3]).atan2(self.0[0].into()).to_degrees()
    }

    pub fn is_flipped(self) -> bool {
        self.affine().determinant() < 0.0
    }

    pub fn is_translation(self) -> bool {
        let [a, c, _, b, d, _] = self.0;
        a == 1.0 && d == 1.0 && b == 0.0 && c == 0.0
    }
}

impl Default for Matrix {
    fn default() -> Self {
        Self::IDENTITY
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Rgba(pub [f32; 4]);

impl Rgba {
    pub const BLACK: Rgba = Rgba([0.0, 0.0, 0.0, 1.0]);
    pub const WHITE: Rgba = Rgba([1.0, 1.0, 1.0, 1.0]);

    pub fn alpha(self, factor: f32) -> Self {
        let [r, g, b, a] = self.0;
        Self([r, g, b, a * factor])
    }
}

/// A reference to a variable, by its node id or, for a library variable, by its key.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum VarRef {
    Id(Id),
    Key(Text),
}

impl Default for VarRef {
    fn default() -> Self {
        Self::Id(Id::NONE)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Stop {
    pub at: f32,
    pub color: Rgba,
    pub var: Option<VarRef>,
}

/// Colour adjustments of a picture as files hold them, each −1 to 1 but contrast, which is −0.3 to
/// 0.3. Files can hold detail, vignette and brightness too, which change nothing in Figma.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Adjust {
    pub tint: f32,
    pub shadows: f32,
    pub highlights: f32,
    pub exposure: f32,
    pub temperature: f32,
    pub vibrance: f32,
    pub contrast: f32,
}

impl Adjust {
    pub const NAMES: [&str; 7] = ["tint", "shadows", "highlights", "exposure", "temperature", "vibrance", "contrast"];

    /// The amounts in the order of the names.
    pub fn amounts(self) -> [f32; 7] {
        [self.tint, self.shadows, self.highlights, self.exposure, self.temperature, self.vibrance, self.contrast]
    }

    pub fn from_amounts([tint, shadows, highlights, exposure, temperature, vibrance, contrast]: [f32; 7]) -> Self {
        Self { tint, shadows, highlights, exposure, temperature, vibrance, contrast }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Paint {
    pub kind: PaintKind,
    pub color: Rgba,
    pub opacity: f32,
    pub visible: bool,
    pub blend: Blend,
    pub stops: Arc<[Stop]>,
    /// From the unit square of the layer to gradient or image space.
    pub transform: Matrix,
    /// SHA-1 of the image, lowercase hex.
    pub image: Option<Text>,
    pub mode: ScaleMode,
    /// Tile scale and clockwise rotation in degrees.
    pub scale: f32,
    pub rotation: f32,
    pub adjust: Option<Adjust>,
    pub var: Option<VarRef>,
    /// Position of this paint in the raw record it was read from.
    pub origin: Slot,
}

impl Default for Paint {
    fn default() -> Self {
        Self {
            kind: PaintKind::Solid,
            color: Rgba::BLACK,
            opacity: 1.0,
            visible: true,
            blend: Blend::Normal,
            stops: Arc::from([]),
            transform: Matrix::IDENTITY,
            image: None,
            mode: ScaleMode::Fill,
            scale: 1.0,
            rotation: 0.0,
            adjust: None,
            var: None,
            origin: Slot::NONE,
        }
    }
}

impl Paint {
    pub fn solid(color: Rgba) -> Self {
        Self { color, ..Self::default() }
    }
}

pub type Paints = Arc<[Paint]>;

#[derive(Debug, Clone, PartialEq)]
pub struct Stroke {
    pub weight: f32,
    pub align: StrokeAlign,
    pub cap: Cap,
    pub join: Join,
    pub miter: f32,
    pub dash: Arc<[f32]>,
    /// Top, right, bottom, left when they differ.
    pub sides: Option<[f32; 4]>,
    /// Whether auto layout gives the border room.
    pub takes_space: bool,
}

impl Default for Stroke {
    fn default() -> Self {
        Self {
            weight: 1.0,
            align: StrokeAlign::Inside,
            cap: Cap::None,
            join: Join::Miter,
            miter: 4.0,
            dash: Arc::from([]),
            sides: None,
            takes_space: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Effect {
    pub kind: EffectKind,
    pub color: Rgba,
    pub offset: [f32; 2],
    pub radius: f32,
    pub spread: f32,
    pub visible: bool,
    pub blend: Blend,
    /// Draw the shadow behind the layer too, visible through transparent fills.
    pub behind: bool,
    pub var: Option<VarRef>,
    pub glass: Option<Glass>,
    /// Noise and texture grain.
    pub grain: Grain,
    /// Progressive blur: start and end point in the unit square and the starting radius.
    pub ramp: Option<([f32; 2], [f32; 2], f32)>,
    pub origin: Slot,
}

wire_enum!(NoiseKind { #[default] Mono = "MONOTONE", Duo = "DUOTONE", Multi = "MULTITONE" });

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Grain {
    pub kind: NoiseKind,
    pub size: [f32; 2],
    pub density: f32,
    pub opacity: f32,
    pub second: Rgba,
    pub clip: bool,
}

impl Default for Grain {
    fn default() -> Self {
        Self {
            kind: NoiseKind::Mono,
            size: [1.0; 2],
            density: 0.5,
            opacity: 1.0,
            second: Rgba::WHITE,
            clip: true,
        }
    }
}

impl Default for Effect {
    fn default() -> Self {
        Self {
            kind: EffectKind::DropShadow,
            color: Rgba([0.0, 0.0, 0.0, 0.25]),
            offset: [0.0, 4.0],
            radius: 4.0,
            spread: 0.0,
            visible: true,
            blend: Blend::Normal,
            behind: false,
            var: None,
            glass: None,
            grain: Grain::default(),
            ramp: None,
            origin: Slot::NONE,
        }
    }
}

wire_enum!(
    /// Color space of a document. Files from before there was a choice say nothing about it.
    Profile { #[default] Legacy = "LEGACY", Srgb = "SRGB", DisplayP3 = "DISPLAY_P3" }
);

impl Profile {
    pub fn is_wide(self) -> bool {
        self == Self::DisplayP3
    }
}

/// Columns, rows or squares laid over a frame to line layers up with. They are never exported.
#[derive(Debug, Clone, PartialEq)]
pub struct LayoutGrid {
    pub kind: GuideKind,
    pub align: GuideAlign,
    pub visible: bool,
    /// As many as fit when there is no number.
    pub count: Option<u32>,
    /// From the edge the guide is aligned to; both edges when it stretches.
    pub offset: f32,
    /// Width of a column, height of a row or side of a square. Stretching ones work it out.
    pub size: f32,
    pub gutter: f32,
    pub color: Rgba,
    pub origin: Slot,
}

/// Liquid glass. Every value but the angle runs from 0 to 1, as Figma's sliders do.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Glass {
    pub refraction: f32,
    pub depth: f32,
    pub dispersion: f32,
    pub light: f32,
    pub angle: f32,
    pub splay: f32,
}

impl Default for Glass {
    fn default() -> Self {
        Self { refraction: 0.8, depth: 20.0, dispersion: 0.5, light: 0.8, angle: -45.0, splay: 1.0 }
    }
}

/// What glass and background blur do to the picture behind them, beyond what Figma has.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Lens {
    /// 1 shows what is behind at its own size, 2 at twice that around the middle.
    pub magnification: f32,
    /// 1 keeps colors, 0 makes them gray.
    pub saturation: f32,
}

impl Lens {
    pub const MOST: f32 = 3.0;
}

impl Default for Lens {
    fn default() -> Self {
        Self { magnification: 1.0, saturation: 1.0 }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Track {
    pub id: Id,
    pub order: Text,
    pub min: (TrackKind, f32),
    pub max: (TrackKind, f32),
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Grid {
    pub columns: Vec<Track>,
    pub rows: Vec<Track>,
    pub column_gap: f32,
    pub row_gap: f32,
}

/// Auto layout of a container.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Stack {
    pub axis: Axis,
    pub gap: f32,
    pub counter_gap: Option<f32>,
    /// Top, right, bottom, left.
    pub padding: [f32; 4],
    pub justify: Justify,
    pub align: Align,
    /// Wrapped lines share free space instead of packing.
    pub lines_between: bool,
    pub wrap: bool,
    pub hug_primary: bool,
    pub hug_counter: bool,
    /// The first child is drawn on top.
    pub reverse_z: bool,
    pub grid: Option<Arc<Grid>>,
}

/// How a node behaves inside an auto layout parent.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Item {
    pub grow: f32,
    pub align: SelfAlign,
    pub absolute: bool,
    pub min: [Option<f32>; 2],
    pub max: [Option<f32>; 2],
    pub aspect: Option<[f32; 2]>,
    pub cell: Option<Cell>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Cell {
    pub column: Id,
    pub row: Id,
    pub column_span: u32,
    pub row_span: u32,
    pub align: [GridAlign; 2],
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Font {
    pub family: Text,
    pub style: Text,
}

impl Default for Font {
    fn default() -> Self {
        Self { family: "Inter".into(), style: "Regular".into() }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Length {
    pub value: f32,
    pub unit: Unit,
}

impl Length {
    pub const AUTO: Length = Length { value: 100.0, unit: Unit::Percent };
    pub const ZERO: Length = Length { value: 0.0, unit: Unit::Percent };

    pub fn px(value: f32) -> Self {
        Self { value, unit: Unit::Pixels }
    }
}

/// Text attributes that may change inside a paragraph.
#[derive(Debug, Clone, PartialEq)]
pub struct Style {
    pub font: Font,
    pub size: f32,
    /// `Percent` 100 means the font's own line height; `Raw` multiplies the size.
    pub line_height: Length,
    pub letter_spacing: Length,
    pub case: TextCase,
    pub decoration: Decoration,
    pub fills: Option<Paints>,
    pub link: Option<Text>,
    /// OpenType axis tag and value.
    pub variations: Arc<[([u8; 4], f32)]>,
}

impl Default for Style {
    fn default() -> Self {
        Self {
            font: Font::default(),
            size: 12.0,
            line_height: Length::AUTO,
            letter_spacing: Length::ZERO,
            case: TextCase::Original,
            decoration: Decoration::None,
            fills: None,
            link: None,
            variations: Arc::from([]),
        }
    }
}

/// A style from `start` to the next run, in UTF-16 units as the format counts them.
#[derive(Debug, Clone, PartialEq)]
pub struct Run {
    pub start: u32,
    pub style: Arc<Style>,
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Line {
    pub list: ListKind,
    pub indent: u32,
}

impl Line {
    /// Steps from the edge. Only a paragraph that is no item can stand at it.
    pub fn level(self) -> u32 {
        self.indent.max(u32::from(self.list != ListKind::Plain))
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct TextBlock {
    pub characters: Text,
    pub style: Arc<Style>,
    /// Differences from `style`; empty when the text is uniform.
    pub runs: Arc<[Run]>,
    pub lines: Arc<[Line]>,
    pub resize: TextResize,
    pub align: AlignH,
    pub valign: AlignV,
    pub paragraph_spacing: f32,
    pub paragraph_indent: f32,
    pub list_spacing: f32,
    pub truncate: bool,
    pub max_lines: Option<u32>,
    /// Trim the space above capitals and below the baseline.
    pub trim: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Vertex {
    pub at: Point,
    pub style: u32,
}

/// An edge of a vector network. Handles are offsets from their vertex.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Segment {
    pub style: u32,
    pub start: u32,
    pub start_handle: Point,
    pub end: u32,
    pub end_handle: Point,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Region {
    pub style: u32,
    pub even_odd: bool,
    pub loops: Vec<Vec<u32>>,
}

/// Editable vector shape: a graph, so more than two edges may meet at a vertex.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Network {
    pub vertices: Vec<Vertex>,
    pub segments: Vec<Segment>,
    pub regions: Vec<Region>,
    /// Size the coordinates were drawn at; the node's size scales them.
    pub size: Size,
    /// Per-vertex and per-region differences, by style id.
    pub styles: Vec<VectorStyle>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct VectorStyle {
    pub id: u32,
    pub cap: Option<Cap>,
    pub join: Option<Join>,
    pub radius: Option<f32>,
    pub fills: Option<Paints>,
}

/// Outlines computed by the program that wrote the file, as command blobs.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Outline {
    /// Even-odd flag, style id and commands of each path.
    pub paths: Vec<(bool, u32, Arc<[u8]>)>,
    pub size: Size,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub enum Shape {
    #[default]
    Box,
    /// Start and end angle in radians and the hole's share of the radius.
    Arc([f32; 3]),
    Polygon(u32),
    Star(u32, f32),
    Vector(Arc<Network>),
    Boolean(BooleanOp),
}

#[derive(Debug, Clone, PartialEq)]
pub enum PropValue {
    Bool(bool),
    Text(Text),
    Swap(Id),
    /// A value of another kind, as the entry of the file has it.
    Other(Arc<crate::kiwi::Value>),
}

impl PropValue {
    /// Fill a slot with the layers of a frame. [`Id::NONE`] is the component's own content.
    pub fn slot(frame: Id) -> Self {
        Self::Other(Arc::new(crate::fields::write_slot(frame)))
    }

    /// The frame whose layers fill a slot.
    pub fn slot_content(&self) -> Option<Id> {
        let Self::Other(entry) = self else { return None };
        crate::fields::read_slot(entry).filter(|id| *id != Id::NONE)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct PropDef {
    pub id: Id,
    pub name: Text,
    pub kind: PropKind,
    pub value: Option<PropValue>,
    pub order: Text,
    /// The definition on the component set this one repeats.
    pub parent: Option<Id>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Assignment {
    pub def: Id,
    pub value: PropValue,
}

/// Main component or component set.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Component {
    pub key: Text,
    pub description: Text,
    pub props: Arc<[PropDef]>,
    pub is_set: bool,
    /// Values this variant stands for, by property definition.
    pub variant: Arc<[(Id, Text)]>,
}

/// One set of changes inside an instance, at a path of node ids below the main component.
#[derive(Debug, Clone, PartialEq)]
pub struct Override {
    pub path: Arc<[Id]>,
    /// Field names and values as the format writes them.
    pub fields: Arc<crate::kiwi::Fields>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Instance {
    pub main: Id,
    pub overrides: Arc<[Override]>,
    pub assignments: Arc<[Assignment]>,
    /// Sizes and outlines cached by the writing program. Never a source of properties.
    pub derived: Arc<[Override]>,
    /// Single-line advances from the source font, keyed by the same paths as derived.
    pub advances: Arc<rustc_hash::FxHashMap<Arc<[Id]>, f32>>,
    pub scale: f32,
}

/// Which component property controls which part of a layer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PropRef {
    pub def: Id,
    pub field: PropField,
}

#[derive(Debug, Clone, PartialEq)]
pub enum VarValue {
    Float(f32),
    Color(Rgba),
    String(Text),
    Boolean(bool),
    Alias(VarRef),
    /// A calculation, as the file has it. Layers keep the result the file stores.
    Made(Arc<crate::kiwi::Value>),
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Variable {
    pub kind: VarKind,
    pub set: VarRef,
    pub values: Vec<(Id, VarValue)>,
    pub order: Text,
    pub key: Text,
    pub description: Text,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct VariableSet {
    /// Id, name and order of each mode. The first is the default.
    pub modes: Vec<(Id, Text, Text)>,
    pub key: Text,
}

/// Shared styles a layer uses, and the style a style node defines.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct StyleRefs {
    pub fill: Option<VarRef>,
    pub stroke: Option<VarRef>,
    pub text: Option<VarRef>,
    pub effect: Option<VarRef>,
    pub grid: Option<VarRef>,
}

wire_enum!(Trigger {
    #[default]
    Click = "ON_CLICK",
    Hover = "ON_HOVER",
    Press = "ON_PRESS",
    Drag = "DRAG",
    Delay = "AFTER_TIMEOUT",
    Enter = "MOUSE_ENTER",
    Leave = "MOUSE_LEAVE",
    Down = "MOUSE_DOWN",
    Up = "MOUSE_UP",
    Key = "ON_KEY_DOWN",
});
wire_enum!(Navigation {
    #[default]
    Navigate = "NAVIGATE",
    Overlay = "OVERLAY",
    Swap = "SWAP",
    ChangeTo = "SWAP_STATE",
    ScrollTo = "SCROLL_TO",
});
wire_enum!(Connection {
    #[default]
    None = "NONE",
    Node = "INTERNAL_NODE",
    Url = "URL",
    Back = "BACK",
    Close = "CLOSE",
});
wire_enum!(Transition {
    #[default]
    Instant = "INSTANT_TRANSITION",
    Dissolve = "DISSOLVE",
    SmartAnimate = "SMART_ANIMATE",
    MoveInLeft = "MOVE_FROM_LEFT",
    MoveInRight = "MOVE_FROM_RIGHT",
    MoveInTop = "MOVE_FROM_TOP",
    MoveInBottom = "MOVE_FROM_BOTTOM",
    MoveOutLeft = "MOVE_OUT_TO_LEFT",
    MoveOutRight = "MOVE_OUT_TO_RIGHT",
    MoveOutTop = "MOVE_OUT_TO_TOP",
    MoveOutBottom = "MOVE_OUT_TO_BOTTOM",
    PushLeft = "PUSH_FROM_LEFT",
    PushRight = "PUSH_FROM_RIGHT",
    PushTop = "PUSH_FROM_TOP",
    PushBottom = "PUSH_FROM_BOTTOM",
    SlideInLeft = "SLIDE_FROM_LEFT",
    SlideInRight = "SLIDE_FROM_RIGHT",
    SlideInTop = "SLIDE_FROM_TOP",
    SlideInBottom = "SLIDE_FROM_BOTTOM",
});
wire_enum!(Easing {
    #[default]
    Out = "OUT_CUBIC",
    In = "IN_CUBIC",
    InOut = "INOUT_CUBIC",
    Linear = "LINEAR",
    InBack = "IN_BACK_CUBIC",
    OutBack = "OUT_BACK_CUBIC",
    InOutBack = "INOUT_BACK_CUBIC",
    Gentle = "GENTLE_SPRING",
});

wire_enum!(OverlayPlace {
    #[default]
    Center = "CENTER",
    TopLeft = "TOP_LEFT",
    TopCenter = "TOP_CENTER",
    TopRight = "TOP_RIGHT",
    BottomLeft = "BOTTOM_LEFT",
    BottomCenter = "BOTTOM_CENTER",
    BottomRight = "BOTTOM_RIGHT",
    Manual = "MANUAL",
});

wire_enum!(
    /// What Figma tells developers about a frame.
    DevStatus {
        #[default]
        None = "NONE",
        Ready = "BUILD",
        Completed = "COMPLETED",
    }
);

/// How a frame behaves when a prototype shows it over another.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct OverlayLook {
    pub place: OverlayPlace,
    pub closes_outside: bool,
    /// Color over what is behind it.
    pub dim: Option<Rgba>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Reaction {
    pub trigger: Trigger,
    /// Seconds before an `AFTER_TIMEOUT` trigger fires.
    pub delay: f32,
    pub connection: Connection,
    pub target: Option<Id>,
    pub url: Text,
    pub navigation: Navigation,
    pub transition: Transition,
    pub duration: f32,
    pub easing: Easing,
    pub origin: Slot,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Export {
    pub format: ExportFormat,
    pub suffix: Text,
    /// Scale factor; widths and heights in the format are kept in the raw record.
    pub scale: f32,
    pub origin: Slot,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct PageInfo {
    pub background: Rgba,
    pub guides: Vec<(bool, f32)>,
    pub is_divider: bool,
    /// Hidden page the format uses for shared components.
    pub internal: bool,
}

/// The original of something copied from a library.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Source {
    /// Names the library.
    pub library: Text,
    pub id: Id,
    /// Changes with what the original looks like.
    pub version: Text,
}

/// Property groups only some nodes have.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Extra {
    pub text: Option<Arc<TextBlock>>,
    pub component: Option<Arc<Component>>,
    pub instance: Option<Arc<Instance>>,
    pub variable: Option<Arc<Variable>>,
    pub variable_set: Option<Arc<VariableSet>>,
    pub page: Option<Arc<PageInfo>>,
    pub styles: Option<Arc<StyleRefs>>,
    pub style_kind: StyleKind,
    /// What a shared style is for.
    pub style_description: Text,
    /// A frame that only holds what an instance shows in one of its slots.
    pub fills_slot: bool,
    pub prop_refs: Arc<[PropRef]>,
    /// Variable bound to each field, by the format's field name.
    pub bindings: Arc<[(Text, VarRef)]>,
    /// Mode chosen for each variable collection from this node down.
    pub modes: Arc<[(VarRef, Id)]>,
    pub reactions: Arc<[Reaction]>,
    pub exports: Arc<[Export]>,
    pub grids: Arc<[LayoutGrid]>,
    /// The id overrides use for a layer whose own id differs from the published one.
    pub override_key: Option<Id>,
    /// Where a component, style or variable of a library comes from.
    pub source: Option<Arc<Source>>,
    pub is_start: bool,
    pub overlay: OverlayLook,
    pub dev_status: DevStatus,
    /// Of the document itself.
    pub profile: Profile,
    /// Scrolls horizontally, vertically.
    pub scroll: [bool; 2],
    /// Stays in place while its frame scrolls.
    pub fixed: bool,
    pub lens: Lens,
    /// What this editor keeps with a layer beyond the format, as JSON by key.
    pub own: Arc<[(Text, Text)]>,
    pub fill_outline: Option<Arc<Outline>>,
    pub stroke_outline: Option<Arc<Outline>>,
    /// The part of the lines that is drawn, as shares of their length. Only a layer posed by a
    /// motion has one; no file does.
    pub trim: Option<[f32; 2]>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Node {
    pub id: Id,
    pub parent: Id,
    pub order: Text,
    pub kind: Kind,
    pub name: Text,
    pub visible: bool,
    pub locked: bool,
    pub clips: bool,
    pub opacity: f32,
    pub blend: Blend,
    pub mask: Option<MaskKind>,
    pub size: [f32; 2],
    pub transform: Matrix,
    pub fills: Paints,
    pub strokes: Paints,
    pub stroke: Arc<Stroke>,
    pub effects: Arc<[Effect]>,
    /// Top left, top right, bottom right, bottom left.
    pub corners: [f32; 4],
    pub smoothing: f32,
    pub constraints: [Constraint; 2],
    pub shape: Shape,
    pub stack: Option<Arc<Stack>>,
    pub item: Arc<Item>,
    pub extra: Arc<Extra>,
    /// The record this node was read from, still encoded.
    pub raw: Option<Raw>,
}

/// Position of a list entry in the raw record it was read from. Like the record itself this is
/// provenance, so it does not make entries differ. Only for entries of a kind this engine does
/// not know it is all there is to tell them apart.
#[derive(Debug, Clone, Copy)]
pub struct Slot {
    at: u16,
    is_opaque: bool,
}

impl Slot {
    pub const NONE: Self = Self { at: u16::MAX, is_opaque: false };

    pub fn new(at: usize, is_opaque: bool) -> Self {
        Self { at: u16::try_from(at).unwrap_or(u16::MAX), is_opaque }
    }

    pub fn number(self) -> Option<u16> {
        (self.at != u16::MAX).then_some(self.at)
    }

    pub fn of<T>(self, list: &[T]) -> Option<&T> {
        list.get(self.number()? as usize)
    }
}

impl Default for Slot {
    fn default() -> Self {
        Self::NONE
    }
}

impl PartialEq for Slot {
    fn eq(&self, other: &Self) -> bool {
        !(self.is_opaque || other.is_opaque) || self.at == other.at
    }
}

/// An encoded `NodeChange`. Compared by identity: it is provenance, not a property.
/// Records of a file lie in one buffer.
#[derive(Debug, Clone)]
pub struct Raw {
    all: Arc<[u8]>,
    start: u32,
    end: u32,
}

impl Raw {
    pub fn part(all: &Arc<[u8]>, range: Range<usize>) -> Self {
        Self { all: all.clone(), start: range.start as u32, end: range.end as u32 }
    }

    pub fn bytes(&self) -> &[u8] {
        &self.all[self.start as usize..self.end as usize]
    }
}

impl From<Vec<u8>> for Raw {
    fn from(bytes: Vec<u8>) -> Self {
        let len = bytes.len();
        Self::part(&bytes.into(), 0..len)
    }
}

impl PartialEq for Raw {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.all, &other.all) && self.start == other.start
    }
}

impl Default for Node {
    fn default() -> Self {
        thread_local! {
            #[allow(clippy::type_complexity)] // named two lines below
            static SHARED: (Paints, Arc<Stroke>, Arc<[Effect]>, Arc<Item>, Arc<Extra>, Text) = (
                Arc::from([]), Arc::default(), Arc::from([]), Arc::default(), Arc::default(), "".into(),
            );
        }
        SHARED.with(|(paints, stroke, effects, item, extra, text)| Self {
            id: Id::NONE,
            parent: Id::NONE,
            order: text.clone(),
            kind: Kind::Frame,
            name: text.clone(),
            visible: true,
            locked: false,
            clips: false,
            opacity: 1.0,
            blend: Blend::PassThrough,
            mask: None,
            size: [0.0; 2],
            transform: Matrix::IDENTITY,
            fills: paints.clone(),
            strokes: paints.clone(),
            stroke: stroke.clone(),
            effects: effects.clone(),
            corners: [0.0; 4],
            smoothing: 0.0,
            constraints: [Constraint::Min; 2],
            shape: Shape::Box,
            stack: None,
            item: item.clone(),
            extra: extra.clone(),
            raw: None,
        })
    }
}

impl Node {
    pub fn new(kind: Kind, name: &str) -> Self {
        Self { kind, name: name.into(), ..Self::default() }
    }

    /// The ids given out for this layer and for what it defines, all from the same numbers.
    pub fn ids(&self) -> impl Iterator<Item = Id> + '_ {
        let extra = &*self.extra;
        let props = extra.component.iter().flat_map(|c| c.props.iter().map(|p| p.id));
        let modes = extra.variable_set.iter().flat_map(|s| s.modes.iter().map(|(id, ..)| *id));
        let tracks = self.stack.iter().filter_map(|s| s.grid.as_ref()).flat_map(|g| g.columns.iter().chain(&g.rows).map(|t| t.id));
        // Those of removed properties too, which must not come back to life in these.
        let used = extra.prop_refs.iter().map(|r| r.def);
        let given = extra.instance.iter().flat_map(|i| i.assignments.iter().map(|a| a.def));
        [self.id].into_iter().chain(extra.override_key).chain(props).chain(modes).chain(tracks).chain(used).chain(given)
    }

    /// The id overrides use for this layer.
    pub fn step(&self) -> Id {
        self.extra.override_key.unwrap_or(self.id)
    }

    pub fn rect(&self) -> Rect {
        Rect::new(0.0, 0.0, self.size[0].into(), self.size[1].into())
    }

    pub fn text(&self) -> Option<&Arc<TextBlock>> {
        self.extra.text.as_ref()
    }

    pub fn instance(&self) -> Option<&Arc<Instance>> {
        self.extra.instance.as_ref()
    }

    /// What makes a layer a component or a set of variants. Styles keep their key there too.
    pub fn component(&self) -> Option<&Arc<Component>> {
        self.extra.component.as_ref().filter(|c| self.kind == Kind::Component || c.is_set)
    }

    /// Whether other layers may be placed inside.
    pub fn is_container(&self) -> bool {
        matches!(
            self.kind,
            Kind::Document
                | Kind::Page
                | Kind::Frame
                | Kind::Group
                | Kind::Section
                | Kind::Component
                | Kind::Boolean
        )
    }

    /// Group-like containers take their bounds from their children.
    pub fn fits_children(&self) -> bool {
        matches!(self.kind, Kind::Group | Kind::Boolean)
    }

    pub fn extra_mut(&mut self) -> &mut Extra {
        Arc::make_mut(&mut self.extra)
    }

    pub fn item_mut(&mut self) -> &mut Item {
        Arc::make_mut(&mut self.item)
    }

    pub fn stroke_mut(&mut self) -> &mut Stroke {
        Arc::make_mut(&mut self.stroke)
    }

    /// Edit the text block, if the node has one.
    pub fn text_mut(&mut self) -> Option<&mut TextBlock> {
        self.extra.text.as_ref()?;
        self.extra_mut().text.as_mut().map(Arc::make_mut)
    }
}
