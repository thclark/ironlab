//! The single description of the IR's settable properties, and the walk that reads and
//! writes them.
//!
//! Every settable property of every kind of node is declared exactly once, in the
//! `ir_node!`, `ir_value!` and `ir_tagged!` invocations at the end of this file. Each
//! declaration names the field as the Protocol Buffers schema names it, gives its Rust
//! field and type, says whether it may be absent, and documents it. From that one
//! declaration the macros generate the entry in the registry that [`properties`] returns,
//! the read performed by [`Figure::get`] and the write performed by
//! [`Edit::Set`](crate::Edit::Set), so a reader and a writer cannot disagree about which
//! field a path names, and a field added to the IR without a declaration here is missing
//! from all three at once.
//!
//! [`properties`]: crate::properties
//! [`Figure::get`]: crate::Figure::get

use std::collections::BTreeMap;

use crate::artist::{
    Bar, BarOffset, BarWidth, BinRule, Binning, Binning2d, Bins, CellEdges, CellGap, Cells,
    Contour, ContourPlacement, Coords, Grid, HistNorm, Image, ImagePlacement, ImagePlane, Levels,
    Orientation, PerBar, PixelRange, Quiver, QuiverScale, ScalarImage, Series, Stairs, StairsData,
    StepAt, Surface,
};
use crate::axes::{
    AngleUnits, Aspect, AspectAdjust, Axes, Axis, AxisLine, AxisSide, ColourmapName, GridLines,
    InsideColourbar, InsideColourbarSide, Limits, PolarAngle, PolarView, Projection, Scale,
    SphericalView, TickLabelText, TickLabels, TickMarks, Ticks, View3d,
};
use crate::colour_scale::{
    CategoricalColourScale, ColourCategory, ColourScale, ColourScaleKind, ColourScaleLevels,
    ColourScaleNorm, ColourScaleOutOfRange, Colourmap, ContinuousColourScale, DiscreteColourScale,
    IndexedColourScale, Key, OutOfRange,
};
use crate::data::DataArray;
use crate::edit::path::PropertyPath;
use crate::edit::registry::Property;
use crate::edit::value::{Value, ValueType};
use crate::figure::{Embolden, Figure, FigureSize, FontSetId, Parameter};
use crate::ids::NodeId;
use crate::layout::{Cell, TileLayout, TrackSize};
use crate::legend::{
    InsideLegend, Legend, LegendEntryColumns, LegendEntryLayout, LegendEntryOrder, LegendLocation,
    PanelLegend,
};
use crate::link::AxisLink;
use crate::nodes::{NodeKind, describe};
use crate::panel::{
    ColourbarOrientation, ColourbarTitlePlacement, Panel, PanelColourbar, PanelContent,
    PanelLocation,
};
use crate::style::{
    Colour, ColourSpec, DashStyle, FillStyle, Frame, LineStyle, MarkerShape, MarkerStyle,
};
use crate::text::{Interpreter, Label, Text, Title, TitleAlign};

/// Why a step of a path walk failed, before it is given the node and the path that make
/// it an [`EditError`](crate::EditError).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Step {
    /// The path names a field that the value does not have.
    Unknown,
    /// The path descends into a variant that is not the one currently set.
    Inactive,
    /// The path descends through an optional value that is absent.
    Absent,
    /// The path names a property that edits cannot set.
    ReadOnly,
    /// The path names an entry of a list by an index that the list does not have.
    OutOfRange {
        /// The number of entries in the list.
        count: usize,
    },
    /// The value is not of the type of the property.
    Type {
        /// The type of the property.
        expected: ValueType,
        /// The type of the value supplied, or `None` for [`Value::Unset`].
        found: Option<ValueType>,
    },
}

/// A value of the IR that a property path can name or descend into.
pub(crate) trait Walk: Clone {
    /// The type of the [`Value`] that this value becomes.
    const TYPE: ValueType;

    /// Returns the value itself for an empty path, or the property at the path within
    /// it.
    fn get(&self, path: &[String]) -> Result<Value, Step>;

    /// Replaces the value itself for an empty path, or the property at the path within
    /// it.
    fn set(&mut self, path: &[String], value: Value) -> Result<(), Step>;

    /// Appends every property below this value to `out`, with the segments of `prefix`
    /// before each path, leaving `prefix` as it found it.
    fn describe(prefix: &mut Vec<&'static str>, conditional: bool, out: &mut Vec<Property>);
}

/// A node of the figure tree, whose fields a property path starts at.
pub(crate) trait WalkNode {
    /// Returns the property at the path within the node.
    fn node_get(&self, path: &[String]) -> Result<Value, Step>;

    /// Replaces the property at the path within the node.
    fn node_set(&mut self, path: &[String], value: Value) -> Result<(), Step>;

