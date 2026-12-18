//! The choices of a value type: the values a property of that type can be given by
//! picking one from a list.
//!
//! A property whose type is a tagged value (limits, a colour specification, a
//! projection and the rest) or a plain enumeration (a scale, a colourmap name, a marker
//! shape and the rest) is changed by choosing one of a fixed set of alternatives rather
//! than by typing a number. [`choices`] returns that set, each alternative labelled for
//! a combo box and carrying a value that the property can be set to at once.
//!
//! Every type and every variant is listed exactly once in this module, in an exhaustive
//! match, so a value type or a variant added to the IR does not compile until it is
//! given its choices here.
//!
//! [`choices`] answers what a *type* can hold, which is all a caller with no figure can
//! ask. [`property_choices`] answers the same question for a *property of a node*, and
//! marks each choice with whether the IR would act on it there: a colour that the
//! colourmap indexes means nothing where the IR has no value to index it by. Such a
//! choice is still returned, carrying the sentence that says why it is unavailable and
//! where it is available, so that a combo box can show it disabled rather than hide it
//! and leave the user to guess that the value exists. Which choices the IR acts on is a
//! fact about the semantics of the IR rather than about any user interface, so it is
//! stated here and not in the viewer.

use crate::artist::Coords;
use crate::artist::{
    Artist, BarOffset, BarWidth, BinRule, Bins, CellEdges, ContourPlacement, Grid, HistNorm,
    ImagePlane, Levels, Orientation, PerBar, QuiverScale, Series, StairsData, StepAt,
};
use crate::axes::{
    AngleUnits, Aspect, AspectAdjust, Axes, AxisSide, ColourmapName, InsideColourbarSide, Limits,
    PolarAngle, PolarView, Projection, Scale, SphericalView, TickLabelText, Ticks, View3d,
};
use crate::colour_scale::{
    CategoricalColourScale, ColourCategory, ColourScaleKind, ColourScaleLevels, ColourScaleNorm,
    Colourmap, ContinuousColourScale, DiscreteColourScale, IndexedColourScale, OutOfRange,
};
use crate::edit::path::PropertyPath;
use crate::edit::registry::properties;
use crate::edit::value::{Value, ValueType};
use crate::figure::{Embolden, Figure, FontSetId};
use crate::ids::NodeId;
use crate::legend::{
    InsideLegend, Legend, LegendEntryColumns, LegendEntryOrder, LegendLocation, PanelLegend,
};
use crate::nodes::NodeKind;
use crate::panel::{
    ColourbarOrientation, ColourbarTitlePlacement, PanelColourbar, PanelContent, PanelLocation,
};
use crate::style::{Colour, ColourSpec, DashStyle, MarkerShape};
use crate::text::{Interpreter, Text, TitleAlign};

/// One of the values that a property of a given type can be given, as offered by
/// [`choices`].
#[derive(Debug, Clone, PartialEq)]
pub struct Choice {
    /// The name of the choice, written for a combo box: a short noun phrase with only
    /// its first word capitalised, such as `Manual` or `Three-dimensional`. The labels
    /// of one type are distinct.
    pub label: &'static str,
    /// A value of the choice, which the property can be set to as it stands.
    pub value: Value,
    /// Why the IR would not act on this choice at the property it was asked for, or
    /// `None` when it would.
    ///
    /// The reason is a short sentence or two, written for the user: it says what the
    /// property lacks and where the same choice is available instead, so that a choice
    /// shown disabled tells the user how to reach it rather than only that they cannot.
    /// [`choices`] is asked about a type rather than about a property and leaves this
    /// `None`; [`property_choices`] fills it in.
    pub unavailable: Option<&'static str>,
}

impl Choice {
    /// Returns whether the choice can be taken at the property it was asked for, which is
    /// the negation of [`unavailable`](Choice::unavailable).
    #[must_use]
    pub fn available(&self) -> bool {
        self.unavailable.is_none()
    }

    /// Returns whether `value` is of the variant that this choice selects, whatever
    /// contents it carries.
    ///
    /// The choice of manual limits therefore matches every manual limits, not only the
    /// bounds that this choice would set, so the combo box of a property shows the
    /// choice the property currently holds. A value of another type never matches.
    #[must_use]
    pub fn matches(&self, value: &Value) -> bool {
        let (Some(mine), Some(theirs)) = (label_of(&self.value), label_of(value)) else {
            return false;
        };
        std::mem::discriminant(&self.value) == std::mem::discriminant(value) && mine == theirs
    }
}

/// The bounds that manual limits are given when the value they replace holds none,
/// because automatic limits are resolved by the scene compiler rather than by the IR.
const FALLBACK_LIMITS: (f64, f64) = (0.0, 1.0);

/// The level that explicit contour levels start from when the value they replace holds
/// none; a single level is the smallest list that the IR accepts.
const FALLBACK_LEVEL: f64 = 0.0;

/// The array that a choice refers to when it needs data and the value it replaces names
/// none. The figure need not have it, in which case applying the choice is refused and
/// the user picks an array of the right shape instead.
const FALLBACK_DATA: NodeId = NodeId(0);

/// The step that regularly stepped ticks start from when the value they replace holds
/// none.
const FALLBACK_TICK_STEP: f64 = 1.0;

/// The count per turn that custom angle units start from when the value they replace holds
/// none: twelve, as of the hours of a clock face or the months of a year.
const FALLBACK_COUNT_PER_TURN: f64 = 12.0;

/// The number of levels that automatic levels start from, which is the count of
/// [`Levels::default`].
const FALLBACK_LEVEL_COUNT: u32 = 10;

/// The multiplier that a quiver scale factor starts from, which leaves the arrows the
/// length that the automatic scale gives them.
const FALLBACK_QUIVER_FACTOR: f64 = 1.0;

/// The width that a fixed bar width or a bin width starts from when the value it replaces
/// holds none: one data unit, the pitch of bars at consecutive whole numbers.
const FALLBACK_BAR_WIDTH: f64 = 1.0;

/// The number of bins offered when a count of bins replaces another kind of bins.
const FALLBACK_BIN_COUNT: u32 = 10;

/// The number of columns that a fixed number of legend columns starts from, which is the
/// number of columns of an inside legend by default.
const FALLBACK_LEGEND_COLUMNS: u32 = 1;

/// The colours that a listed colourmap starts from when the value it replaces holds none:
/// black to white, the fewest colours a listed colourmap may hold.
const FALLBACK_LISTED_COLOURS: [Colour; 2] = [Colour::BLACK, Colour::WHITE];

/// The panel that a legend listing its entries in a panel refers to when the value it
/// replaces names none. The figure need not have it, in which case the choice is
/// unavailable at the property and applying it is refused.
const FALLBACK_PANEL: NodeId = NodeId(0);

/// The colour scale that a panel's colourbar refers to when the content it replaces names
/// none. The figure need not have it, in which case the choice is unavailable at the
/// property and applying it is refused.
const FALLBACK_SCALE: NodeId = NodeId(0);

