//! Colours and the styles of lines, fills and markers.

use std::borrow::Cow;

use schemars::{JsonSchema, Schema, SchemaGenerator, json_schema};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::error::IrError;

/// An sRGB colour with straight (non-premultiplied) alpha.
///
/// Each component lies in the range 0 to 1. In JSON a colour is the string
/// `#rrggbb` when it is opaque, or `#rrggbbaa` otherwise, so the stored precision
/// is eight bits per component.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Colour {
    /// The red component, from 0 to 1.
    pub r: f32,
    /// The green component, from 0 to 1.
    pub g: f32,
    /// The blue component, from 0 to 1.
    pub b: f32,
    /// The opacity, from 0 (transparent) to 1 (opaque).
    pub a: f32,
}

impl Colour {
    /// Opaque black.
    pub const BLACK: Colour = Colour::rgb(0.0, 0.0, 0.0);
    /// Opaque white.
    pub const WHITE: Colour = Colour::rgb(1.0, 1.0, 1.0);

    /// Creates an opaque colour from red, green and blue components between 0 and 1.
    pub const fn rgb(r: f32, g: f32, b: f32) -> Self {
        Self { r, g, b, a: 1.0 }
    }

    /// Creates a colour from red, green, blue and alpha components between 0 and 1.
    pub const fn rgba(r: f32, g: f32, b: f32, a: f32) -> Self {
        Self { r, g, b, a }
    }

    /// Parses a colour from `#rrggbb` or `#rrggbbaa`, accepting upper- or lower-case
    /// hexadecimal digits.
    ///
    /// Each two-digit byte `n` becomes the component `n as f32 / 255.0`, so that a
    /// parsed colour compares equal to the same colour constructed from `n / 255`.
    ///
    /// # Errors
    ///
    /// Returns [`IrError::InvalidColour`] when the string has any other form.
    pub fn from_hex(hex: &str) -> Result<Self, IrError> {
        let invalid = || IrError::InvalidColour(hex.to_owned());
        let digits = hex.strip_prefix('#').ok_or_else(invalid)?.as_bytes();
        if !matches!(digits.len(), 6 | 8) || !digits.iter().all(u8::is_ascii_hexdigit) {
            return Err(invalid());
        }
        let component = |i: usize| {
            let byte = (hex_value(digits[i]) << 4) | hex_value(digits[i + 1]);
            f32::from(byte) / 255.0
        };
        let a = if digits.len() == 8 { component(6) } else { 1.0 };
        Ok(Self::rgba(component(0), component(2), component(4), a))
    }

    /// Formats the colour as lower-case `#rrggbb` when it is opaque, or as
    /// `#rrggbbaa` otherwise, rounding each component to the nearest of 256 levels.
    pub fn to_hex(&self) -> String {
        let [r, g, b, a] = [self.r, self.g, self.b, self.a].map(level);
        if a == u8::MAX {
            format!("#{r:02x}{g:02x}{b:02x}")
        } else {
            format!("#{r:02x}{g:02x}{b:02x}{a:02x}")
        }
    }
}

/// Returns the value of an ASCII hexadecimal digit.
fn hex_value(digit: u8) -> u8 {
    match digit {
        b'0'..=b'9' => digit - b'0',
        b'a'..=b'f' => digit - b'a' + 10,
        _ => digit - b'A' + 10,
    }
}

/// Rounds a colour component to the nearest of 256 levels, clamping it to the range
/// 0 to 1 first; a NaN component becomes level 0.
fn level(component: f32) -> u8 {
    // The clamped, rounded value lies in 0..=255 (or is NaN, which casts to 0).
    (component.clamp(0.0, 1.0) * 255.0).round() as u8
}

impl Default for Colour {
    fn default() -> Self {
        Self::BLACK
    }
}

impl Serialize for Colour {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.to_hex())
    }
}

impl<'de> Deserialize<'de> for Colour {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let hex = String::deserialize(deserializer)?;
        Colour::from_hex(&hex).map_err(serde::de::Error::custom)
    }
}