    /// Appends every settable property of the node to `out`.
    fn node_describe(out: &mut Vec<Property>);
}

/// Clones a value without naming its type, so that cloning a value that happens to be
/// `Copy` reads the same for every kind of property.
fn cloned<T: Clone>(value: &T) -> T {
    value.clone()
}

// ---------------------------------------------------------------------------------
// The per-field rules, shared by the three macros below
// ---------------------------------------------------------------------------------

/// Reads a field according to its rule: `plain` descends into it, `optional` reads an
/// absent value as [`Value::Unset`] and refuses to descend through it, and `hidden`
/// reports the field, and everything below it, as read-only.
///
/// A hidden field is named only so that the declaration is checked against the
/// structure; its type is never used, and is written `()`.
macro_rules! walk_get {
    (entries, $value:expr, $rest:expr) => {
        entries_get($value, $rest)
    };
    (hidden, $value:expr, $rest:expr) => {{
        let _ = ($value, $rest);
        Err(Step::ReadOnly)
    }};
    (optional, $value:expr, $rest:expr) => {
        match $value {
            Some(inner) => Walk::get(inner, $rest),
            None if $rest.is_empty() => Ok(Value::Unset),
            None => Err(Step::Absent),
        }
    };
    (plain, $value:expr, $rest:expr) => {
        Walk::get($value, $rest)
    };
}

/// Writes a field according to its rule. An optional field is cleared by
/// [`Value::Unset`] and created from its default by a value of its own type, so that
/// the type of the value is checked in exactly one place.
macro_rules! walk_set {
    (entries, $place:expr, $rest:expr, $value:expr) => {
        entries_set($place, $rest, $value)
    };
    (hidden, $place:expr, $rest:expr, $value:expr) => {{
        let _ = ($place, $rest);
        Err(Step::ReadOnly)
    }};
    (optional, $place:expr, $rest:expr, $value:expr) => {{
        let place = $place;
        let value = $value;
        if $rest.is_empty() && value == Value::Unset {
            *place = None;
            Ok(())
        } else {
            match place {
                Some(inner) => Walk::set(inner, $rest, value),
                None if $rest.is_empty() => {
                    let mut fresh = Default::default();
                    Walk::set(&mut fresh, $rest, value)?;
                    *place = Some(fresh);
                    Ok(())
                }
                None => Err(Step::Absent),
            }
        }
    }};
    (plain, $place:expr, $rest:expr, $value:expr) => {
        Walk::set($place, $rest, $value)
    };
}

/// Returns whether a field's rule makes it optional.
macro_rules! walk_optional {
    (optional) => {
        true
    };
    ($rule:tt) => {
        false
    };
}

/// Appends a field and the properties below it to the registry; a hidden field is not
/// settable and is not listed.
macro_rules! walk_describe {
    (hidden, $ty:ty, $name:literal, $docs:literal, $prefix:expr, $conditional:expr, $out:expr) => {};
    (entries, $ty:ty, $name:literal, $docs:literal, $prefix:expr, $conditional:expr, $out:expr) => {{
        $prefix.push($name);
        $prefix.push(ENTRY);
        <$ty as Entry>::describe_entry($prefix, $docs, $out);
        $prefix.pop();
        $prefix.pop();
    }};
    ($rule:tt, $ty:ty, $name:literal, $docs:literal, $prefix:expr, $conditional:expr, $out:expr) => {{
        $prefix.push($name);
        $out.push(Property {
            path: PropertyPath::of($prefix),
            value_type: <$ty as Walk>::TYPE,
            optional: walk_optional!($rule),
            conditional: $conditional,
            docs: $docs,
        });
        <$ty as Walk>::describe($prefix, $conditional || walk_optional!($rule), $out);
        $prefix.pop();
    }};
}

// ---------------------------------------------------------------------------------
// The three kinds of declaration
// ---------------------------------------------------------------------------------

/// Declares a value of the IR that has no fields of its own: a number, a string, a
/// reference, a list, a map or a simple enumeration.
macro_rules! ir_leaf {
    ($($ty:ty => $variant:ident;)*) => {$(
        impl Walk for $ty {
            const TYPE: ValueType = ValueType::$variant;

            fn get(&self, path: &[String]) -> Result<Value, Step> {
                if path.is_empty() {
                    Ok(Value::$variant(cloned(self)))
                } else {
                    Err(Step::Unknown)
                }
            }

            fn set(&mut self, path: &[String], value: Value) -> Result<(), Step> {
                if !path.is_empty() {
                    return Err(Step::Unknown);
                }
                match value {
                    Value::$variant(new) => {
                        *self = new;
                        Ok(())
                    }
                    other => Err(Step::Type {
                        expected: ValueType::$variant,
                        found: other.value_type(),
                    }),
                }
            }

            fn describe(_prefix: &mut Vec<&'static str>, _conditional: bool, _out: &mut Vec<Property>) {}
        }
    )*};
}

/// Declares a value of the IR that is a structure of fields.
macro_rules! ir_value {
    ($(
        $ty:ident as $variant:ident {
            $( $rule:tt $name:literal => $field:ident : $fty:ty = $docs:literal; )*
        }
    )*) => {$(
        impl Walk for $ty {
            const TYPE: ValueType = ValueType::$variant;

            fn get(&self, path: &[String]) -> Result<Value, Step> {
                let Some((head, rest)) = path.split_first() else {
                    return Ok(Value::$variant(cloned(self)));
                };
                match head.as_str() {
                    $( $name => walk_get!($rule, &self.$field, rest), )*
                    _ => Err(Step::Unknown),
                }
            }

            fn set(&mut self, path: &[String], value: Value) -> Result<(), Step> {
                let Some((head, rest)) = path.split_first() else {
                    return match value {
                        Value::$variant(new) => {
                            *self = new;
                            Ok(())
                        }
                        other => Err(Step::Type {
                            expected: ValueType::$variant,
                            found: other.value_type(),
                        }),
                    };
                };
                match head.as_str() {
                    $( $name => walk_set!($rule, &mut self.$field, rest, value), )*
                    _ => Err(Step::Unknown),
                }
            }

            fn describe(prefix: &mut Vec<&'static str>, conditional: bool, out: &mut Vec<Property>) {
                $( walk_describe!($rule, $fty, $name, $docs, prefix, conditional, out); )*
            }
        }
    )*};
}

/// Declares a tagged value of the IR: an enumeration whose variants carry fields, which
/// a path descends into by naming a field of the variant that is currently set.
///
/// A field of a variant is named by its identifier, or by its position (`0`) for a
/// variant that holds a single unnamed value, which the declaration gives a name.
macro_rules! ir_tagged {
    ($(
        $ty:ident as $variant:ident {
            $( $case:ident {
                $( $rule:tt $name:literal => $field:tt : $fty:ty = $docs:literal; )*
            } )*
        }
    )*) => {$(
        impl Walk for $ty {
            const TYPE: ValueType = ValueType::$variant;

            fn get(&self, path: &[String]) -> Result<Value, Step> {
                let Some((head, rest)) = path.split_first() else {
                    return Ok(Value::$variant(cloned(self)));
                };
                match (self, head.as_str()) {
                    $($( ($ty::$case { $field: bound, .. }, $name) => walk_get!($rule, bound, rest), )*)*
                    (_, other) => Err(inactive_or_unknown(other, &[$($($name,)*)*])),
                }
            }

            fn set(&mut self, path: &[String], value: Value) -> Result<(), Step> {
                let Some((head, rest)) = path.split_first() else {
                    return match value {
                        Value::$variant(new) => {
                            *self = new;
                            Ok(())
                        }
                        other => Err(Step::Type {
                            expected: ValueType::$variant,
                            found: other.value_type(),
                        }),
                    };
                };
                match (self, head.as_str()) {
                    $($( ($ty::$case { $field: bound, .. }, $name) => walk_set!($rule, bound, rest, value), )*)*
                    (_, other) => Err(inactive_or_unknown(other, &[$($($name,)*)*])),
                }
            }

            fn describe(prefix: &mut Vec<&'static str>, _conditional: bool, out: &mut Vec<Property>) {
                // Every field of a variant is reachable only while that variant is set.
                $($( walk_describe!($rule, $fty, $name, $docs, prefix, true, out); )*)*
            }
        }
    )*};
}

/// Declares a node of the figure tree, whose fields a property path starts at.
macro_rules! ir_node {
    ($(
        $ty:ident {
            $( $rule:tt $name:literal => $field:ident : $fty:ty = $docs:literal; )*
        }
    )*) => {$(
        impl WalkNode for $ty {
            fn node_get(&self, path: &[String]) -> Result<Value, Step> {
                let Some((head, rest)) = path.split_first() else {
                    return Err(Step::Unknown);
                };
                match head.as_str() {
                    $( $name => walk_get!($rule, &self.$field, rest), )*
                    _ => Err(Step::Unknown),
                }
            }

            fn node_set(&mut self, path: &[String], value: Value) -> Result<(), Step> {
                let Some((head, rest)) = path.split_first() else {
                    return Err(Step::Unknown);
                };
                match head.as_str() {
                    $( $name => walk_set!($rule, &mut self.$field, rest, value), )*
                    _ => Err(Step::Unknown),
                }
            }

            fn node_describe(out: &mut Vec<Property>) {
                let prefix = &mut Vec::new();
                $( walk_describe!($rule, $fty, $name, $docs, prefix, false, out); )*
            }
        }
    )*};
}

/// Returns the failure of a path that no variant of a tagged value has, or that belongs
/// to a variant other than the one currently set.
fn inactive_or_unknown(head: &str, fields: &[&str]) -> Step {
    if fields.contains(&head) {
        Step::Inactive
    } else {
        Step::Unknown
    }
}

// ---------------------------------------------------------------------------------
// The entries of a list
// ---------------------------------------------------------------------------------

/// The segment that stands for the index of an entry in the paths that describe the
/// entries of a list ([`entry_templates`]); it is never a segment of a path that an edit
/// names, because an index is written in decimal digits.
pub(crate) const ENTRY: &str = "#";

/// An entry of a list that a path addresses by its index, such as a colour of a palette.
///
/// The list itself is read-only, so that no edit changes how many entries there are; each
/// entry, or the properties below it, is settable.
pub(crate) trait Entry {
    /// Returns the entry itself for an empty path, or the property at the path within it.
    fn entry_get(&self, path: &[String]) -> Result<Value, Step>;

    /// Replaces the entry itself for an empty path, or the property at the path within it.
    fn entry_set(&mut self, path: &[String], value: Value) -> Result<(), Step>;

    /// Appends the entry (when it is settable as a whole) and every property below it to
    /// `out`, with `prefix`, which ends in [`ENTRY`], before each path, and `docs`
    /// describing the entry.
    fn describe_entry(prefix: &mut Vec<&'static str>, docs: &'static str, out: &mut Vec<Property>);
}

impl Entry for Colour {
    fn entry_get(&self, path: &[String]) -> Result<Value, Step> {
        Walk::get(self, path)
    }

    fn entry_set(&mut self, path: &[String], value: Value) -> Result<(), Step> {
        Walk::set(self, path, value)
    }

    fn describe_entry(prefix: &mut Vec<&'static str>, docs: &'static str, out: &mut Vec<Property>) {
        out.push(Property {
            path: PropertyPath::of(prefix),
            value_type: ValueType::Colour,
            optional: false,
            conditional: true,
            docs,
        });
        <Colour as Walk>::describe(prefix, true, out);
    }
}

impl Entry for ColourCategory {
    /// A category as a whole is not a value of its own; its colour and its label are.
    fn entry_get(&self, path: &[String]) -> Result<Value, Step> {
        match path.split_first() {
            None => Err(Step::ReadOnly),
            Some((head, rest)) => match head.as_str() {
                "colour" => Walk::get(&self.colour, rest),
                "label" => Walk::get(&self.label, rest),
                _ => Err(Step::Unknown),
            },
        }
    }

    fn entry_set(&mut self, path: &[String], value: Value) -> Result<(), Step> {
        match path.split_first() {
            None => Err(Step::ReadOnly),
            Some((head, rest)) => match head.as_str() {
                "colour" => Walk::set(&mut self.colour, rest, value),
                "label" => Walk::set(&mut self.label, rest, value),
                _ => Err(Step::Unknown),
            },
        }
    }

    fn describe_entry(
        prefix: &mut Vec<&'static str>,
        _docs: &'static str,
        out: &mut Vec<Property>,
    ) {
        walk_describe!(
            plain,
            Colour,
            "colour",
            "The colour of the category.",
            prefix,
            true,
            out
        );
        walk_describe!(
            plain,
            Text,
            "label",
            "The label of the category, drawn beside its square.",
            prefix,
            true,
            out
        );
    }
}

/// Returns the index named by a path segment written in canonical decimal form (digits
/// only, without a leading zero unless the index is zero), or `None` for any other
/// segment; an index too large for `usize` is `usize::MAX`, which no list reaches.
pub(crate) fn entry_index(segment: &str) -> Option<usize> {
    let canonical = !segment.is_empty()
        && segment.bytes().all(|b| b.is_ascii_digit())
        && (segment == "0" || !segment.starts_with('0'));
    canonical.then(|| segment.parse().unwrap_or(usize::MAX))
}

/// Finds the entry of `list` that the first segment of `path` names.
fn entry_of<'p, E>(list: &[E], path: &'p [String]) -> Result<(usize, &'p [String]), Step> {
    let Some((head, rest)) = path.split_first() else {
        return Err(Step::ReadOnly);
    };
    let index = entry_index(head).ok_or(Step::Unknown)?;
    if index >= list.len() {
        return Err(Step::OutOfRange { count: list.len() });
    }
    Ok((index, rest))
}

/// Reads an entry of a list, or a property below it; the list itself is read-only.
fn entries_get<E: Entry>(list: &[E], path: &[String]) -> Result<Value, Step> {
    let (index, rest) = entry_of(list, path)?;
    list[index].entry_get(rest)
}

/// Writes an entry of a list, or a property below it; the list itself is read-only.
fn entries_set<E: Entry>(list: &mut [E], path: &[String], value: Value) -> Result<(), Step> {
    let (index, rest) = entry_of(list, path)?;
    list[index].entry_set(rest, value)
}

// ---------------------------------------------------------------------------------
// The properties of the IR
// ---------------------------------------------------------------------------------

ir_leaf! {
    bool => Bool;
    u32 => UInt32;
    u64 => UInt64;
    f64 => Double;
    f32 => Float;
    String => String;
    NodeId => NodeId;
    Vec<f64> => Doubles;
    Vec<TrackSize> => TrackSizes;
    Vec<String> => Strings;
    Vec<Text> => Texts;
    Vec<AxisLink> => Links;
    BTreeMap<String, Parameter> => Parameters;
    Interpreter => Interpreter;
    FontSetId => FontSetId;
    Embolden => Embolden;
    PolarAngle => PolarAngle;
    AxisSide => AxisSide;
    Scale => Scale;
    ColourmapName => ColourmapName;
    ColourScaleNorm => ColourScaleNorm;
    LegendLocation => LegendLocation;
    PanelLocation => PanelLocation;
    ColourbarOrientation => ColourbarOrientation;
    InsideColourbarSide => InsideColourbarSide;
    ColourbarTitlePlacement => ColourbarTitlePlacement;
    LegendEntryOrder => LegendEntryOrder;
    AspectAdjust => AspectAdjust;
    TitleAlign => TitleAlign;
    DashStyle => DashStyle;
    MarkerShape => MarkerShape;
    Coords => Coords;
    Orientation => Orientation;
    StepAt => StepAt;
    BinRule => BinRule;
    HistNorm => HistNorm;
}

/// A range of two numbers, such as the range of a binning record, is read and written as
/// a whole as a list of exactly two numbers, and its ends one at a time as `low` and
/// `high`, the names the wire schema gives them.
impl Walk for [f64; 2] {
    const TYPE: ValueType = ValueType::Doubles;