/// Returns the choices of a value type, in the order in which they are offered, each
/// carrying a value that suits the value it replaces.
///
/// `replacing` is the value that the choice would replace, which the viewer reads from
/// the property being edited. A choice takes from it everything that still applies, so
/// that switching between the variants of a tagged value loses as little as possible:
/// manual limits keep the bounds of the manual limits they replace, a three-dimensional
/// projection keeps the camera of the projection it replaces, polar and cylindrical
/// projections keep the polar view of the projection they replace, custom angle units keep
/// their count per turn, a fixed colour keeps the
/// colour, a grid keeps its coordinate arrays, and explicit levels keep their values.
/// What a choice cannot take it falls back on: manual limits run from 0 to 1, explicit
/// levels hold the single level 0, and a choice that needs a data array refers to
/// the node [`NodeId(0)`](NodeId), which the figure need not have. Passing `None` uses every
/// fallback.
///
/// A type that is neither a tagged value nor an enumeration has no choices and returns
/// an empty list: a number, a string, a colour, a text and every value that is a
/// structure of fields are edited field by field instead. The match over the value types
/// and the matches over the variants of each type are exhaustive, so a type or a variant
/// added to the IR does not compile until its choices are declared here.
///
/// Every choice returned here is [available](Choice::available), because whether the IR
/// acts on a choice depends on the property it is offered for rather than on its type.
/// [`property_choices`] answers that question.
#[must_use]
pub fn choices(value_type: ValueType, replacing: Option<&Value>) -> Vec<Choice> {
    match value_type {
        ValueType::Projection => projection_choices(replacing),
        ValueType::AngleUnits => angle_units_choices(replacing),
        ValueType::PolarAngle => polar_angle_choices(),
        ValueType::AxisSide => axis_side_choices(),
        ValueType::Limits => limits_choices(replacing),
        ValueType::Ticks => ticks_choices(replacing),
        ValueType::TickLabelText => tick_label_text_choices(replacing),
        ValueType::Aspect => aspect_choices(replacing),
        ValueType::AspectAdjust => aspect_adjust_choices(),
        ValueType::TitleAlign => title_align_choices(),
        ValueType::ColourSpec => colour_spec_choices(replacing),
        ValueType::Grid => grid_choices(replacing),
        ValueType::Levels => levels_choices(replacing),
        ValueType::ContourPlacement => contour_placement_choices(replacing),
        ValueType::QuiverScale => quiver_scale_choices(replacing),
        ValueType::ImagePlane => image_plane_choices(replacing),
        ValueType::OutOfRange => out_of_range_choices(replacing),
        ValueType::ColourScaleKind => colour_scale_kind_choices(replacing),
        ValueType::Colourmap => colourmap_choices(replacing),
        ValueType::ColourScaleLevels => colour_scale_levels_choices(replacing),
        ValueType::ColourScaleNorm => colour_scale_norm_choices(),
        ValueType::Legend => legend_choices(replacing),
        ValueType::PanelContent => panel_content_choices(replacing),
        ValueType::LegendEntryColumns => legend_entry_columns_choices(replacing),
        ValueType::Scale => scale_choices(),
        ValueType::ColourmapName => colourmap_name_choices(),
        ValueType::LegendLocation => legend_location_choices(),
        ValueType::PanelLocation => panel_location_choices(),
        ValueType::ColourbarOrientation => colourbar_orientation_choices(),
        ValueType::InsideColourbarSide => inside_colourbar_side_choices(),
        ValueType::ColourbarTitlePlacement => colourbar_title_placement_choices(),
        ValueType::LegendEntryOrder => legend_entry_order_choices(),
        ValueType::MarkerShape => marker_shape_choices(),
        ValueType::DashStyle => dash_style_choices(),
        ValueType::Coords => coords_choices(),
        ValueType::Interpreter => interpreter_choices(),
        ValueType::FontSetId => font_set_id_choices(),
        ValueType::Embolden => embolden_choices(),
        ValueType::Orientation => orientation_choices(),
        ValueType::PerBar => per_bar_choices(replacing),
        ValueType::BarWidth => bar_width_choices(replacing),
        ValueType::BarOffset => bar_offset_choices(replacing),
        ValueType::Bins => bins_choices(replacing),
        ValueType::BinRule => bin_rule_choices(),
        ValueType::HistNorm => hist_norm_choices(),
        ValueType::StairsData => stairs_data_choices(replacing),
        ValueType::StepAt => step_at_choices(),
        ValueType::CellEdges => cell_edges_choices(replacing),
        ValueType::Bool
        | ValueType::UInt32
        | ValueType::Double
        | ValueType::Float
        | ValueType::String
        | ValueType::NodeId
        | ValueType::Doubles
        | ValueType::TrackSizes
        | ValueType::Strings
        | ValueType::Texts
        | ValueType::Text
        | ValueType::FigureSize
        | ValueType::Colour
        | ValueType::TileLayout
        | ValueType::Links
        | ValueType::Parameters
        | ValueType::Cell
        | ValueType::View3d
        | ValueType::PolarView
        | ValueType::SphericalView
        | ValueType::Axis
        | ValueType::InsideLegend
        | ValueType::LegendEntryLayout
        | ValueType::PanelLegend
        | ValueType::PanelColourbar
        | ValueType::InsideColourbar
        | ValueType::Title
        | ValueType::Label
        | ValueType::AxisLine
        | ValueType::TickMarks
        | ValueType::TickLabels
        | ValueType::GridLines
        | ValueType::Frame
        | ValueType::Key
        | ValueType::LineStyle
        | ValueType::FillStyle
        | ValueType::MarkerStyle
        | ValueType::ImagePlacement
        | ValueType::PixelRange
        | ValueType::ColourScaleOutOfRange
        | ValueType::ContinuousColourScale
        | ValueType::DiscreteColourScale
        | ValueType::IndexedColourScale
        | ValueType::CategoricalColourScale
        | ValueType::Binning
        | ValueType::Binning2d
        | ValueType::UInt64
        | ValueType::CellGap => Vec::new(),
    }
}

/// Returns every choice of one property of one node of a figure, each marked with
/// whether the IR would act on it there and, when it would not, with the reason.
///
/// A choice the IR would not act on is returned rather than withheld, carrying its
/// reason in [`Choice::unavailable`], so that the property editor can show it disabled.
/// A user who can see a value they cannot pick, and read what would make it available,
/// learns what the figure can do; a value removed from the list teaches nothing.
///
/// Three choices are unavailable somewhere. A colourmapped colour is looked up through a
/// colour scale only where the artist names a colour scale of the figure and the IR gives
/// the colour a value to be looked up by: the level of each isoline of a contour
/// (`line.colour`), the height or colour data of each face of a surface (`face` and
/// `edge`), and the colour data of a series (`line.colour`, `marker.face.colour` and
/// `marker.edge.colour`). An artist that names no scale has nothing to look the colour up in, a
/// series without colour data has no value to look up, and neither has the colour of a
/// quiver, so the scene compiler paints such a colour in the middle colour of viridis
/// instead, or, on a marker, in the colour of its series. A marker face or edge of a
/// series coloured per segment has no value at its point, so a colourmapped marker colour
/// is unavailable there too. A clamp, which paints a value in the nearest end colour of
/// its scale, is unavailable at the `non_finite` category of a colour scale, because a
/// non-finite value has no nearest end; it stays available at the other categories. A
/// legend that lists the entries of its axes in a panel is unavailable when the figure has
/// no panel of the identifier it names, because the figure would then list the entries
/// nowhere.
///
/// Returns an empty list when the node is not in the figure, when the path is not a
/// property of its kind, when the path is not currently reachable (a property of a
/// variant that is not set), or when the property's type has no choices at all.
#[must_use]
pub fn property_choices(figure: &Figure, node: NodeId, path: &PropertyPath) -> Vec<Choice> {
    let Some(kind) = figure.node_kind(node) else {
        return Vec::new();
    };
    let Some(property) = properties(kind)
        .into_iter()
        .find(|property| property.path == *path)
    else {
        return Vec::new();
    };
    let Ok(value) = figure.get(node, path) else {
        return Vec::new();
    };
    let mut offered = choices(property.value_type, Some(&value));
    for choice in &mut offered {
        choice.unavailable = RULES
            .iter()
            .find_map(|rule| rule(figure, kind, node, path, &choice.value));
    }
    offered
}

/// A rule that says whether the IR would act on one choice at one property of one node.
///
/// A rule is given the figure, the kind of the node, the node, the path of the property
/// and the value the choice would set, and returns the sentence shown when the IR would
/// not act on that value there, or `None` when it would. A rule that concerns another
/// value type, or another kind of node, answers `None` for everything else.
type Rule = fn(&Figure, NodeKind, NodeId, &PropertyPath, &Value) -> Option<&'static str>;

