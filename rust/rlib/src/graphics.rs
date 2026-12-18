//! Typed Stage 5 graphics API types.
//!
//! Wire encoding lives in [`crate::protocol::request`] and reply decoding in
//! [`crate::protocol::reply`]; this module contains the public types and the
//! validation helpers shared by the client API.

use std::fmt;

use crate::client::Window;
use crate::error::EncodeError;
use crate::resource::ResourceId;

/// All defined GC value-mask bits (bits 0..=22).
pub const GC_VALUE_MASK_ALLOWED: u32 = 0x007f_ffff;

/// A validated GC component mask.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct GcMask(u32);

impl GcMask {
    pub const EMPTY: Self = Self(0);
    pub const ALL: Self = Self(GC_VALUE_MASK_ALLOWED);

    pub const fn bits(self) -> u32 {
        self.0
    }

    pub fn from_bits(bits: u32) -> Result<Self, EncodeError> {
        if bits & !GC_VALUE_MASK_ALLOWED != 0 {
            return Err(EncodeError::InvalidValue {
                field: "value_mask",
                value: u64::from(bits),
            });
        }
        Ok(Self(bits))
    }
}

macro_rules! raw_enum {
    ($name:ident { $($variant:ident = $value:expr),+ $(,)? }) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        #[repr(u8)]
        pub enum $name {
            $($variant = $value),+
        }

        impl $name {
            pub const fn raw(self) -> u8 {
                self as u8
            }

            pub const fn from_raw(value: u8) -> Option<Self> {
                match value {
                    $($value => Some(Self::$variant),)+
                    _ => None,
                }
            }
        }
    };
}

raw_enum!(GcFunction {
    Clear = 0,
    And = 1,
    AndReverse = 2,
    Copy = 3,
    AndInverted = 4,
    NoOp = 5,
    Xor = 6,
    Or = 7,
    Nor = 8,
    Equiv = 9,
    Invert = 10,
    OrReverse = 11,
    CopyInverted = 12,
    OrInverted = 13,
    Nand = 14,
    Set = 15,
});

raw_enum!(LineStyle {
    Solid = 0,
    OnOffDash = 1,
    DoubleDash = 2,
});

raw_enum!(CapStyle {
    NotLast = 0,
    Butt = 1,
    Round = 2,
    Projecting = 3,
});

raw_enum!(JoinStyle {
    Miter = 0,
    Round = 1,
    Bevel = 2,
});

raw_enum!(FillStyle {
    Solid = 0,
    Tiled = 1,
    Stippled = 2,
    OpaqueStippled = 3,
});

raw_enum!(FillRule {
    EvenOdd = 0,
    Winding = 1,
});

raw_enum!(SubwindowMode {
    ClipByChildren = 0,
    IncludeInferiors = 1,
});

raw_enum!(ArcMode {
    Chord = 0,
    PieSlice = 1,
});

raw_enum!(CoordMode {
    Origin = 0,
    Previous = 1,
});

raw_enum!(PolyShape {
    Complex = 0,
    Nonconvex = 1,
    Convex = 2,
});

raw_enum!(ImageFormat {
    Bitmap = 0,
    XYPixmap = 1,
    ZPixmap = 2,
});

/// GC components accepted by CreateGC, ChangeGC and CopyGC.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct GcValues {
    pub function: Option<GcFunction>,
    pub plane_mask: Option<u32>,
    pub foreground: Option<u32>,
    pub background: Option<u32>,
    pub line_width: Option<u16>,
    pub line_style: Option<LineStyle>,
    pub cap_style: Option<CapStyle>,
    pub join_style: Option<JoinStyle>,
    pub fill_style: Option<FillStyle>,
    pub fill_rule: Option<FillRule>,
    pub tile: Option<u32>,
    pub stipple: Option<u32>,
    pub tile_stipple_x_origin: Option<i16>,
    pub tile_stipple_y_origin: Option<i16>,
    pub font: Option<u32>,
    pub subwindow_mode: Option<SubwindowMode>,
    pub graphics_exposures: Option<bool>,
    pub clip_x_origin: Option<i16>,
    pub clip_y_origin: Option<i16>,
    pub clip_mask: Option<u32>,
    pub dash_offset: Option<u16>,
    pub dash_list: Option<u8>,
    pub arc_mode: Option<ArcMode>,
}