    fn get(&self, path: &[String]) -> Result<Value, Step> {
        match path {
            [] => Ok(Value::Doubles(self.to_vec())),
            [end] if end == "low" => Ok(Value::Double(self[0])),
            [end] if end == "high" => Ok(Value::Double(self[1])),
            _ => Err(Step::Unknown),
        }
    }

    fn set(&mut self, path: &[String], value: Value) -> Result<(), Step> {
        let end = match path {
            [] => {
                return match value {
                    Value::Doubles(new) if new.len() == 2 => {
                        *self = [new[0], new[1]];
                        Ok(())
                    }
                    other => Err(Step::Type {
                        expected: ValueType::Doubles,
                        found: other.value_type(),
                    }),
                };
            }
            [end] if end == "low" => &mut self[0],
            [end] if end == "high" => &mut self[1],
            _ => return Err(Step::Unknown),
        };
        Walk::set(end, &[], value)
    }

    fn describe(prefix: &mut Vec<&'static str>, conditional: bool, out: &mut Vec<Property>) {
        walk_describe!(
            plain,
            f64,
            "low",
            "The low end of the range.",
            prefix,
            conditional,
            out
        );
        walk_describe!(
            plain,
            f64,
            "high",
            "The high end of the range.",
            prefix,
            conditional,
            out
        );
    }
}

ir_node! {
    Figure {
        hidden "schema_version" => schema_version: () = "";
        hidden "id" => id: () = "";
        optional "title" => title: Title =
            "The title drawn above all axes, aligned with the page inside its padding, or absent for no title.";
        plain "size" => size: FigureSize = "The physical size of the figure.";
        plain "font_set" => font_set: FontSetId = "The font set used for all text.";
        plain "font_size_pt" => font_size_pt: f64 =
            "The base font size in points; titles and tick labels are scaled from it.";
        plain "embolden" => embolden: Embolden =
            "How much heavier than designed the figure is drawn, for projection: the weight of its text and the thickness of its lines and edges, but not the size of its markers.";
        plain "background" => background: Colour = "The colour of the figure background.";
        plain "layout" => layout: TileLayout =
            "The grid of cells in which axes and panels are placed.";
        hidden "data" => data: () = "";
        hidden "colour_scales" => colour_scales: () = "";
        hidden "axes" => axes: () = "";
        hidden "panels" => panels: () = "";
        plain "links" => links: Vec<AxisLink> =
            "The groups of axes whose limits are linked along a dimension.";
        hidden "provenance" => provenance: () = "";
        plain "parameters" => parameters: BTreeMap<String, Parameter> =
            "Named values that describe the figure, used to sort, filter and search collections of figures.";
        plain "tags" => tags: Vec<String> =
            "Free words that describe the figure, used to filter and group collections of figures; never drawn.";
    }

    DataArray {
        hidden "id" => id: () = "";
        optional "name" => name: String =
            "The name that identifies the array to tools such as the inspector; never drawn.";
        hidden "array" => array: () = "";
    }

    ColourScale {
        hidden "id" => id: () = "";
        optional "title" => title: Title =
            "The title drawn with the scale beside every bar that shows it: along the bar or above it, as the bar places it, and aligned with the bar.";
        plain "kind" => kind: ColourScaleKind =
            "How values become colours and how the scale is drawn: continuous, discrete, indexed or categorical.";
        plain "non_finite" => non_finite: ColourScaleOutOfRange =
            "What is drawn for a value that is NaN or infinite, on every kind of scale.";
    }

    Axes {
        hidden "id" => id: () = "";
        plain "cell" => cell: Cell = "The cells of the figure's tile layout that the axes occupies.";
        plain "projection" => projection: Projection =
            "Whether the axes is two- or three-dimensional, with its three-dimensional view.";
        optional "title" => title: Title =
            "The title drawn above the axes, aligned with the plot area, or absent for no title.";
        plain "x" => x: Axis =
            "The horizontal axis in two dimensions, or the first horizontal axis in three.";
        plain "y" => y: Axis =
            "The vertical axis in two dimensions, or the second horizontal axis in three.";
        plain "z" => z: Axis =
            "The vertical axis in three dimensions; ignored by two-dimensional axes.";
        plain "aspect" => aspect: Aspect =
            "The ratios of the length of one data unit of y, and of z, to the length of one data unit of x; on a logarithmic axis the unit is one decade.";
        plain "aspect_adjust" => aspect_adjust: AspectAdjust =
            "How a fixed aspect is kept: by shaping the plot area or the box of a three-dimensional axes to the limits, or by widening the limits.";
        optional "colourbar" => colourbar: InsideColourbar =
            "The colourbar drawn inside the plot area along one of its edges, over the artists, or absent when the axes shows none.";
        plain "frame" => frame: Frame =
            "The frame of the axes: the full outline of the plot box, without which only the edges that carry tick labels are drawn.";
        optional "legend" => legend: Legend =
            "Where the legend entries of the axes are listed, or absent when they are not listed.";
        hidden "artists" => artists: () = "";
    }

    Panel {
        hidden "id" => id: () = "";
        plain "cell" => cell: Cell = "The cells of the figure's tile layout that the panel occupies.";
        plain "visible" => visible: bool =
            "Whether the panel is drawn; a hidden panel keeps its title, its content and its cells, and takes no room in a fitted row or column.";
        plain "location" => location: PanelLocation =
            "Where the content is placed within the panel, and where a colourbar shorter than its span is placed along it.";
        optional "title" => title: Title =
            "The heading drawn at the top of the panel's content, aligned with it; inside the border of a framed legend.";
        plain "content" => content: PanelContent = "What the panel holds.";
    }

    Series {
        hidden "id" => id: () = "";
        optional "label" => label: Label =
            "The label drawn beside the artist in a legend; an artist whose label is hidden or absent is listed in no legend.";
        plain "visible" => visible: bool = "Whether the artist is drawn.";
        plain "x" => x: NodeId = "The x coordinates of the points.";
        plain "y" => y: NodeId = "The y coordinates of the points.";
        optional "z" => z: NodeId =
            "The z coordinates of the points, allowed only in three-dimensional axes; when absent in three-dimensional axes the points lie in the plane z = 0.";
        plain "line" => line: LineStyle =
            "The line through the points, whose colour is the colour of the series.";
        plain "marker" => marker: MarkerStyle =
            "The markers at the points, which are hidden by default.";
        optional "size_pt" => size_pt: NodeId =
            "The diameter of each marker in points, one value per point; when absent every marker takes the marker size, which is always the size of the legend key.";
        optional "colour" => colour: NodeId =
            "The values that colour the series through its colour scale: one per point, which colours the markers and draws each segment as a gradient, or one per segment, which colours each segment of the line.";
        optional "colour_scale" => colour_scale: NodeId =
            "The colour scale through which the colour data is mapped; a series with colour data must name one.";
        plain "x_coords" => x_coords: Coords =
            "How the x values are placed: as data along the x axis, or as fractions of the plot area's width.";
        plain "y_coords" => y_coords: Coords =
            "How the y values are placed: as data along the y axis, or as fractions of the plot area's height.";
        plain "clip" => clip: bool =
            "Whether the artist is clipped to the plot area; when it is not, marks may extend beyond the plot area along a dimension in axes-fraction coordinates, but never along a dimension in data coordinates.";
        optional "base" => base: f64 =
            "The value of y, read in the coordinates of y, down to which the area under the line is filled, or absent for no base.";
        plain "fill" => fill: FillStyle =
            "The area between the line and the base; a visible fill needs a base, is invalid in three-dimensional axes and cannot be colourmapped, and an automatic fill takes the colour of the series.";
    }

    Contour {
        hidden "id" => id: () = "";
        optional "label" => label: Label =
            "The label drawn beside the artist in a legend; an artist whose label is hidden or absent is listed in no legend.";
        plain "visible" => visible: bool = "Whether the artist is drawn.";
        plain "grid" => grid: Grid = "The grid on which the field is sampled.";
        plain "z" => z: NodeId =
            "The field values, a two-dimensional array of shape [ny, nx].";
        optional "levels" => levels: Levels =
            "The field values at which isolines are drawn or between which bands are filled, or absent for the levels of the colour scale: the band edges of a discrete scale, and ten automatic levels otherwise.";
        plain "fill" => fill: FillStyle =
            "The bands between levels, each coloured by its level through the colour scale; a contour whose fill is hidden draws only its isolines.";
        plain "placement" => placement: ContourPlacement =
            "Where the contours are placed in three-dimensional axes.";
        plain "line" => line: LineStyle =
            "The isolines; a colourmapped colour takes the colour of each isoline's level through the colour scale.";
        optional "colour_scale" => colour_scale: NodeId =
            "The colour scale through which levels and bands are coloured; a contour whose fill is visible or whose isolines are colourmapped must name one.";
    }

    Quiver {
        hidden "id" => id: () = "";
        optional "label" => label: Label =
            "The label drawn beside the artist in a legend; an artist whose label is hidden or absent is listed in no legend.";
        plain "visible" => visible: bool = "Whether the artist is drawn.";
        plain "x" => x: NodeId = "The x coordinates of the arrow tails.";
        plain "y" => y: NodeId = "The y coordinates of the arrow tails.";
        optional "z" => z: NodeId =
            "The z coordinates of the arrow tails, allowed only in three-dimensional axes; when absent in three-dimensional axes the tails lie in the plane z = 0.";
        plain "u" => u: NodeId = "The x components of the vectors.";
        plain "v" => v: NodeId = "The y components of the vectors.";
        optional "w" => w: NodeId =
            "The z components of the vectors, allowed only in three-dimensional axes; when absent in three-dimensional axes the vectors lie in horizontal planes.";
        plain "scale" => scale: QuiverScale =
            "How vector lengths are scaled into arrow lengths.";
        plain "line" => line: LineStyle = "The line of the arrow shafts and heads.";
        plain "head_fraction" => head_fraction: f64 =
            "The length of each arrow head as a fraction of its arrow's length.";
    }

    Surface {
        hidden "id" => id: () = "";
        optional "label" => label: Label =
            "The label drawn beside the artist in a legend; an artist whose label is hidden or absent is listed in no legend.";
        plain "visible" => visible: bool = "Whether the artist is drawn.";
        plain "grid" => grid: Grid = "The grid on which the surface is sampled.";
        plain "z" => z: NodeId =
            "The field, a two-dimensional array of shape [ny, nx]: the height of every node in a three-dimensional axes, and the colour data of every node unless c is given.";
        optional "colour" => colour: NodeId =
            "The colour data of every node, with the same shape as the field; when absent the surface is coloured by its field.";
        plain "face" => face: FillStyle = "The faces.";
        plain "edge" => edge: LineStyle = "The edges of the faces.";
        optional "colour_scale" => colour_scale: NodeId =
            "The colour scale through which the colour data is mapped; a surface whose faces or edges are colourmapped must name one.";
        optional "face_alpha" => face_alpha: NodeId =
            "The alpha of the faces at every node, with the same shape as the field; a face takes the mean of its corners' alpha, which is clamped to [0, 1], and a non-finite alpha makes the face transparent. When absent the faces are uniformly opaque before their opacity applies.";
        optional "edge_alpha" => edge_alpha: NodeId =
            "The alpha of the face edges at every node, with the same shape as the field; the edges of a face take the mean of its corners' edge alpha. When absent the edges are uniformly opaque before their opacity applies.";
    }

    Image {
        hidden "id" => id: () = "";
        optional "label" => label: Label =
            "The label drawn beside the artist in a legend; an artist whose label is hidden or absent is listed in no legend.";
        plain "visible" => visible: bool = "Whether the artist is drawn.";
        plain "pixels" => pixels: NodeId =
            "The pixels, a three-dimensional array of shape [ny, nx, 3] or [ny, nx, 4] holding the red, green, blue and optionally alpha components of every pixel: floating-point components from 0 to 1, or 8-bit components from 0 to 255.";
        plain "placement" => placement: ImagePlacement = "Where the pixels lie in the axes.";
        plain "opacity" => opacity: f64 =
            "The opacity of the image, from 0 (transparent) to 1 (opaque), which multiplies the alpha of every pixel.";
    }

    ScalarImage {
        hidden "id" => id: () = "";
        optional "label" => label: Label =
            "The label drawn beside the artist in a legend; an artist whose label is hidden or absent is listed in no legend.";
        plain "visible" => visible: bool = "Whether the artist is drawn.";
        plain "values" => values: NodeId =
            "The numbers, a two-dimensional array of shape [ny, nx] of floating-point or 8-bit values, each mapped to a colour through the colour scale.";
        optional "colour_scale" => colour_scale: NodeId =
            "The colour scale through which the numbers are mapped; a scalar image must name one.";
        plain "placement" => placement: ImagePlacement = "Where the pixels lie in the axes.";
        optional "alpha" => alpha: NodeId =
            "The alpha of every pixel, with the same shape as the values: floating-point values from 0 to 1 or 8-bit values from 0 to 255, clamped to that range, a non-finite alpha making the pixel transparent. When absent the pixels are uniformly opaque before the opacity applies.";
        plain "opacity" => opacity: f64 =
            "The opacity of the image, from 0 (transparent) to 1 (opaque), which multiplies the alpha of every pixel.";
    }

    Bar {
        hidden "id" => id: () = "";
        optional "label" => label: Label =
            "The label drawn beside the artist in a legend; an artist whose label is hidden or absent is listed in no legend.";
        plain "visible" => visible: bool = "Whether the artist is drawn.";
        plain "orientation" => orientation: Orientation =
            "Whether the bars stand upright, with positions along x and values along y, or lie flat, with positions along y and values along x.";
        plain "positions" => positions: NodeId =
            "The position of each bar along the category axis, one value per bar: the category or value to which it belongs, before the offset is applied.";
        plain "values" => values: NodeId =
            "The length of each bar from its base along the value axis, one value per bar; a negative length extends the other way, and a value that is not finite draws no bar.";
        plain "base" => base: PerBar =
            "Where each bar starts along the value axis: one value for every bar, or one value per bar for floating bars and the parts of a stack.";
        plain "width" => width: BarWidth =
            "How wide each bar is along the category axis: a fraction of the pitch of the positions, one width for every bar, or one width per bar.";
        plain "offset" => offset: BarOffset =
            "How far the centre of each bar lies from its position along the category axis: a multiple of the width of the bar, or a distance in data units.";
        plain "face" => face: FillStyle =
            "The faces of the bars, whose colour is automatic for the next colour of the colour order, a fixed colour, or colourmapped, which gives each bar the colour of its value of the colour data through the colour scale.";
        optional "colour" => colour: NodeId =
            "The values that colour the bars through their colour scale, one per bar; when absent the bars take fixed colours.";
        optional "colour_scale" => colour_scale: NodeId =
            "The colour scale through which the colour data is mapped; bars with colour data must name one.";
        plain "edge" => edge: LineStyle =
            "The outline of every bar: an automatic colour is the colour of the series, and a colourmapped colour gives each outline the colour of its bar's value through the colour scale.";
        plain "margin" => margin: f64 =
            "The fraction of the span of the bars along the value axis that the automatic limits add beyond the ends of the bars, on each side where an end lies away from its base: a finite number from 0.";
        optional "binning" => binning: Binning =
            "How the histogram that the bars draw was binned from its samples, or absent for bars that were not made from samples.";
    }

    Stairs {
        hidden "id" => id: () = "";
        optional "label" => label: Label =
            "The label drawn beside the artist in a legend; an artist whose label is hidden or absent is listed in no legend.";
        plain "visible" => visible: bool = "Whether the artist is drawn.";
        plain "orientation" => orientation: Orientation =
            "Whether the steps lie along x, with values along y, or along y, with values along x.";
        plain "data" => data: StairsData =
            "The steps: values between edges, or values at samples.";
        optional "base" => base: f64 =
            "The value along the value axis to which the outline drops at both ends, or absent for an open outline.";
        plain "line" => line: LineStyle =
            "The outline, whose automatic colour is the next colour of the colour order.";
        plain "fill" => fill: FillStyle =
            "The area between the outline and the base; a visible fill needs a base.";
        optional "binning" => binning: Binning =
            "How the histogram that the stairs draw was binned from its samples, or absent for stairs that were not made from samples.";
    }

    Cells {
        hidden "id" => id: () = "";
        optional "label" => label: Label =
            "The label drawn beside the artist in a legend; an artist whose label is hidden or absent is listed in no legend.";
        plain "visible" => visible: bool = "Whether the artist is drawn.";
        plain "values" => values: NodeId =
            "The values, a two-dimensional array of shape [ny, nx] of floating-point or 8-bit values, one per cell, each mapped to a colour through the colour scale.";
        plain "columns" => columns: CellEdges =
            "The edges of the columns along x: unit edges, which centre column k at k, or nx + 1 edges given as data.";
        plain "rows" => rows: CellEdges =
            "The edges of the rows along y: unit edges, which centre row k at k, or ny + 1 edges given as data.";
        plain "gap" => gap: CellGap =
            "The fractions of the width and height of each cell left empty, measured on the page.";
        plain "face" => face: FillStyle =
            "The faces of the cells, each coloured by its value through the colour scale.";
        plain "edge" => edge: LineStyle =
            "The outline of every cell; an automatic or colourmapped colour gives each outline the colour of its cell.";
        optional "colour_scale" => colour_scale: NodeId =
            "The colour scale through which the values are mapped; cells must name one.";
        optional "alpha" => alpha: NodeId =
            "The alpha of every cell, with the same shape as the values: floating-point values from 0 to 1 or 8-bit values from 0 to 255. When absent the cells are uniformly opaque before the opacity of the face applies.";
        optional "binning" => binning: Binning2d =
            "How the two-dimensional histogram that the cells draw was binned from its samples, or absent for cells that were not made from samples.";
    }
}

ir_value! {
    Text as Text {
        plain "content" => content: String =
            "The source text. With the LaTeX interpreter, segments delimited by $…$ are typeset as mathematics and the remainder as plain text.";
        plain "interpreter" => interpreter: Interpreter = "How the source text is interpreted.";
    }

    FigureSize as FigureSize {
        plain "width_mm" => width_mm: f64 = "The width in millimetres.";
        plain "height_mm" => height_mm: f64 = "The height in millimetres.";
    }

    TileLayout as TileLayout {
        plain "rows" => rows: u32 = "The number of rows; at least one.";
        plain "cols" => cols: u32 = "The number of columns; at least one.";
        plain "row_weights" => row_weights: Vec<TrackSize> =
            "The sizes of the rows, from the top: a relative weight, or fitted to the panels in the row; a row without a size has a weight of one.";
        plain "col_weights" => col_weights: Vec<TrackSize> =
            "The sizes of the columns, from the left: a relative weight, or fitted to the panels in the column; a column without a size has a weight of one.";
    }

    Colour as Colour {
        plain "r" => r: f32 = "The red component, from 0 to 1.";
        plain "g" => g: f32 = "The green component, from 0 to 1.";
        plain "b" => b: f32 = "The blue component, from 0 to 1.";
        plain "a" => a: f32 = "The opacity, from 0 (transparent) to 1 (opaque).";
    }

    Cell as Cell {
        plain "row" => row: u32 = "The zero-based index of the top row occupied.";
        plain "col" => col: u32 = "The zero-based index of the leftmost column occupied.";
        plain "row_span" => row_span: u32 = "The number of rows occupied; at least one.";
        plain "col_span" => col_span: u32 = "The number of columns occupied; at least one.";
    }

    PolarView as PolarView {
        plain "angle_units" => angle_units: AngleUnits = "The data units of the angle carried by x.";
        plain "zero_deg" => zero_deg: f64 =
            "The direction on the page in which angle 0 points, in degrees anticlockwise from east in polar axes, or from the +X edge of the box in cylindrical axes; any finite number.";
        plain "hole" => hole: f64 =
            "The fraction of the rim radius left empty at the centre, at least 0 and less than 1. The lower radial limit lies on the edge of the hole.";
        optional "radial_axis_angle" => radial_axis_angle: f64 =
            "The angle, in the data units of x, of the spoke along which the radial tick labels are drawn; when absent, they are drawn halfway between the first two angular ticks.";
    }

    SphericalView as SphericalView {
        plain "angle_units" => angle_units: AngleUnits =
            "The data units of the azimuth carried by x and of the polar angle carried by y.";
        plain "polar_angle" => polar_angle: PolarAngle =
            "Whether the polar angle is measured up from the X–Y plane or down from +Z.";
    }

    View3d as View3d {
        plain "azimuth_deg" => azimuth_deg: f64 =
            "The rotation about the vertical axis in degrees, measured anticlockwise from the negative y axis when viewed from above.";
        plain "elevation_deg" => elevation_deg: f64 =
            "The angle of the view direction above the x-y plane in degrees, from -90 to 90.";
        plain "zoom" => zoom: f64 =
            "The magnification of the projected box, where 1 fits the box to the plot area.";
        plain "pan_x" => pan_x: f64 =
            "The horizontal offset of the projected box as a fraction of the plot area's width, increasing to the right.";
        plain "pan_y" => pan_y: f64 =
            "The vertical offset of the projected box as a fraction of the plot area's height, increasing downwards.";
    }

    Axis as Axis {
        plain "visible" => visible: bool =
            "Whether the axis is drawn; a hidden axis draws no line, tick marks, tick labels or label and reserves no space for them, while its grid lines still follow their own visibility.";
        plain "side" => side: AxisSide =
            "The side of the plot on which the axis draws its line, tick marks, tick labels and label: low (left or bottom), centre (through the middle) or high (right or top); honoured by Cartesian axes and by the z axis of cylindrical axes.";
        plain "scale" => scale: Scale =
            "The mapping from data values to positions along the axis.";
        plain "limits" => limits: Limits = "The range of data values shown along the axis.";
        plain "reverse" => reverse: bool =
            "Whether the axis runs from its upper limit to its lower limit: from left to right for a horizontal axis, and from bottom to top for a vertical axis.";
        plain "ticks" => ticks: Ticks = "Where the major ticks of the axis are placed.";
        plain "line" => line: AxisLine =
            "The line of the axis: in two-dimensional Cartesian axes the edges of the plot box along the axis and its line through the middle of the plot, and in three-dimensional axes the line of an axis drawn through the middle.";
        plain "tick_marks" => tick_marks: TickMarks =
            "The marks drawn at the major ticks of the axis.";
        plain "tick_labels" => tick_labels: TickLabels =
            "The labels written at the major ticks of the axis.";
        plain "grid" => grid: GridLines =
            "The grid lines drawn across the plot at the major ticks of the axis.";
        optional "label" => label: Label = "The label of the axis, or absent for no label.";
    }

    Title as Title {
        plain "visible" => visible: bool =
            "Whether the title is drawn; a hidden title keeps its text and its alignment and reserves no space.";
        plain "text" => text: Text = "What the title says.";
        plain "align" => align: TitleAlign =
            "How the title is aligned with what it heads: centred on it, or with its left or right edge on the left or right edge of it.";
    }

    Label as Label {
        plain "visible" => visible: bool =
            "Whether the label is drawn; a hidden label keeps its text and reserves no space, and an artist whose label is hidden is listed in no legend.";
        plain "text" => text: Text = "What the label says.";
    }

    AxisLine as AxisLine {
        plain "visible" => visible: bool =
            "Whether the line of the axis is drawn; an axis that draws no line of its own, such as those of polar axes, ignores it.";
    }

    TickMarks as TickMarks {
        plain "visible" => visible: bool =
            "Whether the tick marks are drawn; an axis that draws no tick marks, such as those of polar axes, ignores it.";
    }

    TickLabels as TickLabels {
        plain "visible" => visible: bool =
            "Whether the tick labels are drawn; hidden labels keep their text and reserve no space.";
        plain "text" => text: TickLabelText = "What the tick labels say.";
        plain "angle_deg" => angle_deg: f64 =
            "The angle of every tick label in degrees anticlockwise from horizontal, about the end of the label nearest its tick; ignored by three-dimensional axes and by colourbars.";
    }

    GridLines as GridLines {
        plain "visible" => visible: bool = "Whether the grid lines are drawn.";
    }

    Frame as Frame {
        plain "visible" => visible: bool = "Whether the frame is drawn.";
    }

    InsideLegend as InsideLegend {
        plain "visible" => visible: bool =
            "Whether the legend is drawn; a hidden legend keeps its properties and its entries.";
        plain "location" => location: LegendLocation =
            "Where the legend is placed inside the plot area.";
        plain "frame" => frame: Frame =
            "The frame of the legend: its background and outline.";
        plain "layout" => layout: LegendEntryLayout = "How the entries are arranged in columns.";
        hidden "entries" => entries: () = "";
    }

    PanelColourbar as PanelColourbar {
        plain "colour_scale" => colour_scale: NodeId = "The colour scale that the colourbar shows.";
        plain "orientation" => orientation: ColourbarOrientation =
            "Whether the bar stands upright, with low values at the bottom, or lies flat, with low values at the left.";
        optional "length" => length: f64 =
            "The length of the bar, with any keys it shows, as a fraction of the span of the plot boxes beside it, placed along the span by the panel's location; greater than 0 and at most 1. Absent means the whole span for an upright bar and half of it for a flat one.";
        plain "title_placement" => title_placement: ColourbarTitlePlacement =
            "Where the title of the scale is drawn: along the bar beyond its tick labels, or as a heading above it.";
    }

    InsideColourbar as InsideColourbar {
        plain "visible" => visible: bool =
            "Whether the colourbar is drawn; a hidden colourbar keeps its properties.";
        plain "colour_scale" => colour_scale: NodeId = "The colour scale that the colourbar shows.";
        plain "side" => side: InsideColourbarSide =
            "The edge of the plot area along which the bar lies, which also sets whether it lies flat or stands upright.";
        plain "length" => length: f64 =
            "The length of the bar, with any keys it shows, as a fraction of the edge it lies along, centred on it; greater than 0 and at most 1.";
        plain "title_placement" => title_placement: ColourbarTitlePlacement =
            "Where the title of the scale is drawn: along the bar beyond its tick labels, or as a heading on the side of the bar away from them.";
    }

    PanelLegend as PanelLegend {
        plain "frame" => frame: Frame =
            "The frame of the legend: a border that outlines the area of the panel, drawn as the frame of an axes is drawn.";
        plain "layout" => layout: LegendEntryLayout = "How the entries are arranged in columns.";
        hidden "entries" => entries: () = "";
    }

    LegendEntryLayout as LegendEntryLayout {
        plain "columns" => columns: LegendEntryColumns = "The number of columns.";
        plain "order" => order: LegendEntryOrder =
            "The order in which the entries fill the columns.";
    }

    LineStyle as LineStyle {
        plain "visible" => visible: bool = "Whether the line is drawn.";
        plain "colour" => colour: ColourSpec = "The colour of the line.";
        plain "width_pt" => width_pt: f64 = "The width of the line in points.";
        plain "dash" => dash: DashStyle = "The dash pattern of the line.";
        plain "opacity" => opacity: f64 =
            "The opacity of the line, from 0 (transparent) to 1 (opaque), which multiplies the alpha of its colour.";
    }

    FillStyle as FillStyle {
        plain "visible" => visible: bool = "Whether the fill is drawn.";
        plain "colour" => colour: ColourSpec = "The colour of the fill.";
        plain "opacity" => opacity: f64 =
            "The opacity of the fill, from 0 (transparent) to 1 (opaque), which multiplies the alpha of its colour.";
    }

    MarkerStyle as MarkerStyle {
        plain "visible" => visible: bool = "Whether the markers are drawn.";
        plain "shape" => shape: MarkerShape = "The shape of the markers.";
        plain "size_pt" => size_pt: f64 =
            "The size of the markers in points, measured as the width of a marker.";
        plain "face" => face: FillStyle =
            "The interior of the markers; markers whose face and edge are both hidden draw nothing.";
        plain "edge" => edge: LineStyle =
            "The outline of the markers, which is drawn solid at its own width, whatever its dash pattern.";
    }

    ImagePlacement as ImagePlacement {
        plain "plane" => plane: ImagePlane =
            "The plane of the axes in which the image lies, with its offset along the third axis.";
        optional "columns" => columns: PixelRange =
            "The coordinates of the centres of the first and last columns along the first axis of the plane, or absent for centres at 0 to nx − 1.";
        optional "rows" => rows: PixelRange =
            "The coordinates of the centres of the first and last rows along the second axis of the plane, or absent for centres at 0 to ny − 1.";
    }

    ColourScaleOutOfRange as ColourScaleOutOfRange {
        plain "policy" => policy: OutOfRange = "What is drawn for a value of the category.";
        plain "key" => key: Key =
            "The key of the category: a square with a label, which a colourbar that shows the scale draws separate from the bar.";
    }

    Key as Key {
        plain "visible" => visible: bool =
            "Whether the key is drawn; a hidden key keeps its label.";
        optional "label" => label: Text =
            "The label of the key square, or absent for the standard label.";
    }

    ContinuousColourScale as ContinuousColourScale {
        plain "colourmap" => colourmap: Colourmap = "The palette that the scale interpolates.";
        plain "limits" => limits: Limits =
            "The values mapped to the first and last colours of the colourmap; automatic limits are the range of the values that every artist maps through the scale.";
        plain "norm" => norm: ColourScaleNorm =
            "Whether values are interpolated in linear or logarithmic space.";
        plain "below" => below: ColourScaleOutOfRange =
            "What is drawn for a value below the lower limit, or not positive under a logarithmic norm.";
        plain "above" => above: ColourScaleOutOfRange =
            "What is drawn for a value above the upper limit.";
        plain "ticks" => ticks: Ticks =
            "Where the ticks of a colourbar that shows the scale are placed.";
        plain "tick_labels" => tick_labels: TickLabels =
            "The labels written at the ticks of a colourbar that shows the scale.";
    }

    DiscreteColourScale as DiscreteColourScale {
        plain "colourmap" => colourmap: Colourmap =
            "The palette from which the bands take their colours.";
        plain "levels" => levels: ColourScaleLevels = "The edges of the bands.";
        plain "norm" => norm: ColourScaleNorm =
            "Whether band edges are chosen, and the colourmap sampled, in linear or logarithmic space.";
        plain "below" => below: ColourScaleOutOfRange =
            "What is drawn for a value below the first edge, or not positive under a logarithmic norm.";
        plain "above" => above: ColourScaleOutOfRange =
            "What is drawn for a value above the last edge.";
        plain "ticks" => ticks: Ticks =
            "Where the ticks of a colourbar that shows the scale are placed; automatic ticks are one per band edge.";
        plain "tick_labels" => tick_labels: TickLabels =
            "The labels written at the ticks of a colourbar that shows the scale.";
    }

    IndexedColourScale as IndexedColourScale {
        entries "colours" => colours: Colour =
            "The colour of one entry of the palette, which a whole number equal to its index takes.";
        plain "outside" => outside: ColourScaleOutOfRange =
            "What is drawn for a value that names no entry.";
        plain "ticks" => ticks: Ticks =
            "Where the ticks of a colourbar that shows the scale are placed, at the centres of the entries.";
        plain "tick_labels" => tick_labels: TickLabels =
            "The labels written at the ticks of a colourbar that shows the scale.";
    }

    CategoricalColourScale as CategoricalColourScale {
        entries "categories" => categories: ColourCategory = "One category of the scale.";
        plain "outside" => outside: ColourScaleOutOfRange =
            "What is drawn for a value that names no category.";
    }

    Binning as Binning {
        plain "bins" => bins: Bins =
            "How the bins were specified: a number of bins, a bin width, the bin edges, or a named rule.";
        plain "edges" => edges: NodeId =
            "The data array of the bin edges that the specification resolved to, one more than the bins.";
        optional "range" => range: [f64; 2] =
            "The range of sample values that was binned, as its low and high ends, or absent when the range of the samples was used.";
        plain "normalisation" => normalisation: HistNorm =
            "How the counts of the bins were normalised into the values drawn.";
        plain "total" => total: f64 = "The number of samples counted into the bins.";
        plain "excluded_non_finite" => excluded_non_finite: u64 =
            "The number of samples left out because they were not finite.";
        plain "excluded_out_of_range" => excluded_out_of_range: u64 =
            "The number of samples left out because they lay outside the range.";
    }

    Binning2d as Binning2d {
        plain "x_bins" => x_bins: Bins = "How the bins along x were specified.";
        plain "y_bins" => y_bins: Bins = "How the bins along y were specified.";
        plain "x_edges" => x_edges: NodeId =
            "The data array of the bin edges along x that the specification resolved to, one more than the columns.";
        plain "y_edges" => y_edges: NodeId =
            "The data array of the bin edges along y that the specification resolved to, one more than the rows.";
        optional "x_range" => x_range: [f64; 2] =
            "The range of sample values along x that was binned, or absent for the range of the samples.";
        optional "y_range" => y_range: [f64; 2] =
            "The range of sample values along y that was binned, or absent for the range of the samples.";
        plain "normalisation" => normalisation: HistNorm =
            "How the counts of the bins were normalised into the values drawn.";
        optional "min_count" => min_count: f64 =
            "The count below which a bin was left empty, or absent when every bin was drawn.";
        plain "total" => total: f64 = "The number of samples counted into the bins.";
        plain "excluded_non_finite" => excluded_non_finite: u64 =
            "The number of samples left out because they were not finite.";
        plain "excluded_out_of_range" => excluded_out_of_range: u64 =
            "The number of samples left out because they lay outside the ranges.";
    }

    CellGap as CellGap {
        plain "x" => x: f64 =
            "The fraction of the width of each cell left empty, from 0 up to, but not including, 1.";
        plain "y" => y: f64 =
            "The fraction of the height of each cell left empty, from 0 up to, but not including, 1.";
    }

    PixelRange as PixelRange {
        plain "first" => first: f64 = "The coordinate of the centre of the first pixel.";
        plain "last" => last: f64 =
            "The coordinate of the centre of the last pixel; a last centre before the first mirrors the image.";
    }
}

ir_tagged! {
    PerBar as PerBar {
        Constant {
            plain "constant" => 0: f64 = "The value for every bar.";
        }
        Data {
            plain "data" => 0: NodeId = "The value of each bar, one per bar.";
        }
    }

    BarWidth as BarWidth {
        Pitch {
            plain "pitch" => 0: f64 =
                "The width of every bar as a fraction of the pitch of the positions; finite and positive.";
        }
        Constant {
            plain "constant" => 0: f64 =
                "The width of every bar, in data units; finite and positive.";
        }
        Data {
            plain "data" => 0: NodeId =
                "The width of each bar, in data units, one per bar; each finite and positive.";
        }
    }

    BarOffset as BarOffset {
        Widths {
            plain "widths" => 0: f64 =
                "The offset of every bar as a multiple of its own width; finite.";
        }
        Absolute {
            plain "absolute" => 0: f64 = "The offset of every bar, in data units; finite.";
        }
    }

    Bins as Bins {
        Count {
            plain "count" => 0: u32 = "The number of bins of equal width; at least 1.";
        }
        Width {
            plain "width" => 0: f64 = "The width of every bin; finite and positive.";
        }
        Edges {
            plain "edges" => 0: Vec<f64> =
                "The edges of the bins: at least two, finite and strictly increasing.";
        }
        Rule {
            plain "rule" => 0: BinRule = "The rule that chose the number of bins.";
        }
    }

    StairsData as StairsData {
        Edges {
            plain "edges" => edges: NodeId =
                "The edges of the steps along the category axis, one more than the values; finite and strictly monotonic.";
            plain "values" => values: NodeId = "The value of each step.";
        }
        Samples {
            plain "positions" => positions: NodeId =
                "The positions of the samples along the category axis, one per value; finite and strictly monotonic.";
            plain "values" => values: NodeId = "The value at each sample.";
            plain "step" => step: StepAt =
                "Where each step occurs: at the earlier sample, at the later sample, or midway between them.";
        }
    }

    CellEdges as CellEdges {
        Unit {}
        Edges {
            plain "edges" => 0: NodeId =
                "The edges, one more than the cells; finite and strictly monotonic.";
        }
    }

    Projection as Projection {
        TwoD {}
        ThreeD {
            plain "view3d" => view3d: View3d = "The camera view.";
        }
        Polar {
            plain "polar" => polar: PolarView =
                "How angles are measured and where the sector and the hole lie on the page.";
        }
        Cylindrical {
            plain "view3d" => view3d: View3d = "The camera view.";
            plain "polar" => polar: PolarView =
                "How angles are measured and where angle 0 points.";
        }
        Spherical {
            plain "view3d" => view3d: View3d = "The camera view.";
            plain "spherical" => spherical: SphericalView = "How the two angles are measured.";
        }
    }

    AngleUnits as AngleUnits {
        Degrees {}
        Radians {}
        PerTurn {
            plain "per_turn" => 0: f64 = "The number of units in one turn; finite and positive.";
        }
    }

    Legend as Legend {
        Inside {
            plain "inside" => 0: InsideLegend =
                "The legend drawn inside the plot area of the axes.";
        }
        Panel {
            plain "panel" => 0: NodeId =
                "The panel of the figure, holding a legend, in which the entries are listed.";
        }
    }

    PanelContent as PanelContent {
        Legend {
            plain "legend" => 0: PanelLegend =
                "A legend, which lists the entries of every axes whose legend names the panel.";
        }
        Colourbar {
            plain "colourbar" => 0: PanelColourbar =
                "A colourbar, which shows a colour scale along the cells of the panel.";
        }
    }

    LegendEntryColumns as LegendEntryColumns {
        Auto {}
        Count {
            plain "count" => 0: u32 = "The number of columns; at least one.";
        }
    }

    Limits as Limits {
        Auto {}
        Manual {
            plain "min" => min: f64 = "The lower bound of the range.";
            plain "max" => max: f64 = "The upper bound of the range.";
        }
    }

    Aspect as Aspect {
        Auto {}
        Equal {}
        Ratio {
            plain "y" => y: f64 =
                "How many times as long one data unit of y is drawn as one data unit of x; finite and positive.";
            plain "z" => z: f64 =
                "How many times as long one data unit of z is drawn as one data unit of x, in three-dimensional axes; finite and positive.";
        }
    }

    Ticks as Ticks {
        Auto {}
        Step {
            plain "step" => step: f64 =
                "The distance between neighbouring ticks, in data units; finite and positive.";
            plain "origin" => origin: f64 =
                "A value at which a tick is placed if it lies within the limits; finite.";
        }
        Values {
            plain "values" => 0: Vec<f64> =
                "The tick values; each is finite, and positive on a logarithmic axis.";
        }
    }

    TickLabelText as TickLabelText {
        Auto {}
        Custom {
            plain "labels" => labels: Vec<Text> =
                "One label for each explicit tick value, in the order of the values.";
        }
    }

    ColourSpec as ColourSpec {
        Auto {}
        Rgba {
            plain "colour" => colour: Colour = "The colour to use.";
        }
        Colourmapped {}
    }

    Grid as Grid {
        Rectilinear {
            plain "x" => x: NodeId = "The x coordinates of the grid.";
            plain "y" => y: NodeId = "The y coordinates of the grid.";
        }
        Curvilinear {
            plain "x" => x: NodeId = "The x coordinates of the grid.";
            plain "y" => y: NodeId = "The y coordinates of the grid.";
        }
    }

    Levels as Levels {
        Auto {
            plain "count" => count: u32 = "The approximate number of levels.";
        }
        Explicit {
            plain "values" => values: Vec<f64> = "The levels, in ascending order.";
        }
    }

    ContourPlacement as ContourPlacement {
        Plane {
            optional "z" => z: f64 =
                "The height of the plane in three-dimensional axes, or absent for the bottom of the z axis; ignored by two-dimensional axes.";
        }
        AtLevel {}
    }

    QuiverScale as QuiverScale {
        Auto {}
        Factor {
            plain "value" => value: f64 = "The multiplier applied to the automatic scale.";
        }
        Off {}
    }

    ImagePlane as ImagePlane {
        Xy {
            optional "z" => z: f64 =
                "The height of the plane in three-dimensional axes, or absent for the bottom of the z axis; ignored by two-dimensional axes.";
        }
        Xz {
            optional "y" => y: f64 =
                "The y coordinate of the plane, or absent for the low end of the y axis.";
        }
        Yz {
            optional "x" => x: f64 =
                "The x coordinate of the plane, or absent for the low end of the x axis.";
        }
    }

    OutOfRange as OutOfRange {
        Strict {}
        Transparent {}
        Clamp {}
        Rgba {
            plain "colour" => colour: Colour = "The colour in which the values are drawn.";
        }
    }

    ColourScaleKind as ColourScaleKind {
        Continuous {
            plain "continuous" => 0: ContinuousColourScale =
                "A colourmap interpolated between limits, drawn as a smooth bar.";
        }
        Discrete {
            plain "discrete" => 0: DiscreteColourScale =
                "Bands between edges, each in one colour of a colourmap, drawn as a bar of bands.";
        }
        Indexed {
            plain "indexed" => 0: IndexedColourScale =
                "A palette of which a whole number i takes entry i, drawn as a bar of adjoining blocks.";
        }
        Categorical {
            plain "categorical" => 0: CategoricalColourScale =
                "Labelled categories of which a whole number i takes category i, drawn as separate outlined squares.";
        }
    }

    Colourmap as Colourmap {
        Named {
            plain "name" => name: ColourmapName = "The name of the bundled colourmap.";
            plain "reverse" => reverse: bool =
                "Whether the colourmap runs from its last colour to its first.";
        }
        Listed {
            entries "colours" => colours: Colour =
                "One colour of the listed colourmap, which the scale interpolates or samples in order.";
        }
    }

    ColourScaleLevels as ColourScaleLevels {
        Auto {
            plain "count" => count: u32 = "The approximate number of bands; at least one.";
            plain "limits" => limits: Limits =
                "The range that the edges span, from the first edge to the last.";
        }
        Explicit {
            plain "values" => values: Vec<f64> =
                "The edges: at least two, finite, strictly increasing, and positive under a logarithmic norm.";
        }
    }
}

// ---------------------------------------------------------------------------------
// The registry of a kind of node
// ---------------------------------------------------------------------------------

/// Returns every settable property of a kind of node, in declaration order, without the
/// paths that several variants of a tagged value share more than once, and without the
/// paths of entries of lists, which depend on the node rather than on its kind.
pub(crate) fn node_properties(kind: NodeKind) -> Vec<Property> {
    let mut properties = described(kind);
    properties.retain(|property| !is_template(&property.path));
    properties
}

/// Returns the paths of the entries of the lists of a kind of node, and of the properties
/// below each entry, with [`ENTRY`] in place of the index, in declaration order.
pub(crate) fn entry_templates(kind: NodeKind) -> Vec<Property> {
    let mut properties = described(kind);
    properties.retain(|property| is_template(&property.path));
    properties
}

/// Returns everything the declarations describe for a kind of node, each path once.
fn described(kind: NodeKind) -> Vec<Property> {
    let mut properties = Vec::new();
    describe(kind, &mut properties);
    let mut seen = std::collections::BTreeSet::new();
    properties.retain(|property| seen.insert(property.path.clone()));
    properties
}

/// Returns whether a described path stands for the entries of a list.
fn is_template(path: &PropertyPath) -> bool {
    path.segments().iter().any(|segment| segment == ENTRY)
}

/// Returns whether `path` names an entry, or a property below one, that `template`
/// describes: the paths have the same segments except that each [`ENTRY`] of the template
/// is an index in canonical decimal form in the path.
pub(crate) fn matches_template(template: &PropertyPath, path: &PropertyPath) -> bool {
    let (t, p) = (template.segments(), path.segments());
    t.len() == p.len()
        && t.iter().zip(p).all(|(t, p)| {
            if t == ENTRY {
                entry_index(p).is_some()
            } else {
                t == p
            }
        })
}
