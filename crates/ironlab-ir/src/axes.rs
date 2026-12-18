//! Axes, their coordinate axes and projection.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::artist::Artist;
use crate::flat;
use crate::ids::NodeId;
use crate::layout::Cell;
use crate::legend::Legend;
use crate::panel::ColourbarTitlePlacement;
use crate::style::{is_shown, shown};
use crate::text::Text;

/// A plotting region placed in one or more cells of the figure's tile layout.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Axes {
    /// The node identifier of the axes, unique within the figure.
    pub id: NodeId,
    /// The cells of the figure's tile layout that the axes occupies.
    pub cell: Cell,
    /// Whether the axes is two- or three-dimensional, with its 3D view.
    pub projection: Projection,
    /// The title drawn above the axes.
    pub title: Option<Text>,
    /// How the title is aligned with the plot area: centred over it, or with its left or
    /// right edge on the left or right edge of the plot area.
    pub title_align: TitleAlign,
    /// The horizontal axis in 2D, or the first horizontal axis in 3D.
    pub x: Axis,
    /// The vertical axis in 2D, or the second horizontal axis in 3D.
    pub y: Axis,
    /// The vertical axis in 3D; ignored by 2D axes.
    pub z: Axis,
    /// The ratios of the length of one data unit of y, and of z, to the length of one data
    /// unit of x.
    pub aspect: Aspect,
    /// How a fixed aspect is kept: by shaping the plot area or the box, or by widening
    /// limits. Ignored when the aspect is `Auto`.
    pub aspect_adjust: AspectAdjust,
    /// The colourbar drawn inside the plot area along one of its edges, or `null` when the
    /// axes shows none.
    pub colourbar: Option<InsideColourbar>,
    /// Whether the full outline of the plot box is drawn, rather than only the
    /// edges that carry tick labels: all twelve edges of a three-dimensional box,
    /// rather than the three that carry its ticks, and the top and wall of a
    /// cylindrical axes, rather than only its floor.
    #[serde(rename = "box")]
    pub box_: bool,
    /// The legend, or `null` when no legend is shown.
    pub legend: Option<Legend>,
    /// The artists drawn in this axes, in drawing order.
    pub artists: Vec<Artist>,
}

impl Default for Axes {
    fn default() -> Self {
        Self {
            id: NodeId::default(),
            cell: Cell::default(),
            projection: Projection::TwoD,
            title: None,
            title_align: TitleAlign::Centre,
            x: Axis::default(),
            y: Axis::default(),
            z: Axis::default(),
            aspect: Aspect::Auto,
            aspect_adjust: AspectAdjust::Box,
            colourbar: None,
            box_: true,
            legend: None,
            artists: Vec::new(),
        }
    }
}

/// A colourbar drawn inside the plot area of an axes, along one of its edges, over the
/// artists. It takes no margin: the plot area keeps its size whether or not the bar is shown.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct InsideColourbar {
    /// The colour scale that the bar shows.
    pub colour_scale: NodeId,
    /// The edge of the plot area along which the bar lies, which also sets its orientation:
    /// horizontal along the south and north edges, vertical along the east and west edges.
    pub side: InsideColourbarSide,
    /// The length of the bar, together with any keys it shows, as a fraction of the edge it
    /// lies along, centred on it: a finite number greater than 0 and at most 1.
    pub length: f64,
    /// Where the title of the scale is drawn beside the bar, within the box behind it.
    pub title_placement: ColourbarTitlePlacement,
}

impl Default for InsideColourbar {
    /// A bar along the south edge, four fifths of its length, naming the identifier 0.
    fn default() -> Self {
        Self {
            colour_scale: NodeId::default(),
            side: InsideColourbarSide::South,
            length: 0.8,
            title_placement: ColourbarTitlePlacement::Along,
        }
    }
}

/// The edge of the plot area along which an inside colourbar lies. Its tick labels face the
/// interior of the plot area.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum InsideColourbarSide {
    /// Along the bottom edge, horizontal.
    #[default]
    South,
    /// Along the top edge, horizontal.
    North,
    /// Along the right edge, vertical.
    East,
    /// Along the left edge, vertical.
    West,
}