impl GcValues {
    pub fn mask(&self) -> GcMask {
        let mut bits = 0u32;
        macro_rules! bit {
            ($index:expr, $field:expr) => {
                if $field.is_some() {
                    bits |= 1u32 << $index;
                }
            };
        }
        bit!(0, self.function);
        bit!(1, self.plane_mask);
        bit!(2, self.foreground);
        bit!(3, self.background);
        bit!(4, self.line_width);
        bit!(5, self.line_style);
        bit!(6, self.cap_style);
        bit!(7, self.join_style);
        bit!(8, self.fill_style);
        bit!(9, self.fill_rule);
        bit!(10, self.tile);
        bit!(11, self.stipple);
        bit!(12, self.tile_stipple_x_origin);
        bit!(13, self.tile_stipple_y_origin);
        bit!(14, self.font);
        bit!(15, self.subwindow_mode);
        bit!(16, self.graphics_exposures);
        bit!(17, self.clip_x_origin);
        bit!(18, self.clip_y_origin);
        bit!(19, self.clip_mask);
        bit!(20, self.dash_offset);
        bit!(21, self.dash_list);
        bit!(22, self.arc_mode);
        GcMask(bits)
    }

    /// Return the mask and wire `LISTofVALUE` words in bit order.
    pub fn encode(&self) -> (GcMask, Vec<u32>) {
        let mut values = Vec::new();
        macro_rules! push {
            ($field:expr) => {
                if let Some(value) = $field {
                    values.push(value);
                }
            };
        }
        push!(self.function.map(|v| u32::from(v.raw())));
        push!(self.plane_mask);
        push!(self.foreground);
        push!(self.background);
        push!(self.line_width.map(u32::from));
        push!(self.line_style.map(|v| u32::from(v.raw())));
        push!(self.cap_style.map(|v| u32::from(v.raw())));
        push!(self.join_style.map(|v| u32::from(v.raw())));
        push!(self.fill_style.map(|v| u32::from(v.raw())));
        push!(self.fill_rule.map(|v| u32::from(v.raw())));
        push!(self.tile);
        push!(self.stipple);
        push!(self.tile_stipple_x_origin.map(|v| u32::from(v as u16)));
        push!(self.tile_stipple_y_origin.map(|v| u32::from(v as u16)));
        push!(self.font);
        push!(self.subwindow_mode.map(|v| u32::from(v.raw())));
        push!(self.graphics_exposures.map(u32::from));
        push!(self.clip_x_origin.map(|v| u32::from(v as u16)));
        push!(self.clip_y_origin.map(|v| u32::from(v as u16)));
        push!(self.clip_mask);
        push!(self.dash_offset.map(u32::from));
        push!(self.dash_list.map(u32::from));
        push!(self.arc_mode.map(|v| u32::from(v.raw())));
        (self.mask(), values)
    }
}

/// A generational GC handle.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct GraphicsContext {
    handle: ResourceId,
}

impl GraphicsContext {
    pub(crate) fn new(handle: ResourceId) -> Self {
        Self { handle }
    }

    pub fn handle(self) -> ResourceId {
        self.handle
    }

    pub fn raw(self) -> u32 {
        self.handle.raw()
    }
}

/// A generational pixmap handle with its created depth.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Pixmap {
    handle: ResourceId,
    depth: u8,
}

impl Pixmap {
    pub(crate) fn new(handle: ResourceId, depth: u8) -> Self {
        Self { handle, depth }
    }

    pub fn handle(self) -> ResourceId {
        self.handle
    }

    pub fn raw(self) -> u32 {
        self.handle.raw()
    }

    pub const fn depth(self) -> u8 {
        self.depth
    }
}

/// A generational font handle.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Font {
    handle: ResourceId,
}

impl Font {
    pub(crate) fn new(handle: ResourceId) -> Self {
        Self { handle }
    }

    pub fn handle(self) -> ResourceId {
        self.handle
    }

    pub fn raw(self) -> u32 {
        self.handle.raw()
    }
}

/// A graphics drawable: a window, a pixmap, or the screen root window.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Drawable {
    Window(Window),
    Pixmap(Pixmap),
    Root,
}

impl From<Window> for Drawable {
    fn from(window: Window) -> Self {
        Self::Window(window)
    }
}