/// Every rule that marks a choice unavailable, asked in order about every choice of every
/// property; the first reason given is the one shown.
///
/// A new rule is a function of the type above added to this list, so marking a choice
/// unavailable never needs the property editor, or this module's callers, to change.
const RULES: [Rule; 6] = [
    colourmapped_without_a_value_to_index_by,
    fixed_colour_of_mapped_fill,
    clamp_without_a_nearest_end_of_the_colourmap,
    legend_panel_that_the_figure_lacks,
    colourbar_scale_that_the_figure_lacks,
    tick_text_without_matching_values,
];

/// Completes the reason a colourmapped colour is unavailable at a property, which is why
/// the property cannot look a colour up followed by where a colour scale can be used
/// instead.
macro_rules! colourmapped_unavailable {
    ($why:literal) => {
        concat!(
            $why,
            " Colouring through a colour scale is available for the faces and edges of a \
             surface, for the isolines of a contour and the bands between them, which take the \
             colour of their level, for the line and markers of a series with colour data, and for the \
             faces and outlines of cells, which take the colour of their cell, when the \
             artist names a colour scale."
        )
    };
}

/// Why a colourmapped colour is unavailable on an artist that names no colour scale.
const COLOURMAPPED_WITHOUT_A_SCALE: &str = colourmapped_unavailable!(
    "This artist names no colour scale of the figure, so it has nothing to look the colour \
     up in. A colour scale is created and named by the program that builds the figure."
);

/// Why a colourmapped colour is unavailable on a series without colour data.
const COLOURMAPPED_WITHOUT_COLOUR_DATA: &str = colourmapped_unavailable!(
    "This series has no colour data, so it provides no value to look the colour up by: a \
     colourmapped line is drawn in the middle colour of viridis, and a colourmapped marker in \
     the colour of the series, as an automatic one. Colour data is given to a series by the \
     program that builds the figure."
);

/// Why a colourmapped colour is unavailable on the markers of a series coloured per
/// segment.
const COLOURMAPPED_MARKER_PER_SEGMENT: &str = colourmapped_unavailable!(
    "The colour data of this series holds one value per segment of its line, so no value \
     belongs to a point and a marker has none to look its colour up by. A series whose \
     colour data holds one value per point can colour its markers."
);

/// Why a colourmapped colour is unavailable on a quiver.
const COLOURMAPPED_ON_A_QUIVER: &str = colourmapped_unavailable!(
    "A quiver is drawn in one colour and provides no value to look that colour up by, so \
     colourmapped arrows are drawn in the middle colour of viridis."
);

/// Why a colourmapped colour is unavailable on bars without colour data.
const COLOURMAPPED_BARS_WITHOUT_COLOUR_DATA: &str = colourmapped_unavailable!(
    "These bars have no colour data, so they provide no value to look the colour up by: a \
     colourmapped face or outline is drawn in the colour of the series, as an automatic one. \
     Colour data is given to bars by the program that builds the figure."
);

/// Why a colourmapped colour is unavailable on stairs.
const COLOURMAPPED_ON_STAIRS: &str = colourmapped_unavailable!(
    "Stairs take solid colours only and have neither colour data nor a colour scale, so a \
     colourmapped colour has nothing to look the colour up in and makes the figure invalid. \
     Values that must be coloured through a scale are drawn as cells or as bars with colour \
     data instead."
);

/// Why a colourmapped colour is unavailable at the fill of a series.
const COLOURMAPPED_SERIES_FILL: &str = colourmapped_unavailable!(
    "The colour data of a series colours its points and the segments between them, and the \
     area under the line has no value of its own to look a colour up by, so a colourmapped \
     fill makes the figure invalid. A fill takes a solid colour, or the colour of the series."
);

/// Why a colourmapped colour is unavailable anywhere else.
const COLOURMAPPED_ELSEWHERE: &str = colourmapped_unavailable!(
    "This property provides no value to look a colour up by, so a colourmapped colour \
     here is drawn in the middle colour of viridis."
);

/// Marks a colourmapped colour unavailable wherever the IR holds no value to look the
/// colour up by, or the artist names no colour scale of the figure to look it up in, and
/// leaves every other choice and every other property alone.
fn colourmapped_without_a_value_to_index_by(
    figure: &Figure,
    kind: NodeKind,
    node: NodeId,
    path: &PropertyPath,
    value: &Value,
) -> Option<&'static str> {
    if !matches!(value, Value::ColourSpec(ColourSpec::Colourmapped)) {
        return None;
    }
    let names_a_scale = || {
        figure
            .artist(node)
            .and_then(|(_, artist)| artist.colour_scale())
            .is_some_and(|scale| figure.colour_scale(scale).is_some())
    };
    if kind == NodeKind::Series {
        let Some((_, Artist::Series(series))) = figure.artist(node) else {
            return None;
        };
        return series_colourmapped(figure, series, path, names_a_scale());
    }
    // Every colour of bars (the face and the outline) takes the colour of its bar's value,
    // so it needs colour data to look the colour up by and a scale to look it up in.
    if kind == NodeKind::Bar {
        let Some((_, Artist::Bar(bar))) = figure.artist(node) else {
            return None;
        };
        if bar.colour.is_none() {
            return Some(COLOURMAPPED_BARS_WITHOUT_COLOUR_DATA);
        }
        return (!names_a_scale()).then_some(COLOURMAPPED_WITHOUT_A_SCALE);
    }
    if indexes_the_colourmap(kind, path) {
        return (!names_a_scale()).then_some(COLOURMAPPED_WITHOUT_A_SCALE);
    }
    // The match is exhaustive, so a kind added to the IR does not compile until it is
    // said why a colour of that kind cannot be colourmapped.
    Some(match kind {
        NodeKind::Quiver => COLOURMAPPED_ON_A_QUIVER,
        NodeKind::Stairs => COLOURMAPPED_ON_STAIRS,
        // Every colour of a contour and of a surface indexes the colourmap, every colour
        // of a series and of bars is decided above, and a figure, a data array, a colour scale, an
        // axes, a panel and an image hold no colour specification at all (the fixed
        // colour of an out-of-range policy is a colour, not a specification), so these
        // kinds reach this reason only if they gain a colour that indexes nothing.
        NodeKind::Series
        | NodeKind::Bar
        | NodeKind::Contour
        | NodeKind::Surface
        | NodeKind::Figure
        | NodeKind::DataArray
        | NodeKind::ColourScale
        | NodeKind::Axes
        | NodeKind::Image
        | NodeKind::ScalarImage
        | NodeKind::Cells
        | NodeKind::Panel => COLOURMAPPED_ELSEWHERE,
    })
}

/// Why a fixed colour is unavailable for the bands of a contour and the faces of cells.
const FIXED_COLOUR_OF_MAPPED_FILL: &str = "The bands of a contour and the faces of cells show \
     their values by colour, so they take their colours from the colour scale of the artist, and \
     a fixed colour makes the figure invalid. Hide the fill or the face to draw the lines alone.";

/// Marks a fixed colour unavailable for the bands of a contour and the faces of cells, which
/// validation would refuse, and leaves every other choice and every other property alone.
fn fixed_colour_of_mapped_fill(
    _figure: &Figure,
    kind: NodeKind,
    _node: NodeId,
    path: &PropertyPath,
    value: &Value,
) -> Option<&'static str> {
    let mapped_fill = match kind {
        NodeKind::Contour => path.segments() == ["fill", "colour"],
        NodeKind::Cells => path.segments() == ["face", "colour"],
        _ => false,
    };
    let fixed = matches!(value, Value::ColourSpec(ColourSpec::Rgba { .. }));
    (mapped_fill && fixed).then_some(FIXED_COLOUR_OF_MAPPED_FILL)
}