/// The ratios of the drawn length of one data unit of y, and of z, to that of one data unit
/// of x, as MATLAB's `daspect` gives them.
///
/// On a logarithmic axis the data unit is one decade, so `Equal` on log–log axes draws a
/// decade of x and a decade of y at the same length. A 2D axes uses the ratio of y alone.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Aspect {
    /// The plot area, or the box of a 3D axes, keeps its own shape and the limits are those
    /// of the data, whatever the ratio of their lengths.
    #[default]
    Auto,
    /// One data unit is drawn at the same length along every axis, which is
    /// `Ratio { y: 1.0, z: 1.0 }`.
    Equal,
    /// One data unit of y is drawn `y` times as long as one data unit of x, and one data
    /// unit of z `z` times as long. Both are finite and positive; `z` is ignored by a 2D
    /// axes but validated all the same.
    Ratio {
        /// How many times as long a unit of y is drawn as a unit of x.
        y: f64,
        /// How many times as long a unit of z is drawn as a unit of x, in a 3D axes.
        z: f64,
    },
}

impl Aspect {
    /// Returns the ratio `y` of a unit of y to a unit of x, with a ratio of 1 for z, which is
    /// how a 2D axes is given a fixed ratio.
    #[must_use]
    pub fn ratio(y: f64) -> Self {
        Aspect::Ratio { y, z: 1.0 }
    }

    /// Returns the ratios of the length of a unit of y, and of z, to that of a unit of x, or
    /// `None` when the aspect is automatic.
    #[must_use]
    pub fn ratios(self) -> Option<[f64; 2]> {
        match self {
            Aspect::Auto => None,
            Aspect::Equal => Some([1.0, 1.0]),
            Aspect::Ratio { y, z } => Some([y, z]),
        }
    }
}

/// How an axes keeps a fixed [`Aspect`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum AspectAdjust {
    /// The limits are kept as they are, manual or automatic. A 2D axes shrinks its plot area
    /// along one dimension, centred in the space the layout gives it; a 3D axes gives the
    /// sides of its box the lengths of the scaled ranges of its axes.
    #[default]
    Box,
    /// The plot area of a 2D axes, and the cube of a 3D axes, keep their shape, and the
    /// limits of the axes that are too short for it are widened symmetrically about their
    /// centres. Manual limits are the least range shown.
    Limits,
}

/// How a title is aligned with what it heads: the title of an axes with its plot area, and
/// the title of a panel with the panel's content.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum TitleAlign {
    /// The title is centred over the plot area or the content.
    #[default]
    Centre,
    /// The left edge of the title is on the left edge of the plot area or the content.
    Left,
    /// The right edge of the title is on the right edge of the plot area or the content.
    Right,
}

/// The projection of an axes.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Projection {
    /// A two-dimensional Cartesian axes.
    #[default]
    TwoD,
    /// A three-dimensional Cartesian axes viewed through an orthographic camera.
    ThreeD {
        /// The camera view.
        view3d: View3d,
    },
    /// A two-dimensional polar axes, in which x is the angle and y the radius.
    Polar {
        /// How angles are measured and where the sector and the hole lie on the page.
        polar: PolarView,
    },
    /// A three-dimensional cylindrical axes viewed through an orthographic camera, in which
    /// x is the angle, y the radius and z the height along the central axis.
    Cylindrical {
        /// The camera view.
        view3d: View3d,
        /// How angles are measured and where angle 0 points.
        polar: PolarView,
    },
    /// A three-dimensional spherical axes viewed through an orthographic camera, in which x
    /// is the azimuth, y the polar angle and z the radius.
    Spherical {
        /// The camera view.
        view3d: View3d,
        /// How the two angles are measured.
        spherical: SphericalView,
    },
}

impl Projection {
    /// Returns whether the projection is three-dimensional: Cartesian, cylindrical or
    /// spherical axes viewed through a camera.
    #[must_use]
    pub fn is_3d(&self) -> bool {
        matches!(
            self,
            Projection::ThreeD { .. }
                | Projection::Cylindrical { .. }
                | Projection::Spherical { .. }
        )
    }