impl From<Pixmap> for Drawable {
    fn from(pixmap: Pixmap) -> Self {
        Self::Pixmap(pixmap)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Point {
    pub x: i16,
    pub y: i16,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rectangle {
    pub x: i16,
    pub y: i16,
    pub width: u16,
    pub height: u16,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Segment {
    pub x1: i16,
    pub y1: i16,
    pub x2: i16,
    pub y2: i16,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Arc {
    pub x: i16,
    pub y: i16,
    pub width: u16,
    pub height: u16,
    pub angle1: i16,
    pub angle2: i16,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Rgb {
    pub red: u16,
    pub green: u16,
    pub blue: u16,
}

/// Image payload in the format described by X11 connection setup.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Image {
    pub width: u16,
    pub height: u16,
    pub depth: u8,
    pub format: ImageFormat,
    pub left_pad: u8,
    pub data: Vec<u8>,
}

impl Image {
    pub fn new(
        width: u16,
        height: u16,
        depth: u8,
        format: ImageFormat,
        left_pad: u8,
        data: Vec<u8>,
    ) -> Self {
        Self {
            width,
            height,
            depth,
            format,
            left_pad,
            data,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GetImageResult {
    pub sequence: u16,
    pub visual: u32,
    pub image: Image,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ShapeVersion {
    pub major: u16,
    pub minor: u16,
}

raw_enum!(ShapeKind {
    Bounding = 0,
    Clip = 1,
    Input = 2,
});

raw_enum!(ShapeOp {
    Set = 0,
    Union = 1,
    Intersect = 2,
    Subtract = 3,
    Invert = 4,
});

raw_enum!(ShapeOrdering {
    Unsorted = 0,
    YSorted = 1,
    YXSorted = 2,
    YXBanded = 3,
});

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShapeExtentsReply {
    pub sequence: u16,
    pub bounding_shaped: bool,
    pub clip_shaped: bool,
    pub bounding: Rectangle,
    pub clip: Rectangle,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShapeRectanglesReply {
    pub sequence: u16,
    pub ordering: ShapeOrdering,
    pub rectangles: Vec<Rectangle>,
}

/// Errors specific to Stage 5 graphics validation and extension handling.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GraphicsError {
    InvalidValue { field: &'static str, value: u64 },
    InvalidDimensions { field: &'static str, value: u64 },
    EmptyList { field: &'static str },
    TooManyItems { field: &'static str, count: usize, max: usize },
    ImageLengthMismatch { expected: usize, actual: usize },
    ImageLengthOverflow,
    TruncatedReply { expected: usize, actual: usize },
    ImageDepthMismatch { drawable: u8, image: u8 },
    UnsupportedDepth { depth: u8 },
    UnsupportedFormat { depth: u8 },
    UnsupportedImageByteOrder,
    ExtensionUnavailable { name: &'static str },
    UnsupportedExtensionVersion { name: &'static str, major: u16, minor: u16 },
    InvalidExtensionOpcode { value: u8 },
}

impl fmt::Display for GraphicsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidValue { field, value } => {
                write!(f, "invalid value for {field}: {value}")
            }
            Self::InvalidDimensions { field, value } => {
                write!(f, "invalid image dimension {field}: {value}")
            }
            Self::EmptyList { field } => write!(f, "{field} must not be empty"),
            Self::TooManyItems { field, count, max } => {
                write!(f, "{field} has {count} entries, maximum is {max}")
            }
            Self::ImageLengthMismatch { expected, actual } => write!(
                f,
                "image payload length {actual} does not match expected {expected}"
            ),
            Self::ImageLengthOverflow => f.write_str("image payload length overflow"),
            Self::TruncatedReply { expected, actual } => write!(
                f,
                "truncated reply: expected at least {expected} bytes, got {actual}"
            ),
            Self::ImageDepthMismatch { drawable, image } => write!(
                f,
                "image depth {image} does not match drawable depth {drawable}"
            ),
            Self::UnsupportedDepth { depth } => {
                write!(f, "depth {depth} is not advertised by the X11 setup")
            }
            Self::UnsupportedFormat { depth } => {
                write!(f, "no pixmap format advertised for depth {depth}")
            }
            Self::UnsupportedImageByteOrder => {
                f.write_str("MSBFirst image byte order is not supported by this LSBFirst client")
            }
            Self::ExtensionUnavailable { name } => {
                write!(f, "X11 extension {name} is unavailable")
            }
            Self::UnsupportedExtensionVersion { name, major, minor } => write!(
                f,
                "X11 extension {name} version {major}.{minor} is unsupported"
            ),
            Self::InvalidExtensionOpcode { value } => {
                write!(f, "invalid extension major opcode {value}")
            }
        }
    }
}

impl std::error::Error for GraphicsError {}