/// Returns why a colourmapped colour is unavailable at a colour property of a series, or
/// `None` when it is available: the fill never is, and otherwise the series must have
/// colour data and name a colour scale of the figure, and a marker colour needs one value
/// per point.
fn series_colourmapped(
    figure: &Figure,
    series: &Series,
    path: &PropertyPath,
    names_a_scale: bool,
) -> Option<&'static str> {
    if path.segments() == ["fill", "colour"] {
        return Some(COLOURMAPPED_SERIES_FILL);
    }
    let Some(colours) = series.colour else {
        return Some(COLOURMAPPED_WITHOUT_COLOUR_DATA);
    };
    if !names_a_scale {
        return Some(COLOURMAPPED_WITHOUT_A_SCALE);
    }
    let on_a_marker = path
        .segments()
        .first()
        .is_some_and(|first| first == "marker");
    let length = |id| figure.data_array(id).map(|data| data.array.len());
    let per_segment = matches!(
        (length(colours), length(series.x)),
        (Some(values), Some(points)) if values + 1 == points
    );
    (on_a_marker && per_segment).then_some(COLOURMAPPED_MARKER_PER_SEGMENT)
}

/// Why a clamp is unavailable at the non-finite category of a colour scale.
const CLAMP_AT_NON_FINITE: &str = "A non-finite value has no nearest end of the scale to \
     be clamped to, so clamping is available only below and above the range, and outside \
     the entries.";

/// Marks a clamp unavailable at the policy of the `non_finite` category of a colour
/// scale, where the values have no nearest end of the scale to be clamped to, and leaves
/// every other choice and every other property alone.
fn clamp_without_a_nearest_end_of_the_colourmap(
    _figure: &Figure,
    kind: NodeKind,
    _node: NodeId,
    path: &PropertyPath,
    value: &Value,
) -> Option<&'static str> {
    let clamp = matches!(value, Value::OutOfRange(OutOfRange::Clamp));
    let at_non_finite =
        kind == NodeKind::ColourScale && path.segments() == ["non_finite", "policy"];
    (clamp && at_non_finite).then_some(CLAMP_AT_NON_FINITE)
}

/// Why listing the entries of an axes in a panel is unavailable when the figure has no
/// panel of the identifier the choice names.
const NO_SUCH_LEGEND_PANEL: &str = "The figure has no panel of this identifier in which to \
     list the entries. A panel holding a legend is added by the program that builds the \
     figure, and the entries of an axes can then be listed in it.";

/// Marks a legend that lists its entries in a panel unavailable when the figure has no
/// panel of the identifier it names, and leaves every other choice alone.
fn legend_panel_that_the_figure_lacks(
    figure: &Figure,
    _kind: NodeKind,
    _node: NodeId,
    _path: &PropertyPath,
    value: &Value,
) -> Option<&'static str> {
    match value {
        Value::Legend(Legend::Panel(panel)) if figure.panel(*panel).is_none() => {
            Some(NO_SUCH_LEGEND_PANEL)
        }
        _ => None,
    }
}

/// Why a colourbar is unavailable as the content of a panel when it names no colour scale.
const NO_SUCH_COLOUR_SCALE: &str = "The figure has no colour scale of this identifier for the \
     colourbar to show. A colour scale is created by the program that builds the figure, and \
     a panel can then show it as a colourbar.";

/// Marks a panel's colourbar unavailable when the figure has no colour scale of the
/// identifier it names, and leaves every other choice alone.
fn colourbar_scale_that_the_figure_lacks(
    figure: &Figure,
    _kind: NodeKind,
    _node: NodeId,
    _path: &PropertyPath,
    value: &Value,
) -> Option<&'static str> {
    match value {
        Value::PanelContent(PanelContent::Colourbar(colourbar))
            if figure.colour_scale(colourbar.colour_scale).is_none() =>
        {
            Some(NO_SUCH_COLOUR_SCALE)
        }
        _ => None,
    }
}

/// Why explicit tick labels are unavailable on an axis whose ticks are not explicit values.
const TICK_TEXT_WITHOUT_VALUES: &str = "Explicit tick labels name the ticks one by one, so \
     they are available only where the ticks of the axis are explicit values, with one label \
     for each value. The ticks and their labels are set by the program that builds the figure.";

/// Marks explicit tick labels unavailable on an axis whose ticks are not explicit values of
/// as many ticks as the labels hold, which validation would refuse, and leaves every other
/// choice alone.
fn tick_text_without_matching_values(
    figure: &Figure,
    kind: NodeKind,
    node: NodeId,
    path: &PropertyPath,
    value: &Value,
) -> Option<&'static str> {
    let Value::TickLabelText(TickLabelText::Custom { labels: texts }) = value else {
        return None;
    };
    if kind != NodeKind::Axes {
        return None;
    }
    let [axis, part, field] = path.segments() else {
        return None;
    };
    if part != "tick_labels" || field != "text" {
        return None;
    }
    let axes: &Axes = figure.axes(node)?;
    let ticks = match axis.as_str() {
        "x" => &axes.x.ticks,
        "y" => &axes.y.ticks,
        "z" => &axes.z.ticks,
        _ => return None,
    };
    match ticks {
        Ticks::Values(values) if values.len() == texts.len() => None,
        _ => Some(TICK_TEXT_WITHOUT_VALUES),
    }
}

/// Returns whether the IR gives the colour at this property of this kind of node a value
/// to look up through a colour scale.
///
/// The match over the kinds of node is exhaustive, so a kind added to the IR does not
/// compile until it is said what its colourmapped colours index.
fn indexes_the_colourmap(kind: NodeKind, path: &PropertyPath) -> bool {
    let segments = path.segments();
    match kind {
        // Each isoline and each band is coloured by its own level.
        NodeKind::Contour => segments == ["line", "colour"] || segments == ["fill", "colour"],
        // Each face is coloured by its colour data, or by its height when it has none.
        NodeKind::Surface => segments == ["face", "colour"] || segments == ["edge", "colour"],
        // The face of each cell takes the colour of its value, and its outline that of its cell.
        NodeKind::Cells => segments == ["face", "colour"] || segments == ["edge", "colour"],
        // An image holds no colour specification: a true-colour image carries its own
        // colours, and a scalar image maps its numbers through its scale rather than
        // through a colour property. The colours of a series and of bars index the
        // colourmap when they have colour data, which is decided before this is asked.
        NodeKind::Figure
        | NodeKind::DataArray
        | NodeKind::ColourScale
        | NodeKind::Axes
        | NodeKind::Series
        | NodeKind::Quiver
        | NodeKind::Image
        | NodeKind::ScalarImage
        | NodeKind::Bar
        | NodeKind::Stairs
        | NodeKind::Panel => false,
    }
}