    /// Returns whether the angle and radius place the data: polar, cylindrical and
    /// spherical axes.
    #[must_use]
    pub fn is_angular(&self) -> bool {
        matches!(
            self,
            Projection::Polar { .. }
                | Projection::Cylindrical { .. }
                | Projection::Spherical { .. }
        )
    }

    /// Returns the camera view of a three-dimensional projection, or `None` for a
    /// two-dimensional one.
    #[must_use]
    pub fn view3d(&self) -> Option<View3d> {
        match *self {
            Projection::ThreeD { view3d }
            | Projection::Cylindrical { view3d, .. }
            | Projection::Spherical { view3d, .. } => Some(view3d),
            Projection::TwoD | Projection::Polar { .. } => None,
        }
    }

    /// Returns a mutable reference to the camera view of a three-dimensional projection, or
    /// `None` for a two-dimensional one.
    pub fn view3d_mut(&mut self) -> Option<&mut View3d> {
        match self {
            Projection::ThreeD { view3d }
            | Projection::Cylindrical { view3d, .. }
            | Projection::Spherical { view3d, .. } => Some(view3d),
            Projection::TwoD | Projection::Polar { .. } => None,
        }
    }

    /// Returns the polar view of a polar or cylindrical projection, or `None` otherwise.
    #[must_use]
    pub fn polar(&self) -> Option<PolarView> {
        match *self {
            Projection::Polar { polar } | Projection::Cylindrical { polar, .. } => Some(polar),
            _ => None,
        }
    }

    /// Returns the units of the angles of an angular projection, or `None` for a Cartesian
    /// one.
    #[must_use]
    pub fn angle_units(&self) -> Option<AngleUnits> {
        match *self {
            Projection::Polar { polar } | Projection::Cylindrical { polar, .. } => {
                Some(polar.angle_units)
            }
            Projection::Spherical { spherical, .. } => Some(spherical.angle_units),
            Projection::TwoD | Projection::ThreeD { .. } => None,
        }
    }
}

/// How the angles of a polar or cylindrical axes are measured, and where its sector and
/// hole lie on the page.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct PolarView {
    /// The data units of the angle carried by x.
    pub angle_units: AngleUnits,
    /// The direction on the page in which angle 0 points, in degrees anticlockwise from
    /// east in polar axes, or from the +X edge of the box in cylindrical axes; any finite
    /// number.
    pub zero_deg: f64,
    /// The fraction of the rim radius left empty at the centre, at least 0 and less than 1.
    /// The lower radial limit lies on the edge of the hole.
    pub hole: f64,
    /// The angle, in the data units of x, of the spoke along which the radial tick labels
    /// are drawn, or `null` to draw them halfway between the first two angular ticks.
    pub radial_axis_angle: Option<f64>,
}

impl Default for PolarView {
    /// Angles in degrees, with angle 0 pointing east, no hole and automatically placed
    /// radial tick labels.
    fn default() -> Self {
        Self {
            angle_units: AngleUnits::Degrees,
            zero_deg: 0.0,
            hole: 0.0,
            radial_axis_angle: None,
        }
    }
}

/// How the two angles of a spherical axes are measured.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct SphericalView {
    /// The data units of the azimuth carried by x and of the polar angle carried by y.
    pub angle_units: AngleUnits,
    /// Whether the polar angle is measured up from the X–Y plane or down from +Z.
    pub polar_angle: PolarAngle,
}

/// The data units of an angle.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum AngleUnits {
    /// 360 to a turn; tick labels carry a degree sign.
    #[default]
    Degrees,
    /// 2π to a turn; tick labels are written as multiples of π.
    Radians,
    /// The given number to a turn, which is finite and positive: for example the number of
    /// categories of a radar chart, 24 hours or 12 months.
    #[serde(with = "flat::per_turn")]
    #[schemars(with = "flat::per_turn::Property<f64>")]
    PerTurn(f64),
}

impl AngleUnits {
    /// Returns the length of one full turn in these units.
    #[must_use]
    pub fn turn(&self) -> f64 {
        match *self {
            AngleUnits::Degrees => 360.0,
            AngleUnits::Radians => std::f64::consts::TAU,
            AngleUnits::PerTurn(n) => n,
        }
    }
}