impl JsonSchema for Colour {
    fn schema_name() -> Cow<'static, str> {
        "Colour".into()
    }

    fn json_schema(_generator: &mut SchemaGenerator) -> Schema {
        json_schema!({
            "type": "string",
            "pattern": "^#([0-9a-fA-F]{6}|[0-9a-fA-F]{8})$",
            "description": "An sRGB colour with straight alpha, written as #rrggbb when opaque or #rrggbbaa otherwise."
        })
    }
}

/// How the colour of a line, fill or marker is chosen.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ColourSpec {
    /// The renderer chooses the colour: for series this is the next colour of the
    /// axes colour order (Okabe–Ito), inside a marker of a series it is the colour of
    /// the series' line, and on the isolines and bands of a contour, the faces and edges of a
    /// surface and the faces and outlines of cells, which have no colour of their own, it is
    /// the colour mapped through the artist's colour scale, as for `colourmapped`.
    #[default]
    Auto,
    /// A fixed colour.
    Rgba {
        /// The colour to use.
        colour: Colour,
    },
    /// The colour is mapped from the data value through the colour scale that the
    /// artist names.
    Colourmapped,
}

/// Returns true, the value that a `visible` property absent from JSON takes.
pub(crate) fn shown() -> bool {
    true
}

/// Returns whether a part is visible, in which case JSON omits its `visible` property.
pub(crate) fn is_shown(visible: &bool) -> bool {
    *visible
}

/// The frame of an axes or a legend: the outline drawn around it, with the background of a
/// legend inside a plot area.
///
/// A frame holds only its visibility, because the compiler fixes the stroke of every frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub struct Frame {
    /// Whether the frame is drawn.
    ///
    /// The property is omitted from JSON when it is true, and is true when JSON omits it.
    #[serde(default = "shown", skip_serializing_if = "is_shown")]
    pub visible: bool,
}

impl Default for Frame {
    /// A visible frame.
    fn default() -> Self {
        Self { visible: true }
    }
}

/// Returns 1, the opacity that an opacity absent from JSON takes.
pub(crate) fn opaque() -> f64 {
    1.0
}

/// Returns whether an opacity is exactly 1, in which case JSON omits it.
pub(crate) fn is_opaque(opacity: &f64) -> bool {
    *opacity == 1.0
}

/// A stroked line: a line through data, an outline or an edge.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct LineStyle {
    /// Whether the line is drawn. A hidden line keeps its style, so that showing it
    /// again restores it.
    ///
    /// The property is omitted from JSON when it is true, and is true when JSON omits it.
    #[serde(default = "shown", skip_serializing_if = "is_shown")]
    pub visible: bool,
    /// The colour of the line.
    pub colour: ColourSpec,
    /// The width of the line in points.
    pub width_pt: f64,
    /// The dash pattern of the line.
    pub dash: DashStyle,
    /// The opacity of the line, from 0 (transparent) to 1 (opaque), which multiplies the
    /// alpha of its colour.
    ///
    /// The property is omitted from JSON when it is 1, and is 1 when JSON omits it.
    #[serde(default = "opaque", skip_serializing_if = "is_opaque")]
    pub opacity: f64,
}

impl Default for LineStyle {
    /// A visible, solid, opaque line 0.75 points wide in the automatic colour.
    fn default() -> Self {
        Self {
            visible: true,
            colour: ColourSpec::Auto,
            width_pt: 0.75,
            dash: DashStyle::Solid,
            opacity: 1.0,
        }
    }
}

impl LineStyle {
    /// Returns how the colour of the line is chosen, or `None` when the line is hidden.
    #[must_use]
    pub fn shown_colour(&self) -> Option<ColourSpec> {
        self.visible.then_some(self.colour)
    }
}