/// Returns the label of the choice that a value is, or `None` when its type has no
/// choices.
///
/// The match is exhaustive, so a variant added to [`Value`] does not compile until it is
/// said here whether its type has choices.
fn label_of(value: &Value) -> Option<&'static str> {
    Some(match value {
        Value::Projection(v) => projection_label(v),
        Value::AngleUnits(v) => angle_units_label(v),
        Value::PolarAngle(v) => polar_angle_label(v),
        Value::AxisSide(v) => axis_side_label(v),
        Value::Limits(v) => limits_label(v),
        Value::Ticks(v) => ticks_label(v),
        Value::TickLabelText(v) => tick_label_text_label(v),
        Value::Aspect(v) => aspect_label(v),
        Value::AspectAdjust(v) => aspect_adjust_label(v),
        Value::TitleAlign(v) => title_align_label(v),
        Value::ColourSpec(v) => colour_spec_label(v),
        Value::Grid(v) => grid_label(v),
        Value::Levels(v) => levels_label(v),
        Value::ContourPlacement(v) => contour_placement_label(v),
        Value::QuiverScale(v) => quiver_scale_label(v),
        Value::ImagePlane(v) => image_plane_label(v),
        Value::OutOfRange(v) => out_of_range_label(v),
        Value::ColourScaleKind(v) => colour_scale_kind_label(v),
        Value::Colourmap(v) => colourmap_label(v),
        Value::ColourScaleLevels(v) => colour_scale_levels_label(v),
        Value::ColourScaleNorm(v) => colour_scale_norm_label(v),
        Value::Legend(v) => legend_label(v),
        Value::PanelContent(v) => panel_content_label(v),
        Value::LegendEntryColumns(v) => legend_entry_columns_label(v),
        Value::Scale(v) => scale_label(v),
        Value::ColourmapName(v) => colourmap_name_label(v),
        Value::LegendLocation(v) => legend_location_label(v),
        Value::PanelLocation(v) => panel_location_label(v),
        Value::ColourbarOrientation(v) => colourbar_orientation_label(v),
        Value::InsideColourbarSide(v) => inside_colourbar_side_label(v),
        Value::ColourbarTitlePlacement(v) => colourbar_title_placement_label(v),
        Value::LegendEntryOrder(v) => legend_entry_order_label(v),
        Value::MarkerShape(v) => marker_shape_label(v),
        Value::DashStyle(v) => dash_style_label(v),
        Value::Coords(v) => coords_label(v),
        Value::Interpreter(v) => interpreter_label(v),
        Value::FontSetId(v) => font_set_id_label(v),
        Value::Embolden(v) => embolden_label(v),
        Value::Orientation(v) => orientation_label(v),
        Value::PerBar(v) => per_bar_label(v),
        Value::BarWidth(v) => bar_width_label(v),
        Value::BarOffset(v) => bar_offset_label(v),
        Value::Bins(v) => bins_label(v),
        Value::BinRule(v) => bin_rule_label(v),
        Value::HistNorm(v) => hist_norm_label(v),
        Value::StairsData(v) => stairs_data_label(v),
        Value::StepAt(v) => step_at_label(v),
        Value::CellEdges(v) => cell_edges_label(v),
        Value::Unset
        | Value::Bool(_)
        | Value::UInt32(_)
        | Value::Double(_)
        | Value::Float(_)
        | Value::String(_)
        | Value::NodeId(_)
        | Value::Doubles(_)
        | Value::TrackSizes(_)
        | Value::Strings(_)
        | Value::Texts(_)
        | Value::Text(_)
        | Value::FigureSize(_)
        | Value::Colour(_)
        | Value::TileLayout(_)
        | Value::Links(_)
        | Value::Parameters(_)
        | Value::Cell(_)
        | Value::View3d(_)
        | Value::PolarView(_)
        | Value::SphericalView(_)
        | Value::Axis(_)
        | Value::InsideLegend(_)
        | Value::LegendEntryLayout(_)
        | Value::PanelLegend(_)
        | Value::PanelColourbar(_)
        | Value::InsideColourbar(_)
        | Value::Title(_)
        | Value::Label(_)
        | Value::AxisLine(_)
        | Value::TickMarks(_)
        | Value::TickLabels(_)
        | Value::GridLines(_)
        | Value::Frame(_)
        | Value::Key(_)
        | Value::LineStyle(_)
        | Value::FillStyle(_)
        | Value::MarkerStyle(_)
        | Value::ImagePlacement(_)
        | Value::PixelRange(_)
        | Value::ColourScaleOutOfRange(_)
        | Value::ContinuousColourScale(_)
        | Value::DiscreteColourScale(_)
        | Value::IndexedColourScale(_)
        | Value::CategoricalColourScale(_)
        | Value::Binning(_)
        | Value::Binning2d(_)
        | Value::UInt64(_)
        | Value::CellGap(_) => return None,
    })
}

/// Declares the choices of a type whose variants carry fields, from which the list of
/// choices and the label of a value are generated together.
///
/// Each variant names the pattern that recognises it, the label under which it is
/// offered, and the value offered, which may read the value being replaced under the
/// name the declaration gives it after `replacing`.
macro_rules! tagged_choices {
    ($(
        $ty:ident as $variant:ident ($offer:ident, $label_of:ident) replacing $replacing:ident {
            $( $case:pat => $label:literal = $default:expr; )+
        }
    )*) => {$(
        fn $offer($replacing: Option<&Value>) -> Vec<Choice> {
            vec![$( Choice {
                label: $label,
                value: Value::$variant($default),
                unavailable: None,
            }, )+]
        }

        /// The match is exhaustive, so a variant added to the type does not compile
        /// until it is given a choice.
        fn $label_of(value: &$ty) -> &'static str {
            match value { $( $case => $label, )+ }
        }
    )*};
}

/// Declares the choices of an enumeration whose variants carry nothing, whose value is
/// the variant itself.
macro_rules! plain_choices {
    ($(
        $ty:ident as $variant:ident ($offer:ident, $label_of:ident) {
            $( $case:path => $label:literal; )+
        }
    )*) => {$(
        fn $offer() -> Vec<Choice> {
            vec![$( Choice {
                label: $label,
                value: Value::$variant($case),
                unavailable: None,
            }, )+]
        }

        /// The match is exhaustive, so a variant added to the enumeration does not
        /// compile until it is given a choice.
        fn $label_of(value: &$ty) -> &'static str {
            match value { $( $case => $label, )+ }
        }
    )*};
}

/// Returns the camera view of the projection being replaced, when it has one, so that a
/// switch between three-dimensional projections keeps the camera; otherwise the default.
fn replaced_view3d(replacing: Option<&Value>) -> View3d {
    match replacing {
        Some(Value::Projection(projection)) => projection.view3d(),
        _ => None,
    }
    .unwrap_or_default()
}

/// Returns the polar view of the projection being replaced, when it has one, so that a
/// switch between polar and cylindrical axes keeps it; otherwise the default.
fn replaced_polar_view(replacing: Option<&Value>) -> PolarView {
    match replacing {
        Some(Value::Projection(projection)) => projection.polar(),
        _ => None,
    }
    .unwrap_or_default()
}