/// How the polar angle of a spherical axes is measured.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum PolarAngle {
    /// The angle above the X–Y plane, as a latitude: 0 on the plane and a quarter turn at +Z.
    #[default]
    Elevation,
    /// The angle down from +Z, as a zenith angle: 0 at +Z and half a turn at −Z.
    Inclination,
}

/// The orthographic camera view of a three-dimensional axes.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct View3d {
    /// The rotation about the vertical axis in degrees, measured anticlockwise
    /// from the negative y axis when viewed from above.
    pub azimuth_deg: f64,
    /// The angle of the view direction above the x-y plane in degrees, from -90 to 90.
    pub elevation_deg: f64,
    /// The magnification of the projected box, where 1 fits the box to the plot area.
    pub zoom: f64,
    /// The horizontal offset of the projected box as a fraction of the plot area's
    /// width, increasing to the right.
    pub pan_x: f64,
    /// The vertical offset of the projected box as a fraction of the plot area's
    /// height, increasing downwards.
    pub pan_y: f64,
}

impl Default for View3d {
    fn default() -> Self {
        Self {
            azimuth_deg: -37.5,
            elevation_deg: 30.0,
            zoom: 1.0,
            pan_x: 0.0,
            pan_y: 0.0,
        }
    }
}

/// One coordinate axis of an axes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Axis {
    /// Whether the axis is drawn. A hidden axis draws no line, tick marks, tick labels or
    /// label, whatever their own visibility, and no space is reserved for them; its grid
    /// lines still follow [`grid`](Axis::grid), and its limits, scale and ticks still
    /// place the data. In a three-dimensional axes the edges of the box are drawn
    /// whatever the visibility, and so is the line of the z axis of cylindrical and
    /// spherical axes, which only its own visibility hides.
    ///
    /// The property is omitted from JSON when it is true, and is true when JSON omits it.
    #[serde(default = "shown", skip_serializing_if = "is_shown")]
    pub visible: bool,
    /// The side of the plot on which the axis draws its line, tick marks, tick labels and
    /// label. Two-dimensional and three-dimensional Cartesian axes honour it on every
    /// axis, and cylindrical axes on z; polar axes, spherical axes and the angle and
    /// radius of cylindrical axes ignore it.
    ///
    /// The property is omitted from JSON when it is [`AxisSide::Low`], and is Low when
    /// JSON omits it.
    #[serde(default, skip_serializing_if = "AxisSide::is_low")]
    pub side: AxisSide,
    /// The mapping from data values to positions along the axis.
    pub scale: Scale,
    /// The range of data values shown along the axis.
    pub limits: Limits,
    /// Whether the axis runs from its upper limit to its lower limit: from left to
    /// right for a horizontal axis, and from bottom to top for a vertical axis. The
    /// limits themselves keep `min < max`; only the direction in which they are drawn
    /// changes.
    pub reverse: bool,
    /// Where the major ticks of the axis are placed.
    pub ticks: Ticks,
    /// The line of the axis.
    pub line: AxisLine,
    /// The marks drawn at the major ticks of the axis.
    pub tick_marks: TickMarks,
    /// The labels written at the major ticks of the axis.
    pub tick_labels: TickLabels,
    /// The grid lines drawn across the plot at the major ticks of the axis.
    pub grid: GridLines,
    /// The axis label.
    pub label: Option<Text>,
}

/// The line of an axis: the line that belongs to that axis alone, along which its tick
/// marks stand.
///
/// - In two-dimensional Cartesian axes it is the pair of edges of the plot box that run
///   along the axis: the bottom and top edges for x, and the left and right edges for y.
///   [`Axes::box_`] chooses how much of the line is drawn: both edges when it is true,
///   together with a line through the middle of the plot when the [`side`](Axis::side) of
///   the axis is the centre, and otherwise the one edge on the side of the axis, or only
///   the line through the middle. A hidden line draws none of these, whatever the box, so
///   the box is drawn in full only while the lines of both axes are visible.
/// - In three-dimensional Cartesian axes it is the line through the centre of the floor
///   that an axis draws when its side is the centre. The edges of the box are not the line
///   of any axis: [`Axes::box_`] alone governs them, including the three edges that carry
///   the tick marks when the box is off.
/// - In cylindrical axes it is the line up the axis of the cylinder that z draws when its
///   side is the centre, and in spherical axes the line that z, the radius, draws from the
///   centre along azimuth 0. The vertical line of the outline of a cylinder on which a z
///   axis at the low or high side stands is part of the outline.
/// - Everywhere else no axis line is drawn, and the property has no effect: an axis of
///   three-dimensional Cartesian axes whose side is not the centre, both axes of polar
///   axes, the angle and radius of cylindrical axes and the two angles of spherical axes.
///   The rim and the hole of polar axes, the circles of cylindrical and spherical axes and
///   the wall of a cylinder are the outline of the plot, which [`Axes::box_`] governs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub struct AxisLine {
    /// Whether the line is drawn.
    ///
    /// The property is omitted from JSON when it is true, and is true when JSON omits it.
    #[serde(default = "shown", skip_serializing_if = "is_shown")]
    pub visible: bool,
}