/// The dash pattern of a stroked line.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum DashStyle {
    /// A continuous line.
    #[default]
    Solid,
    /// A line of dashes.
    Dashed,
    /// A line of dots.
    Dotted,
    /// A line of alternating dashes and dots.
    DashDot,
    /// A line of dashes, each followed by two dots.
    DashDotDot,
    /// A line of long dashes.
    LongDash,
}

/// A filled area: the face of a marker, bar, cell or surface, the bands of a contour, or
/// the area beneath a series or stairs.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct FillStyle {
    /// Whether the fill is drawn. A hidden fill keeps its style, so that showing it again
    /// restores it.
    ///
    /// The property is omitted from JSON when it is true, and is true when JSON omits it.
    #[serde(default = "shown", skip_serializing_if = "is_shown")]
    pub visible: bool,
    /// The colour of the fill.
    pub colour: ColourSpec,
    /// The opacity of the fill, from 0 (transparent) to 1 (opaque), which multiplies the
    /// alpha of its colour.
    ///
    /// The property is omitted from JSON when it is 1, and is 1 when JSON omits it.
    #[serde(default = "opaque", skip_serializing_if = "is_opaque")]
    pub opacity: f64,
}

impl Default for FillStyle {
    /// A visible, opaque fill in the automatic colour.
    fn default() -> Self {
        Self {
            visible: true,
            colour: ColourSpec::Auto,
            opacity: 1.0,
        }
    }
}

impl FillStyle {
    /// Returns a hidden, opaque fill in the given colour.
    pub const fn hidden(colour: ColourSpec) -> Self {
        Self {
            visible: false,
            colour,
            opacity: 1.0,
        }
    }

    /// Returns how the colour of the fill is chosen, or `None` when the fill is hidden.
    #[must_use]
    pub fn shown_colour(&self) -> Option<ColourSpec> {
        self.visible.then_some(self.colour)
    }
}

/// The markers drawn at data points.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct MarkerStyle {
    /// Whether the markers are drawn. Hidden markers keep their style, so that showing
    /// them again restores it.
    ///
    /// The property is omitted from JSON when it is true, and is true when JSON omits it.
    #[serde(default = "shown", skip_serializing_if = "is_shown")]
    pub visible: bool,
    /// The shape of the markers.
    pub shape: MarkerShape,
    /// The size of the markers in points, measured as the width of a marker.
    pub size_pt: f64,
    /// The interior of the markers. Markers whose face and edge are both hidden draw
    /// nothing.
    pub face: FillStyle,
    /// The outline of the markers, and the strokes of the shapes that are strokes alone.
    /// It is drawn solid at its own width, whatever its dash pattern.
    pub edge: LineStyle,
}

/// The width of a marker edge by default, in points.
const DEFAULT_MARKER_EDGE_WIDTH_PT: f64 = 0.5;

impl Default for MarkerStyle {
    /// Hidden circles 4 points wide, whose face is hidden and whose edge is a solid,
    /// opaque line 0.5 points wide in the automatic colour, so that showing them draws
    /// outlined circles in the colour of their series.
    fn default() -> Self {
        Self {
            visible: false,
            shape: MarkerShape::Circle,
            size_pt: 4.0,
            face: FillStyle::hidden(ColourSpec::Auto),
            edge: LineStyle {
                width_pt: DEFAULT_MARKER_EDGE_WIDTH_PT,
                ..LineStyle::default()
            },
        }
    }
}

/// The shape of a marker.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum MarkerShape {
    /// A circle.
    #[default]
    Circle,
    /// An axis-aligned square.
    Square,
    /// A square rotated by 45 degrees.
    Diamond,
    /// A triangle pointing upwards.
    TriangleUp,
    /// A triangle pointing downwards.
    TriangleDown,
    /// A plus sign.
    Plus,
    /// A diagonal cross.
    Cross,
    /// A small filled dot.
    Point,
    /// A vertical tick, a stroke as tall as the marker size (`'|'` in Matplotlib).
    VLine,
    /// A horizontal tick, a stroke as wide as the marker size (`'_'` in Matplotlib).
    HLine,
}