tagged_choices! {
    Projection as Projection (projection_choices, projection_label) replacing replacing {
        Projection::TwoD => "Two-dimensional" = Projection::TwoD;
        Projection::ThreeD { .. } => "Three-dimensional" = Projection::ThreeD {
            view3d: replaced_view3d(replacing),
        };
        Projection::Polar { .. } => "Polar" = Projection::Polar {
            polar: replaced_polar_view(replacing),
        };
        Projection::Cylindrical { .. } => "Cylindrical" = Projection::Cylindrical {
            view3d: replaced_view3d(replacing),
            polar: replaced_polar_view(replacing),
        };
        Projection::Spherical { .. } => "Spherical" = Projection::Spherical {
            view3d: replaced_view3d(replacing),
            spherical: match replacing {
                Some(Value::Projection(Projection::Spherical { spherical, .. })) => *spherical,
                _ => SphericalView::default(),
            },
        };
    }

    AngleUnits as AngleUnits (angle_units_choices, angle_units_label) replacing replacing {
        AngleUnits::Degrees => "Degrees" = AngleUnits::Degrees;
        AngleUnits::Radians => "Radians" = AngleUnits::Radians;
        AngleUnits::PerTurn(_) => "Per turn" = AngleUnits::PerTurn(match replacing {
            Some(Value::AngleUnits(AngleUnits::PerTurn(count))) => *count,
            _ => FALLBACK_COUNT_PER_TURN,
        });
    }

    Limits as Limits (limits_choices, limits_label) replacing replacing {
        Limits::Auto => "Automatic" = Limits::Auto;
        Limits::Manual { .. } => "Manual" = {
            let (min, max) = match replacing {
                Some(Value::Limits(Limits::Manual { min, max })) => (*min, *max),
                _ => FALLBACK_LIMITS,
            };
            Limits::Manual { min, max }
        };
    }

    Ticks as Ticks (ticks_choices, ticks_label) replacing replacing {
        Ticks::Auto => "Automatic" = Ticks::Auto;
        Ticks::Step { .. } => "Regular step" = match replacing {
            Some(Value::Ticks(Ticks::Step { step, origin })) => Ticks::Step {
                step: *step,
                origin: *origin,
            },
            _ => Ticks::Step {
                step: FALLBACK_TICK_STEP,
                origin: 0.0,
            },
        };
        Ticks::Values(_) => "Explicit values" = Ticks::Values(match replacing {
            Some(Value::Ticks(Ticks::Values(values))) => values.clone(),
            _ => Vec::new(),
        });
    }

    Aspect as Aspect (aspect_choices, aspect_label) replacing replacing {
        Aspect::Auto => "Automatic" = Aspect::Auto;
        Aspect::Equal => "Equal" = Aspect::Equal;
        Aspect::Ratio { .. } => "Ratio" = match replacing {
            Some(Value::Aspect(Aspect::Ratio { y, z })) => Aspect::Ratio { y: *y, z: *z },
            _ => Aspect::Ratio { y: 1.0, z: 1.0 },
        };
    }

    TickLabelText as TickLabelText (tick_label_text_choices, tick_label_text_label) replacing replacing {
        TickLabelText::Auto => "Automatic" = TickLabelText::Auto;
        TickLabelText::Custom { .. } => "Explicit text" = TickLabelText::Custom {
            labels: match replacing {
                Some(Value::TickLabelText(TickLabelText::Custom { labels })) => labels.clone(),
                _ => Vec::<Text>::new(),
            },
        };
    }

    ColourSpec as ColourSpec (colour_spec_choices, colour_spec_label) replacing replacing {
        ColourSpec::Auto => "Automatic" = ColourSpec::Auto;
        ColourSpec::Rgba { .. } => "Fixed colour" = ColourSpec::Rgba {
            colour: replaced_colour(replacing),
        };
        ColourSpec::Colourmapped => "Colourmapped" = ColourSpec::Colourmapped;
    }

    Grid as Grid (grid_choices, grid_label) replacing replacing {
        Grid::Rectilinear { .. } => "Rectilinear" = {
            let (x, y) = replaced_grid(replacing);
            Grid::Rectilinear { x, y }
        };
        Grid::Curvilinear { .. } => "Curvilinear" = {
            let (x, y) = replaced_grid(replacing);
            Grid::Curvilinear { x, y }
        };
    }

    Levels as Levels (levels_choices, levels_label) replacing replacing {
        Levels::Auto { .. } => "Automatic" = Levels::Auto {
            count: match replacing {
                Some(Value::Levels(Levels::Auto { count })) => *count,
                _ => FALLBACK_LEVEL_COUNT,
            },
        };
        Levels::Explicit { .. } => "Explicit" = Levels::Explicit {
            values: match replacing {
                Some(Value::Levels(Levels::Explicit { values })) => values.clone(),
                _ => vec![FALLBACK_LEVEL],
            },
        };
    }

    ContourPlacement as ContourPlacement (contour_placement_choices, contour_placement_label) replacing replacing {
        ContourPlacement::Plane { .. } => "In one plane" = ContourPlacement::Plane {
            z: match replacing {
                Some(Value::ContourPlacement(ContourPlacement::Plane { z })) => *z,
                _ => None,
            },
        };
        ContourPlacement::AtLevel => "At each level" = ContourPlacement::AtLevel;
    }

    QuiverScale as QuiverScale (quiver_scale_choices, quiver_scale_label) replacing replacing {
        QuiverScale::Auto => "Automatic" = QuiverScale::Auto;
        QuiverScale::Factor { .. } => "Factor" = QuiverScale::Factor {
            value: match replacing {
                Some(Value::QuiverScale(QuiverScale::Factor { value })) => *value,
                _ => FALLBACK_QUIVER_FACTOR,
            },
        };
        QuiverScale::Off => "Data units" = QuiverScale::Off;
    }

    // A plane keeps its offset when it is the plane the image already lies in, and starts
    // without one otherwise, because an offset along the third axis of one plane says
    // nothing about the third axis of another.
    ImagePlane as ImagePlane (image_plane_choices, image_plane_label) replacing replacing {
        ImagePlane::Xy { .. } => "Plane xy" = ImagePlane::Xy {
            z: match replacing {
                Some(Value::ImagePlane(ImagePlane::Xy { z })) => *z,
                _ => None,
            },
        };
        ImagePlane::Xz { .. } => "Plane xz" = ImagePlane::Xz {
            y: match replacing {
                Some(Value::ImagePlane(ImagePlane::Xz { y })) => *y,
                _ => None,
            },
        };
        ImagePlane::Yz { .. } => "Plane yz" = ImagePlane::Yz {
            x: match replacing {
                Some(Value::ImagePlane(ImagePlane::Yz { x })) => *x,
                _ => None,
            },
        };
    }

    OutOfRange as OutOfRange (out_of_range_choices, out_of_range_label) replacing replacing {
        OutOfRange::Strict => "Strict" = OutOfRange::Strict;
        OutOfRange::Transparent => "Transparent" = OutOfRange::Transparent;
        OutOfRange::Clamp => "Clamp" = OutOfRange::Clamp;
        OutOfRange::Rgba { .. } => "Fixed colour" = OutOfRange::Rgba {
            colour: replaced_colour(replacing),
        };
    }

    Legend as Legend (legend_choices, legend_label) replacing replacing {
        Legend::Inside(_) => "Inside the plot area" = Legend::Inside(match replacing {
            Some(Value::Legend(Legend::Inside(inside))) => inside.clone(),
            _ => InsideLegend::default(),
        });
        Legend::Panel(_) => "In a legend panel" = Legend::Panel(match replacing {
            Some(Value::Legend(Legend::Panel(panel))) => *panel,
            _ => FALLBACK_PANEL,
        });
    }

    PanelContent as PanelContent (panel_content_choices, panel_content_label) replacing replacing {
        PanelContent::Legend(_) => "Legend" = PanelContent::Legend(match replacing {
            Some(Value::PanelContent(PanelContent::Legend(legend))) => legend.clone(),
            _ => PanelLegend::default(),
        });
        PanelContent::Colourbar(_) => "Colourbar" = PanelContent::Colourbar(match replacing {
            Some(Value::PanelContent(PanelContent::Colourbar(colourbar))) => *colourbar,
            _ => PanelColourbar {
                colour_scale: FALLBACK_SCALE,
                ..PanelColourbar::default()
            },
        });
    }

    // A kind keeps what the kind it replaces shares with it: a continuous and a discrete
    // scale keep the colourmap, the norm, the below and above categories, the ticks and the
    // limits (of a continuous scale, or of automatic band edges), and an indexed and a
    // categorical scale keep their colours and the outside category.
    ColourScaleKind as ColourScaleKind (colour_scale_kind_choices, colour_scale_kind_label) replacing replacing {
        ColourScaleKind::Continuous(_) => "Continuous" = ColourScaleKind::Continuous(match replacing {
            Some(Value::ColourScaleKind(ColourScaleKind::Continuous(scale))) => scale.clone(),
            Some(Value::ColourScaleKind(ColourScaleKind::Discrete(scale))) => ContinuousColourScale {
                colourmap: scale.colourmap.clone(),
                limits: match &scale.levels {
                    ColourScaleLevels::Auto { limits, .. } => *limits,
                    ColourScaleLevels::Explicit { values } => match (values.first(), values.last()) {
                        (Some(&min), Some(&max)) if min < max => Limits::Manual { min, max },
                        _ => Limits::Auto,
                    },
                },
                norm: scale.norm,
                below: scale.below.clone(),
                above: scale.above.clone(),
                ticks: scale.ticks.clone(),
                tick_labels: scale.tick_labels.clone(),
            },
            _ => ContinuousColourScale::default(),
        });
        ColourScaleKind::Discrete(_) => "Discrete" = ColourScaleKind::Discrete(match replacing {
            Some(Value::ColourScaleKind(ColourScaleKind::Discrete(scale))) => scale.clone(),
            Some(Value::ColourScaleKind(ColourScaleKind::Continuous(scale))) => DiscreteColourScale {
                colourmap: scale.colourmap.clone(),
                levels: ColourScaleLevels::Auto {
                    count: FALLBACK_LEVEL_COUNT,
                    limits: scale.limits,
                },
                norm: scale.norm,
                below: scale.below.clone(),
                above: scale.above.clone(),
                ticks: scale.ticks.clone(),
                tick_labels: scale.tick_labels.clone(),
            },
            _ => DiscreteColourScale::default(),
        });
        ColourScaleKind::Indexed(_) => "Indexed" = ColourScaleKind::Indexed(match replacing {
            Some(Value::ColourScaleKind(ColourScaleKind::Indexed(scale))) => scale.clone(),
            Some(Value::ColourScaleKind(ColourScaleKind::Categorical(scale))) => IndexedColourScale {
                colours: scale.categories.iter().map(|category| category.colour).collect(),
                outside: scale.outside.clone(),
                ..IndexedColourScale::default()
            },
            _ => IndexedColourScale::default(),
        });
        // A category needs a label, so the entries of an indexed scale become categories
        // labelled with their indices.
        ColourScaleKind::Categorical(_) => "Categorical" = ColourScaleKind::Categorical(match replacing {
            Some(Value::ColourScaleKind(ColourScaleKind::Categorical(scale))) => scale.clone(),
            Some(Value::ColourScaleKind(ColourScaleKind::Indexed(scale))) => CategoricalColourScale {
                categories: scale
                    .colours
                    .iter()
                    .enumerate()
                    .map(|(index, &colour)| ColourCategory {
                        colour,
                        label: Text::plain(index.to_string()),
                    })
                    .collect(),
                outside: scale.outside.clone(),
            },
            _ => CategoricalColourScale::default(),
        });
    }

    Colourmap as Colourmap (colourmap_choices, colourmap_label) replacing replacing {
        Colourmap::Named { .. } => "Named" = match replacing {
            Some(Value::Colourmap(named @ Colourmap::Named { .. })) => named.clone(),
            _ => Colourmap::default(),
        };
        Colourmap::Listed { .. } => "Listed" = Colourmap::Listed {
            colours: match replacing {
                Some(Value::Colourmap(Colourmap::Listed { colours })) => colours.clone(),
                _ => FALLBACK_LISTED_COLOURS.to_vec(),
            },
        };
    }

    ColourScaleLevels as ColourScaleLevels (colour_scale_levels_choices, colour_scale_levels_label) replacing replacing {
        ColourScaleLevels::Auto { .. } => "Automatic" = match replacing {
            Some(Value::ColourScaleLevels(auto @ ColourScaleLevels::Auto { .. })) => auto.clone(),
            _ => ColourScaleLevels::default(),
        };
        ColourScaleLevels::Explicit { .. } => "Explicit" = ColourScaleLevels::Explicit {
            values: match replacing {
                Some(Value::ColourScaleLevels(ColourScaleLevels::Explicit { values })) => values.clone(),
                _ => vec![FALLBACK_LIMITS.0, FALLBACK_LIMITS.1],
            },
        };
    }

    PerBar as PerBar (per_bar_choices, per_bar_label) replacing replacing {
        PerBar::Constant(_) => "Constant" = PerBar::Constant(match replacing {
            Some(Value::PerBar(PerBar::Constant(base))) => *base,
            _ => 0.0,
        });
        PerBar::Data(_) => "Data" = PerBar::Data(match replacing {
            Some(Value::PerBar(PerBar::Data(data))) => *data,
            _ => FALLBACK_DATA,
        });
    }

    // A fraction of the pitch and a fixed width each hold one number, which a switch
    // between them carries over, so that the number the user set is kept.
    BarWidth as BarWidth (bar_width_choices, bar_width_label) replacing replacing {
        BarWidth::Pitch(_) => "Pitch" = match replacing {
            Some(Value::BarWidth(BarWidth::Pitch(w) | BarWidth::Constant(w))) => BarWidth::Pitch(*w),
            _ => BarWidth::default(),
        };
        BarWidth::Constant(_) => "Constant" = BarWidth::Constant(match replacing {
            Some(Value::BarWidth(BarWidth::Pitch(w) | BarWidth::Constant(w))) => *w,
            _ => FALLBACK_BAR_WIDTH,
        });
        BarWidth::Data(_) => "Data" = BarWidth::Data(match replacing {
            Some(Value::BarWidth(BarWidth::Data(data))) => *data,
            _ => FALLBACK_DATA,
        });
    }

    BarOffset as BarOffset (bar_offset_choices, bar_offset_label) replacing replacing {
        BarOffset::Widths(_) => "Widths" = BarOffset::Widths(match replacing {
            Some(Value::BarOffset(BarOffset::Widths(d) | BarOffset::Absolute(d))) => *d,
            _ => 0.0,
        });
        BarOffset::Absolute(_) => "Absolute" = BarOffset::Absolute(match replacing {
            Some(Value::BarOffset(BarOffset::Widths(d) | BarOffset::Absolute(d))) => *d,
            _ => 0.0,
        });
    }

    Bins as Bins (bins_choices, bins_label) replacing replacing {
        Bins::Count(_) => "Count" = Bins::Count(match replacing {
            Some(Value::Bins(Bins::Count(count))) => *count,
            _ => FALLBACK_BIN_COUNT,
        });
        Bins::Width(_) => "Width" = Bins::Width(match replacing {
            Some(Value::Bins(Bins::Width(width))) => *width,
            _ => FALLBACK_BAR_WIDTH,
        });
        Bins::Edges(_) => "Edges" = Bins::Edges(match replacing {
            Some(Value::Bins(Bins::Edges(edges))) => edges.clone(),
            _ => vec![FALLBACK_LIMITS.0, FALLBACK_LIMITS.1],
        });
        Bins::Rule(_) => "Rule" = Bins::Rule(match replacing {
            Some(Value::Bins(Bins::Rule(rule))) => *rule,
            _ => BinRule::Auto,
        });
    }

    // Both forms keep the values; the edges and the samples are different arrays (one
    // more edge than values, one sample per value), so neither is taken from the other.
    StairsData as StairsData (stairs_data_choices, stairs_data_label) replacing replacing {
        StairsData::Edges { .. } => "Between edges" = match replacing {
            Some(Value::StairsData(edges @ StairsData::Edges { .. })) => *edges,
            Some(Value::StairsData(StairsData::Samples { values, .. })) => StairsData::Edges {
                edges: FALLBACK_DATA,
                values: *values,
            },
            _ => StairsData::default(),
        };
        StairsData::Samples { .. } => "At samples" = match replacing {
            Some(Value::StairsData(samples @ StairsData::Samples { .. })) => *samples,
            Some(Value::StairsData(StairsData::Edges { values, .. })) => StairsData::Samples {
                positions: FALLBACK_DATA,
                values: *values,
                step: StepAt::default(),
            },
            _ => StairsData::Samples {
                positions: FALLBACK_DATA,
                values: FALLBACK_DATA,
                step: StepAt::default(),
            },
        };
    }

    CellEdges as CellEdges (cell_edges_choices, cell_edges_label) replacing replacing {
        CellEdges::Unit => "Unit" = CellEdges::Unit;
        CellEdges::Edges(_) => "Explicit edges" = CellEdges::Edges(match replacing {
            Some(Value::CellEdges(CellEdges::Edges(edges))) => *edges,
            _ => FALLBACK_DATA,
        });
    }

    LegendEntryColumns as LegendEntryColumns (legend_entry_columns_choices, legend_entry_columns_label) replacing replacing {
        LegendEntryColumns::Auto => "Automatic" = LegendEntryColumns::Auto;
        LegendEntryColumns::Count(_) => "Fixed number" = LegendEntryColumns::Count(match replacing {
            Some(Value::LegendEntryColumns(LegendEntryColumns::Count(count))) => *count,
            _ => FALLBACK_LEGEND_COLUMNS,
        });
    }
}