impl Default for AxisLine {
    /// A visible line.
    fn default() -> Self {
        Self { visible: true }
    }
}

/// The marks drawn at the major ticks of an axis: short lines that stand on the line of the
/// axis, or on the edge or circle of the outline that carries its tick labels.
///
/// Both axes of polar axes and the radius of cylindrical axes draw no tick marks, so the
/// property has no effect there.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub struct TickMarks {
    /// Whether the marks are drawn. Hidden marks do not move the tick labels.
    ///
    /// The property is omitted from JSON when it is true, and is true when JSON omits it.
    #[serde(default = "shown", skip_serializing_if = "is_shown")]
    pub visible: bool,
}

impl Default for TickMarks {
    /// Visible marks.
    fn default() -> Self {
        Self { visible: true }
    }
}

/// The labels written at the major ticks of an axis, or at the ticks of a colourbar that
/// shows a colour scale.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct TickLabels {
    /// Whether the labels are drawn. Hidden labels reserve no space, draw no common
    /// exponent and keep their text and their angle; the tick marks are drawn all the
    /// same.
    ///
    /// The property is omitted from JSON when it is true, and is true when JSON omits it.
    #[serde(default = "shown", skip_serializing_if = "is_shown")]
    pub visible: bool,
    /// What the labels say.
    pub text: TickLabelText,
    /// The angle of every label, in degrees anticlockwise from horizontal, about the end
    /// of the label nearest its tick; any finite number. A three-dimensional axes ignores
    /// it, and so does a colourbar, on whose colour scale a non-zero angle is reported as
    /// a warning.
    ///
    /// The property is omitted from JSON when it is 0, and is 0 when JSON omits it.
    #[serde(default, skip_serializing_if = "is_level")]
    pub angle_deg: f64,
}

impl Default for TickLabels {
    /// Visible, level labels that state the value of each tick.
    fn default() -> Self {
        Self {
            visible: true,
            text: TickLabelText::Auto,
            angle_deg: 0.0,
        }
    }
}

/// What the tick labels of an axis say.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum TickLabelText {
    /// Each tick is labelled with its value, formatted for the scale of the axis.
    #[default]
    Auto,
    /// Each tick is labelled with the text at the same position in the list. Valid only
    /// with [`Ticks::Values`] holding as many values as there are texts.
    Custom {
        /// One label for each tick value, in the order of the values.
        labels: Vec<Text>,
    },
}

/// The grid lines drawn across the plot at the major ticks of an axis.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub struct GridLines {
    /// Whether the grid lines are drawn.
    ///
    /// The property is omitted from JSON when it is false, and is false when JSON omits
    /// it.
    #[serde(default, skip_serializing_if = "is_hidden")]
    pub visible: bool,
}

impl Default for GridLines {
    /// Hidden grid lines.
    fn default() -> Self {
        Self { visible: false }
    }
}

/// The side of the plot on which an axis draws its line, tick marks, tick labels and label,
/// across the direction in which the axis runs on the page.
///
/// The side is a side of the page, not an end of the data range: reversing an axis does not
/// move the axes drawn along it. Tick labels and the axis label lie on the outside of the
/// line, away from the plot; through the middle they lie on the low side of the line.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum AxisSide {
    /// The left of the plot for an axis that runs up the page, and the bottom for one that
    /// runs across it: the lowest box edge on the page for the x and y axes of a
    /// three-dimensional axes, the leftmost vertical edge for its z axis, and the left wall
    /// of a cylinder for the z axis of cylindrical axes.
    #[default]
    Low,
    /// Through the middle of the plot: through the centre of the floor of a
    /// three-dimensional axes, and up the axis of the cylinder of cylindrical axes.
    Centre,
    /// The right of the plot for an axis that runs up the page, and the top for one that
    /// runs across it: the highest box edge on the page for the x and y axes of a
    /// three-dimensional axes, the rightmost vertical edge for its z axis, and the right
    /// wall of a cylinder for the z axis of cylindrical axes.
    High,
}

impl AxisSide {
    /// Returns whether the side is the default, in which case JSON omits it.
    #[must_use]
    pub fn is_low(&self) -> bool {
        *self == AxisSide::Low
    }
}

impl Default for Axis {
    /// A visible linear axis with automatic limits and ticks, a visible line, visible tick
    /// marks, visible level tick labels, hidden grid lines and no label, running from its
    /// lower limit to its upper limit.
    fn default() -> Self {
        Self {
            visible: true,
            side: AxisSide::Low,
            scale: Scale::default(),
            limits: Limits::default(),
            reverse: false,
            ticks: Ticks::default(),
            line: AxisLine::default(),
            tick_marks: TickMarks::default(),
            tick_labels: TickLabels::default(),
            grid: GridLines::default(),
            label: None,
        }
    }
}

/// Returns whether grid lines are hidden, in which case JSON omits their visibility.
#[expect(
    clippy::trivially_copy_pass_by_ref,
    reason = "serde passes the field by reference"
)]
fn is_hidden(visible: &bool) -> bool {
    !*visible
}

/// Returns whether a tick label angle is exactly positive zero, in which case JSON omits
/// it; a negative zero is written, so that it reloads as itself.
fn is_level(angle: &f64) -> bool {
    *angle == 0.0 && angle.is_sign_positive()
}

/// Where the major ticks of an axis are placed.
///
/// Ticks never change the limits of an axis: automatic limits are computed as they are
/// for automatic ticks, and a tick that lies outside the limits is not drawn.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Ticks {
    /// The ticks are chosen at round values from the limits and the length of the axis.
    #[default]
    Auto,
    /// A tick at every value `origin + k × step`, for every integer `k`, that lies
    /// within the limits.
    Step {
        /// The distance between neighbouring ticks, in data units; finite and positive.
        step: f64,
        /// A value at which a tick is placed if it lies within the limits; finite.
        origin: f64,
    },
    /// A tick at each of the given values that lies within the limits; every value is
    /// finite, and positive on a logarithmic axis.
    #[serde(with = "flat::values")]
    #[schemars(with = "flat::values::Property<Vec<f64>>")]
    Values(Vec<f64>),
}

/// The mapping from data values to positions along an axis.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Scale {
    /// Positions are proportional to values.
    #[default]
    Linear,
    /// Positions are proportional to the base-10 logarithm of values; non-positive
    /// values are not drawn.
    Log,
}

/// A range of data values.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Limits {
    /// The range is computed from the data. Axis limits are rounded outwards to ticks, except where only the grid of a
    /// contour or surface sets the x or y range, which then ends exactly at the grid.
    #[default]
    Auto,
    /// The range is fixed.
    Manual {
        /// The lower bound of the range.
        min: f64,
        /// The upper bound of the range.
        max: f64,
    },
}

/// The name of a bundled colourmap, which a [`Colourmap`](crate::Colourmap) names.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ColourmapName {
    /// The perceptually uniform blue–green–yellow colourmap.
    #[default]
    Viridis,
    /// The perceptually uniform blue–yellow colourmap designed for colour-vision
    /// deficiency.
    Cividis,
    /// The perceptually uniform black–purple–cream colourmap.
    Magma,
    /// The perceptually uniform black–red–yellow colourmap.
    Inferno,
    /// The perceptually uniform blue–purple–yellow colourmap.
    Plasma,
    /// The diverging blue–white–red colourmap.
    Coolwarm,
    /// The linear black–white colourmap.
    Grey,
}