plain_choices! {
    Orientation as Orientation (orientation_choices, orientation_label) {
        Orientation::Vertical => "Vertical";
        Orientation::Horizontal => "Horizontal";
    }

    BinRule as BinRule (bin_rule_choices, bin_rule_label) {
        BinRule::Auto => "Automatic";
        BinRule::Sturges => "Sturges";
        BinRule::Scott => "Scott";
        BinRule::FreedmanDiaconis => "Freedman–Diaconis";
        BinRule::Sqrt => "Square root";
        BinRule::Integers => "Integers";
    }

    HistNorm as HistNorm (hist_norm_choices, hist_norm_label) {
        HistNorm::Count => "Count";
        HistNorm::Probability => "Probability";
        HistNorm::Percentage => "Percentage";
        HistNorm::CountDensity => "Count density";
        HistNorm::Density => "Density";
        HistNorm::CumulativeCount => "Cumulative count";
        HistNorm::Cdf => "Cumulative distribution";
    }

    StepAt as StepAt (step_at_choices, step_at_label) {
        StepAt::Pre => "At the earlier sample";
        StepAt::Post => "At the later sample";
        StepAt::Mid => "Midway";
    }

    Scale as Scale (scale_choices, scale_label) {
        Scale::Linear => "Linear";
        Scale::Log => "Logarithmic";
    }

    ColourScaleNorm as ColourScaleNorm (colour_scale_norm_choices, colour_scale_norm_label) {
        ColourScaleNorm::Linear => "Linear";
        ColourScaleNorm::Log => "Logarithmic";
    }

    ColourmapName as ColourmapName (colourmap_name_choices, colourmap_name_label) {
        ColourmapName::Viridis => "Viridis";
        ColourmapName::Cividis => "Cividis";
        ColourmapName::Magma => "Magma";
        ColourmapName::Inferno => "Inferno";
        ColourmapName::Plasma => "Plasma";
        ColourmapName::Coolwarm => "Coolwarm";
        ColourmapName::Grey => "Grey";
    }

    LegendLocation as LegendLocation (legend_location_choices, legend_location_label) {
        LegendLocation::NorthEast => "North east";
        LegendLocation::NorthWest => "North west";
        LegendLocation::SouthEast => "South east";
        LegendLocation::SouthWest => "South west";
        LegendLocation::North => "North";
        LegendLocation::South => "South";
        LegendLocation::East => "East";
        LegendLocation::West => "West";
        LegendLocation::Centre => "Centre";
        LegendLocation::Best => "Best";
    }

    PanelLocation as PanelLocation (panel_location_choices, panel_location_label) {
        PanelLocation::Centre => "Centre";
        PanelLocation::North => "North";
        PanelLocation::South => "South";
        PanelLocation::East => "East";
        PanelLocation::West => "West";
        PanelLocation::NorthEast => "North east";
        PanelLocation::NorthWest => "North west";
        PanelLocation::SouthEast => "South east";
        PanelLocation::SouthWest => "South west";
    }

    ColourbarOrientation as ColourbarOrientation (colourbar_orientation_choices, colourbar_orientation_label) {
        ColourbarOrientation::Vertical => "Vertical";
        ColourbarOrientation::Horizontal => "Horizontal";
    }

    InsideColourbarSide as InsideColourbarSide (inside_colourbar_side_choices, inside_colourbar_side_label) {
        InsideColourbarSide::South => "South";
        InsideColourbarSide::North => "North";
        InsideColourbarSide::East => "East";
        InsideColourbarSide::West => "West";
    }

    ColourbarTitlePlacement as ColourbarTitlePlacement (colourbar_title_placement_choices, colourbar_title_placement_label) {
        ColourbarTitlePlacement::Along => "Along";
        ColourbarTitlePlacement::Above => "Above";
    }

    LegendEntryOrder as LegendEntryOrder (legend_entry_order_choices, legend_entry_order_label) {
        LegendEntryOrder::ColumnMajor => "Column by column";
        LegendEntryOrder::RowMajor => "Row by row";
    }

    MarkerShape as MarkerShape (marker_shape_choices, marker_shape_label) {
        MarkerShape::Circle => "Circle";
        MarkerShape::Square => "Square";
        MarkerShape::Diamond => "Diamond";
        MarkerShape::TriangleUp => "Triangle up";
        MarkerShape::TriangleDown => "Triangle down";
        MarkerShape::Plus => "Plus";
        MarkerShape::Cross => "Cross";
        MarkerShape::Point => "Point";
        MarkerShape::VLine => "Vertical tick";
        MarkerShape::HLine => "Horizontal tick";
    }

    Coords as Coords (coords_choices, coords_label) {
        Coords::Data => "Data";
        Coords::AxesFraction => "Axes fraction";
    }

    DashStyle as DashStyle (dash_style_choices, dash_style_label) {
        DashStyle::Solid => "Solid";
        DashStyle::Dashed => "Dashed";
        DashStyle::Dotted => "Dotted";
        DashStyle::DashDot => "Dash-dot";
        DashStyle::DashDotDot => "Dash-dot-dot";
        DashStyle::LongDash => "Long dash";
    }

    PolarAngle as PolarAngle (polar_angle_choices, polar_angle_label) {
        PolarAngle::Elevation => "Elevation";
        PolarAngle::Inclination => "Inclination";
    }

    AxisSide as AxisSide (axis_side_choices, axis_side_label) {
        AxisSide::Low => "Low";
        AxisSide::Centre => "Centre";
        AxisSide::High => "High";
    }

    AspectAdjust as AspectAdjust (aspect_adjust_choices, aspect_adjust_label) {
        AspectAdjust::Box => "Shape the box";
        AspectAdjust::Limits => "Widen the limits";
    }

    TitleAlign as TitleAlign (title_align_choices, title_align_label) {
        TitleAlign::Centre => "Centre";
        TitleAlign::Left => "Left";
        TitleAlign::Right => "Right";
    }

    Interpreter as Interpreter (interpreter_choices, interpreter_label) {
        Interpreter::Latex => "LaTeX";
        Interpreter::None => "Plain";
    }

    FontSetId as FontSetId (font_set_id_choices, font_set_id_label) {
        FontSetId::StixTwo => "STIX Two";
    }

    Embolden as Embolden (embolden_choices, embolden_label) {
        Embolden::Regular => "Regular";
        Embolden::Medium => "Medium";
        Embolden::Semibold => "Semibold";
    }
}

/// The colour that a fixed colour takes from the value it replaces: the colour of a
/// fixed colour, of an out-of-range policy that paints one, or black.
fn replaced_colour(replacing: Option<&Value>) -> Colour {
    match replacing {
        Some(Value::ColourSpec(ColourSpec::Rgba { colour })) => *colour,
        Some(Value::OutOfRange(OutOfRange::Rgba { colour })) => *colour,
        _ => Colour::BLACK,
    }
}

/// The coordinate arrays that a grid takes from the grid it replaces, which both kinds
/// of grid have, or the fallback array for both.
fn replaced_grid(replacing: Option<&Value>) -> (NodeId, NodeId) {
    match replacing {
        Some(Value::Grid(Grid::Rectilinear { x, y } | Grid::Curvilinear { x, y })) => (*x, *y),
        _ => (FALLBACK_DATA, FALLBACK_DATA),
    }
}
