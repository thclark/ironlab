//! Conversions between the domain types and the wire types.
//!
//! Encoding is infallible and writes every field that has a value. Decoding merges
//! each present field onto the default of its context, as described in the
//! [module documentation](super), and fails on unknown enum values and on absent
//! values that have no default.

use std::collections::BTreeMap;

use crate::error::{IrError, ProtobufError};
use crate::wire as w;
use crate::{
    AngleUnits, Artist, Aspect, AspectAdjust, Axes, Axis, AxisLine, AxisLink, AxisSide, Bar,
    BarOffset, BarWidth, BinRule, Binning, Binning2d, Bins, CategoricalColourScale, Cell,
    CellEdges, CellGap, Cells, Colour, ColourCategory, ColourScale, ColourScaleKind,
    ColourScaleLevels, ColourScaleNorm, ColourScaleOutOfRange, ColourSpec, ColourbarOrientation,
    ColourbarTitlePlacement, Colourmap, ColourmapName, ContinuousColourScale, Contour,
    ContourPlacement, Coords, DEFAULT_BAR_ROWS, DashStyle, DataArray, Dimension,
    DiscreteColourScale, Edit, Embolden, Figure, FigureSize, FillStyle, FontSetId, Frame, Grid,
    GridLines, HistNorm, Image, ImagePlacement, ImagePlane, IndexedColourScale, InsideColourbar,
    InsideColourbarSide, InsideLegend, Interpreter, Key, Label, Legend, LegendEntries,
    LegendEntryColumns, LegendEntryLayout, LegendEntryOrder, LegendItem, LegendItemContent,
    LegendLocation, LegendSample, Levels, Limits, LineStyle, MarkerShape, MarkerStyle, NdArray,
    NdArrayElement, Node, NodeId, Orientation, OutOfRange, Panel, PanelColourbar, PanelContent,
    PanelLegend, PanelLocation, Parameter, PerBar, PixelRange, PolarAngle, PolarView, Projection,
    Provenance, Quiver, QuiverScale, ScalarImage, Scale, Series, SphericalView, Stairs, StairsData,
    StepAt, Surface, Text, TickLabelText, TickLabels, TickMarks, Ticks, TileLayout, Title,
    TitleAlign, TrackSize, Transaction, Value, Values, View3d,
};

type Result<T> = std::result::Result<T, ProtobufError>;

// ---------------------------------------------------------------------------------
// Nodes
// ---------------------------------------------------------------------------------

/// A domain type that is encoded as a wire message of its own.
///
/// Every kind of node, every kind of artist, [`Artist`] and [`Node`] implement it. The
/// implementations for [`Artist`] and [`Node`] are generated from the declaration of the
/// kinds of node, and set the variant of the wire oneof of the same name as the kind.
pub(crate) trait Encode {
    /// The wire message.
    type Message;

    /// Returns the wire message of the value.
    fn encode(&self) -> Self::Message;
}

/// A domain type that is decoded from a wire message of its own, as [`Encode`] encodes
/// it.
pub(crate) trait Decode: Sized {
    /// The wire message.
    type Message;

    /// Decodes the message at path `at`.
    fn decode(wire: Self::Message, at: &str) -> Result<Self>;

    /// Decodes the message held by the field `field` of the message at path `at`.
    fn decode_field(wire: Self::Message, at: &str, field: &str) -> Result<Self> {
        Self::decode(wire, &join(at, field))
    }
}

// ---------------------------------------------------------------------------------
// Enums
// ---------------------------------------------------------------------------------

/// A domain enum with a wire enum of the same variants.
trait WireEnum: Sized {
    /// Returns the number of the wire value of the same name.
    fn to_wire(self) -> i32;

    /// Returns the domain variant of a wire value: `Some(None)` for the unspecified
    /// value, and `None` for a number that the wire enum does not define.
    fn from_wire(number: i32) -> Option<Option<Self>>;
}

/// Implements [`WireEnum`] for a domain enum whose variants have the same names as the
/// values of a wire enum. Both matches are exhaustive, so a variant added to either
/// enum without the other does not compile.
macro_rules! wire_enum {
    ($($domain:ident => $wire:ident { $($variant:ident),+ $(,)? })*) => {$(
        impl WireEnum for $domain {
            fn to_wire(self) -> i32 {
                match self {
                    $($domain::$variant => w::$wire::$variant as i32,)+
                }
            }

            fn from_wire(number: i32) -> Option<Option<Self>> {
                match w::$wire::try_from(number).ok()? {
                    w::$wire::Unspecified => Some(None),
                    $(w::$wire::$variant => Some(Some($domain::$variant)),)+
                }
            }
        }
    )*};
}

wire_enum! {
    FontSetId => FontSetId { StixTwo }
    Embolden => Embolden { Regular, Medium, Semibold }
    Interpreter => Interpreter { Latex, None }
    Scale => Scale { Linear, Log }
    ColourmapName => ColourmapName { Viridis, Cividis, Magma, Inferno, Plasma, Coolwarm, Grey }
    ColourScaleNorm => ColourScaleNorm { Linear, Log }
    LegendLocation => LegendLocation {
        NorthEast, NorthWest, SouthEast, SouthWest, North, South, East, West, Centre, Best,
    }
    PanelLocation => PanelLocation {
        Centre, North, South, East, West, NorthEast, NorthWest, SouthEast, SouthWest,
    }
    LegendEntryOrder => LegendEntryOrder { ColumnMajor, RowMajor }
    ColourbarOrientation => ColourbarOrientation { Vertical, Horizontal }
    ColourbarTitlePlacement => ColourbarTitlePlacement { Along, Above }
    InsideColourbarSide => InsideColourbarSide { South, North, East, West }
    DashStyle => DashStyle { Solid, Dashed, Dotted, DashDot, DashDotDot, LongDash }
    AspectAdjust => AspectAdjust { Box, Limits }
    TitleAlign => TitleAlign { Centre, Left, Right }
    PolarAngle => PolarAngle { Elevation, Inclination }
    AxisSide => AxisSide { Low, Centre, High }
    MarkerShape => MarkerShape {
        Circle, Square, Diamond, TriangleUp, TriangleDown, Plus, Cross, Point, VLine, HLine,
    }
    Coords => Coords { Data, AxesFraction }
    Orientation => Orientation { Vertical, Horizontal }
    BinRule => BinRule { Auto, Sturges, Scott, FreedmanDiaconis, Sqrt, Integers }
    HistNorm => HistNorm {
        Count, Probability, Percentage, CountDensity, Density, CumulativeCount, Cdf,
    }
    StepAt => StepAt { Pre, Post, Mid }
    Dimension => Dimension { X, Y, Z }
    NdArrayElement => NdArrayElement { F64, U8 }
}

// ---------------------------------------------------------------------------------
// Encoding
// ---------------------------------------------------------------------------------

impl From<&Figure> for w::Figure {
    fn from(figure: &Figure) -> Self {
        w::Figure {
            schema_version: figure.schema_version.clone(),
            id: Some(figure.id.0),
            title: figure.title.as_ref().map(encode_title),
            size: Some(encode_figure_size(figure.size)),
            font_set: figure.font_set.to_wire(),
            font_size_pt: Some(figure.font_size_pt),
            embolden: figure.embolden.to_wire(),
            background: Some(encode_colour(figure.background)),
            layout: Some(encode_tile_layout(&figure.layout)),
            data: figure.data.iter().map(DataArray::encode).collect(),
            colour_scales: figure
                .colour_scales
                .iter()
                .map(ColourScale::encode)
                .collect(),
            axes: figure.axes.iter().map(Axes::encode).collect(),
            links: encode_links(&figure.links),
            provenance: Some(w::Provenance {
                ironlab_version: figure.provenance.ironlab_version.clone(),
                typesetter: figure.provenance.typesetter.clone(),
                typesetter_version: figure.provenance.typesetter_version.clone(),
                fonts: figure.provenance.fonts.clone(),
            }),
            // Both maps are ordered by name, so the entries are written in ascending order
            // of the UTF-8 bytes of the name.
            parameters: figure
                .parameters
                .iter()
                .map(|(name, parameter)| (name.clone(), encode_parameter(parameter)))
                .collect(),
            // Tags are a sequence rather than a map, so they are written in the order the
            // figure carries them rather than sorted; that order is part of the figure's value.
            tags: figure.tags.clone(),
            panels: figure.panels.iter().map(Panel::encode).collect(),
        }
    }
}

impl Encode for DataArray {
    type Message = w::DataArray;

    fn encode(&self) -> w::DataArray {
        w::DataArray {
            id: Some(self.id.0),
            array: Some(encode_array(&self.array)),
            name: self.name.clone(),
        }
    }
}

/// Encodes an array, writing its element explicitly and its values in the payload of
/// that element only, so that a reader never finds two candidate payloads.
fn encode_array(array: &NdArray) -> w::NdArray {
    let (values, u8_values) = match &array.values {
        Values::F64(values) => (values.clone(), Vec::new()),
        Values::U8(values) => (Vec::new(), values.clone()),
    };
    w::NdArray {
        shape: array.shape.iter().map(|&len| len as u64).collect(),
        values,
        element: array.element().to_wire(),
        u8_values,
    }
}

fn encode_figure_size(size: FigureSize) -> w::FigureSize {
    w::FigureSize {
        width_mm: Some(size.width_mm),
        height_mm: Some(size.height_mm),
    }
}

fn encode_tile_layout(layout: &TileLayout) -> w::TileLayout {
    w::TileLayout {
        rows: Some(layout.rows),
        cols: Some(layout.cols),
        row_weights: layout
            .row_weights
            .iter()
            .map(|&size| encode_track_size(size))
            .collect(),
        col_weights: layout
            .col_weights
            .iter()
            .map(|&size| encode_track_size(size))
            .collect(),
    }
}

fn encode_track_size(size: TrackSize) -> w::TrackSize {
    let kind = match size {
        TrackSize::Weight(weight) => w::TrackSizeKind::Weight(w::TrackSizeWeight {
            weight: Some(weight),
        }),
        TrackSize::Fit => w::TrackSizeKind::Fit(w::TrackSizeFit {}),
    };
    w::TrackSize { kind: Some(kind) }
}

fn encode_links(links: &[AxisLink]) -> Vec<w::AxisLink> {
    links
        .iter()
        .map(|link| w::AxisLink {
            dimension: link.dimension.to_wire(),
            axes: link.axes.iter().map(|id| id.0).collect(),
        })
        .collect()
}

fn encode_parameter(parameter: &Parameter) -> w::Parameter {
    let kind = match parameter {
        Parameter::Bool(value) => w::ParameterKind::Bool(w::ParameterBool {
            value: Some(*value),
        }),
        Parameter::Integer(value) => w::ParameterKind::Integer(w::ParameterInteger {
            value: Some(*value),
        }),
        Parameter::Number(value) => w::ParameterKind::Number(w::ParameterNumber {
            value: Some(*value),
        }),
        Parameter::String(value) => w::ParameterKind::String(w::ParameterString {
            value: value.clone(),
        }),
    };
    w::Parameter { kind: Some(kind) }
}

fn encode_text(text: &Text) -> w::Text {
    w::Text {
        content: text.content.clone(),
        interpreter: text.interpreter.to_wire(),
    }
}

fn encode_title(title: &Title) -> w::Title {
    w::Title {
        visible: Some(title.visible),
        text: Some(encode_text(&title.text)),
        align: title.align.to_wire(),
    }
}

fn encode_label(label: &Label) -> w::Label {
    w::Label {
        visible: Some(label.visible),
        text: Some(encode_text(&label.text)),
    }
}

fn encode_colour(colour: Colour) -> w::Colour {
    w::Colour {
        r: colour.r,
        g: colour.g,
        b: colour.b,
        a: colour.a,
    }
}

fn encode_colour_spec(spec: ColourSpec) -> w::ColourSpec {
    let kind = match spec {
        ColourSpec::Auto => w::ColourSpecKind::Auto(w::ColourSpecAuto {}),
        ColourSpec::Rgba { colour } => w::ColourSpecKind::Rgba(w::ColourSpecRgba {
            colour: Some(encode_colour(colour)),
        }),
        ColourSpec::Colourmapped => w::ColourSpecKind::Colourmapped(w::ColourSpecColourmapped {}),
    };
    w::ColourSpec { kind: Some(kind) }
}

fn encode_line_style(style: LineStyle) -> w::LineStyle {
    w::LineStyle {
        visible: Some(style.visible),
        colour: Some(encode_colour_spec(style.colour)),
        width_pt: Some(style.width_pt),
        dash: style.dash.to_wire(),
        opacity: Some(style.opacity),
    }
}

fn encode_fill_style(style: FillStyle) -> w::FillStyle {
    w::FillStyle {
        visible: Some(style.visible),
        colour: Some(encode_colour_spec(style.colour)),
        opacity: Some(style.opacity),
    }
}

fn encode_marker_style(style: MarkerStyle) -> w::MarkerStyle {
    w::MarkerStyle {
        visible: Some(style.visible),
        shape: style.shape.to_wire(),
        size_pt: Some(style.size_pt),
        face: Some(encode_fill_style(style.face)),
        edge: Some(encode_line_style(style.edge)),
    }
}

fn encode_limits(limits: Limits) -> w::Limits {
    let kind = match limits {
        Limits::Auto => w::LimitsKind::Auto(w::LimitsAuto {}),
        Limits::Manual { min, max } => w::LimitsKind::Manual(w::LimitsManual {
            min: Some(min),
            max: Some(max),
        }),
    };
    w::Limits { kind: Some(kind) }
}

fn encode_ticks(ticks: &Ticks) -> w::Ticks {
    let kind = match ticks {
        Ticks::Auto => w::TicksKind::Auto(w::TicksAuto {}),
        Ticks::Step { step, origin } => w::TicksKind::Step(w::TicksStep {
            step: Some(*step),
            origin: Some(*origin),
        }),
        Ticks::Values(values) => w::TicksKind::Values(w::TicksValues {
            values: values.clone(),
        }),
    };
    w::Ticks { kind: Some(kind) }
}

fn encode_tick_labels(labels: &TickLabels) -> w::TickLabels {
    w::TickLabels {
        visible: Some(labels.visible),
        text: Some(encode_tick_label_text(&labels.text)),
        angle_deg: Some(labels.angle_deg),
    }
}

fn encode_tick_label_text(text: &TickLabelText) -> w::TickLabelText {
    let kind = match text {
        TickLabelText::Auto => w::TickLabelTextKind::Auto(w::TickLabelTextAuto {}),
        TickLabelText::Custom { labels: texts } => {
            w::TickLabelTextKind::Custom(w::TickLabelTextCustom {
                labels: texts.iter().map(encode_text).collect(),
            })
        }
    };
    w::TickLabelText { kind: Some(kind) }
}

fn encode_axis_line(line: AxisLine) -> w::AxisLine {
    w::AxisLine {
        visible: Some(line.visible),
    }
}

fn encode_tick_marks(marks: TickMarks) -> w::TickMarks {
    w::TickMarks {
        visible: Some(marks.visible),
    }
}

fn encode_frame(frame: Frame) -> w::Frame {
    w::Frame {
        visible: Some(frame.visible),
    }
}

fn encode_grid_lines(grid: GridLines) -> w::GridLines {
    w::GridLines {
        visible: Some(grid.visible),
    }
}

fn encode_axis(axis: &Axis) -> w::Axis {
    w::Axis {
        label: axis.label.as_ref().map(encode_label),
        scale: axis.scale.to_wire(),
        limits: Some(encode_limits(axis.limits)),
        grid: Some(encode_grid_lines(axis.grid)),
        line: Some(encode_axis_line(axis.line)),
        tick_marks: Some(encode_tick_marks(axis.tick_marks)),
        reverse: Some(axis.reverse),
        ticks: Some(encode_ticks(&axis.ticks)),
        tick_labels: Some(encode_tick_labels(&axis.tick_labels)),
        visible: Some(axis.visible),
        side: axis.side.to_wire(),
    }
}

fn encode_view3d(view: View3d) -> w::View3d {
    w::View3d {
        azimuth_deg: Some(view.azimuth_deg),
        elevation_deg: Some(view.elevation_deg),
        zoom: Some(view.zoom),
        pan_x: Some(view.pan_x),
        pan_y: Some(view.pan_y),
    }
}

fn encode_projection(projection: Projection) -> w::Projection {
    let kind = match projection {
        Projection::TwoD => w::ProjectionKind::TwoD(w::ProjectionTwoD {}),
        Projection::ThreeD { view3d } => w::ProjectionKind::ThreeD(w::ProjectionThreeD {
            view3d: Some(encode_view3d(view3d)),
        }),
        Projection::Polar { polar } => w::ProjectionKind::Polar(w::ProjectionPolar {
            polar: Some(encode_polar_view(polar)),
        }),
        Projection::Cylindrical { view3d, polar } => {
            w::ProjectionKind::Cylindrical(w::ProjectionCylindrical {
                view3d: Some(encode_view3d(view3d)),
                polar: Some(encode_polar_view(polar)),
            })
        }
        Projection::Spherical { view3d, spherical } => {
            w::ProjectionKind::Spherical(w::ProjectionSpherical {
                view3d: Some(encode_view3d(view3d)),
                spherical: Some(encode_spherical_view(spherical)),
            })
        }
    };
    w::Projection { kind: Some(kind) }
}

fn encode_angle_units(units: AngleUnits) -> w::AngleUnits {
    let kind = match units {
        AngleUnits::Degrees => w::AngleUnitsKind::Degrees(w::AngleUnitsDegrees {}),
        AngleUnits::Radians => w::AngleUnitsKind::Radians(w::AngleUnitsRadians {}),
        AngleUnits::PerTurn(value) => w::AngleUnitsKind::PerTurn(w::AngleUnitsPerTurn {
            per_turn: Some(value),
        }),
    };
    w::AngleUnits { kind: Some(kind) }
}

fn encode_polar_view(view: PolarView) -> w::PolarView {
    w::PolarView {
        angle_units: Some(encode_angle_units(view.angle_units)),
        zero_deg: Some(view.zero_deg),
        hole: Some(view.hole),
        radial_axis_angle: view.radial_axis_angle,
    }
}

fn encode_spherical_view(view: SphericalView) -> w::SphericalView {
    w::SphericalView {
        angle_units: Some(encode_angle_units(view.angle_units)),
        polar_angle: view.polar_angle.to_wire(),
    }
}

fn encode_cell(cell: Cell) -> w::Cell {
    w::Cell {
        row: Some(cell.row),
        col: Some(cell.col),
        row_span: Some(cell.row_span),
        col_span: Some(cell.col_span),
    }
}

fn encode_legend(legend: &Legend) -> w::Legend {
    let kind = match legend {
        Legend::Inside(inside) => w::LegendKind::Inside(w::LegendInside {
            inside: Some(encode_inside_legend(inside)),
        }),
        Legend::Panel(panel) => w::LegendKind::Panel(w::LegendPanel {
            panel: Some(panel.0),
        }),
    };
    w::Legend { kind: Some(kind) }
}

fn encode_inside_legend(legend: &InsideLegend) -> w::InsideLegend {
    w::InsideLegend {
        visible: Some(legend.visible),
        location: legend.location.to_wire(),
        frame: Some(encode_frame(legend.frame)),
        layout: Some(encode_legend_entry_layout(legend.layout)),
        entries: Some(encode_legend_entries(&legend.entries)),
    }
}

impl Encode for Panel {
    type Message = w::Panel;

    fn encode(&self) -> w::Panel {
        w::Panel {
            id: Some(self.id.0),
            cell: Some(encode_cell(self.cell)),
            visible: Some(self.visible),
            location: self.location.to_wire(),
            content: Some(encode_panel_content(&self.content)),
            title: self.title.as_ref().map(encode_title),
        }
    }
}

fn encode_panel_content(content: &PanelContent) -> w::PanelContent {
    let kind = match content {
        PanelContent::Legend(legend) => w::PanelContentKind::Legend(w::PanelContentLegend {
            legend: Some(encode_panel_legend(legend)),
        }),
        PanelContent::Colourbar(colourbar) => {
            w::PanelContentKind::Colourbar(w::PanelContentColourbar {
                colourbar: Some(encode_panel_colourbar(*colourbar)),
            })
        }
    };
    w::PanelContent { kind: Some(kind) }
}

fn encode_panel_legend(legend: &PanelLegend) -> w::PanelLegend {
    w::PanelLegend {
        frame: Some(encode_frame(legend.frame)),
        layout: Some(encode_legend_entry_layout(legend.layout)),
        entries: Some(encode_legend_entries(&legend.entries)),
    }
}

fn encode_legend_entries(entries: &LegendEntries) -> w::LegendEntries {
    let kind = match entries {
        LegendEntries::Auto => w::LegendEntriesKind::Auto(w::LegendEntriesAuto {}),
        LegendEntries::Explicit(items) => {
            w::LegendEntriesKind::Explicit(w::LegendEntriesExplicit {
                items: items.iter().map(encode_legend_item).collect(),
            })
        }
    };
    w::LegendEntries { kind: Some(kind) }
}

fn encode_legend_item(item: &LegendItem) -> w::LegendItem {
    let kind = match &item.content {
        LegendItemContent::Artist(artist) => {
            w::LegendItemContentKind::Artist(w::LegendItemContentArtist {
                artist: Some(artist.0),
            })
        }
        LegendItemContent::Custom { label, sample } => {
            w::LegendItemContentKind::Custom(w::LegendItemContentCustom {
                label: Some(encode_text(label)),
                sample: Some(encode_legend_sample(*sample)),
            })
        }
        LegendItemContent::ColourScale {
            colour_scale: scale,
            rows,
        } => w::LegendItemContentKind::ColourScale(w::LegendItemContentColourScale {
            colour_scale: Some(scale.0),
            rows: Some(*rows),
        }),
    };
    w::LegendItem {
        content: Some(w::LegendItemContent { kind: Some(kind) }),
        full_row: Some(item.full_row),
    }
}

fn encode_legend_sample(sample: LegendSample) -> w::LegendSample {
    let kind = match sample {
        LegendSample::Line { line, marker } => w::LegendSampleKind::Line(w::LegendSampleLine {
            line: Some(encode_line_style(line)),
            marker: Some(encode_marker_style(marker)),
        }),
        LegendSample::Swatch { colour } => w::LegendSampleKind::Swatch(w::LegendSampleSwatch {
            colour: Some(encode_colour(colour)),
        }),
    };
    w::LegendSample { kind: Some(kind) }
}

fn encode_legend_entry_layout(layout: LegendEntryLayout) -> w::LegendEntryLayout {
    w::LegendEntryLayout {
        columns: Some(encode_legend_entry_columns(layout.columns)),
        order: layout.order.to_wire(),
    }
}

fn encode_legend_entry_columns(columns: LegendEntryColumns) -> w::LegendEntryColumns {
    let kind = match columns {
        LegendEntryColumns::Auto => w::LegendEntryColumnsKind::Auto(w::LegendEntryColumnsAuto {}),
        LegendEntryColumns::Count(count) => {
            w::LegendEntryColumnsKind::Count(w::LegendEntryColumnsCount { count: Some(count) })
        }
    };
    w::LegendEntryColumns { kind: Some(kind) }
}

impl Encode for Axes {
    type Message = w::Axes;

    fn encode(&self) -> w::Axes {
        w::Axes {
            id: Some(self.id.0),
            cell: Some(encode_cell(self.cell)),
            projection: Some(encode_projection(self.projection)),
            title: self.title.as_ref().map(encode_title),
            x: Some(encode_axis(&self.x)),
            y: Some(encode_axis(&self.y)),
            z: Some(encode_axis(&self.z)),
            frame: Some(encode_frame(self.frame)),
            legend: self.legend.as_ref().map(encode_legend),
            artists: self.artists.iter().map(Artist::encode).collect(),
            aspect: Some(encode_aspect(self.aspect)),
            aspect_adjust: self.aspect_adjust.to_wire(),
            colourbar: self.colourbar.map(encode_inside_colourbar),
        }
    }
}

fn encode_inside_colourbar(colourbar: InsideColourbar) -> w::InsideColourbar {
    w::InsideColourbar {
        visible: Some(colourbar.visible),
        colour_scale: Some(colourbar.colour_scale.0),
        side: colourbar.side.to_wire(),
        length: Some(colourbar.length),
        title_placement: colourbar.title_placement.to_wire(),
    }
}

fn encode_panel_colourbar(colourbar: PanelColourbar) -> w::PanelColourbar {
    w::PanelColourbar {
        colour_scale: Some(colourbar.colour_scale.0),
        orientation: colourbar.orientation.to_wire(),
        length: colourbar.length,
        title_placement: colourbar.title_placement.to_wire(),
    }
}

fn encode_aspect(aspect: Aspect) -> w::Aspect {
    let kind = match aspect {
        Aspect::Auto => w::AspectKind::Auto(w::AspectAuto {}),
        Aspect::Equal => w::AspectKind::Equal(w::AspectEqual {}),
        Aspect::Ratio { y, z } => w::AspectKind::Ratio(w::AspectRatio {
            y: Some(y),
            z: Some(z),
        }),
    };
    w::Aspect { kind: Some(kind) }
}

fn encode_grid(grid: Grid) -> w::Grid {
    let kind = match grid {
        Grid::Rectilinear { x, y } => w::GridKind::Rectilinear(w::GridRectilinear {
            x: Some(x.0),
            y: Some(y.0),
        }),
        Grid::Curvilinear { x, y } => w::GridKind::Curvilinear(w::GridCurvilinear {
            x: Some(x.0),
            y: Some(y.0),
        }),
    };
    w::Grid { kind: Some(kind) }
}

fn encode_levels(levels: &Levels) -> w::Levels {
    let kind = match levels {
        Levels::Auto { count } => w::LevelsKind::Auto(w::LevelsAuto {
            count: Some(*count),
        }),
        Levels::Explicit { values } => w::LevelsKind::Explicit(w::LevelsExplicit {
            values: values.clone(),
        }),
    };
    w::Levels { kind: Some(kind) }
}

fn encode_contour_placement(placement: ContourPlacement) -> w::ContourPlacement {
    let kind = match placement {
        ContourPlacement::Plane { z } => {
            w::ContourPlacementKind::Plane(w::ContourPlacementPlane { z })
        }
        ContourPlacement::AtLevel => {
            w::ContourPlacementKind::AtLevel(w::ContourPlacementAtLevel {})
        }
    };
    w::ContourPlacement { kind: Some(kind) }
}

fn encode_quiver_scale(scale: QuiverScale) -> w::QuiverScale {
    let kind = match scale {
        QuiverScale::Auto => w::QuiverScaleKind::Auto(w::QuiverScaleAuto {}),
        QuiverScale::Factor { value } => {
            w::QuiverScaleKind::Factor(w::QuiverScaleFactor { value: Some(value) })
        }
        QuiverScale::Off => w::QuiverScaleKind::Off(w::QuiverScaleOff {}),
    };
    w::QuiverScale { kind: Some(kind) }
}

fn encode_pixel_range(range: PixelRange) -> w::PixelRange {
    w::PixelRange {
        first: Some(range.first),
        last: Some(range.last),
    }
}

fn encode_image_plane(plane: ImagePlane) -> w::ImagePlane {
    let kind = match plane {
        ImagePlane::Xy { z } => w::ImagePlaneKind::Xy(w::ImagePlaneXy { z }),
        ImagePlane::Xz { y } => w::ImagePlaneKind::Xz(w::ImagePlaneXz { y }),
        ImagePlane::Yz { x } => w::ImagePlaneKind::Yz(w::ImagePlaneYz { x }),
    };
    w::ImagePlane { kind: Some(kind) }
}

/// Encodes the placement of an image, writing an absent pixel range as absent rather
/// than as a range of zeros, which would move the image.
fn encode_image_placement(placement: ImagePlacement) -> w::ImagePlacement {
    w::ImagePlacement {
        plane: Some(encode_image_plane(placement.plane)),
        columns: placement.columns.map(encode_pixel_range),
        rows: placement.rows.map(encode_pixel_range),
    }
}

fn encode_out_of_range(policy: OutOfRange) -> w::OutOfRange {
    let kind = match policy {
        OutOfRange::Strict => w::OutOfRangeKind::Strict(w::OutOfRangeStrict {}),
        OutOfRange::Transparent => w::OutOfRangeKind::Transparent(w::OutOfRangeTransparent {}),
        OutOfRange::Clamp => w::OutOfRangeKind::Clamp(w::OutOfRangeClamp {}),
        OutOfRange::Rgba { colour } => w::OutOfRangeKind::Rgba(w::OutOfRangeRgba {
            colour: Some(encode_colour(colour)),
        }),
    };
    w::OutOfRange { kind: Some(kind) }
}

impl Encode for Series {
    type Message = w::Series;

    fn encode(&self) -> w::Series {
        w::Series {
            id: Some(self.id.0),
            label: self.label.as_ref().map(encode_label),
            visible: Some(self.visible),
            x: Some(self.x.0),
            y: Some(self.y.0),
            z: self.z.map(|id| id.0),
            line: Some(encode_line_style(self.line)),
            marker: Some(encode_marker_style(self.marker)),
            size_pt: self.size_pt.map(|id| id.0),
            colour: self.colour.map(|id| id.0),
            colour_scale: self.colour_scale.map(|id| id.0),
            x_coords: self.x_coords.to_wire(),
            y_coords: self.y_coords.to_wire(),
            clip: Some(self.clip),
            base: self.base,
            fill: Some(encode_fill_style(self.fill)),
        }
    }
}

impl Encode for Contour {
    type Message = w::Contour;

    fn encode(&self) -> w::Contour {
        w::Contour {
            id: Some(self.id.0),
            label: self.label.as_ref().map(encode_label),
            visible: Some(self.visible),
            grid: Some(encode_grid(self.grid)),
            z: Some(self.z.0),
            levels: self.levels.as_ref().map(encode_levels),
            fill: Some(encode_fill_style(self.fill)),
            placement: Some(encode_contour_placement(self.placement)),
            line: Some(encode_line_style(self.line)),
            colour_scale: self.colour_scale.map(|id| id.0),
        }
    }
}

impl Encode for Quiver {
    type Message = w::Quiver;

    fn encode(&self) -> w::Quiver {
        w::Quiver {
            id: Some(self.id.0),
            label: self.label.as_ref().map(encode_label),
            visible: Some(self.visible),
            x: Some(self.x.0),
            y: Some(self.y.0),
            z: self.z.map(|id| id.0),
            u: Some(self.u.0),
            v: Some(self.v.0),
            w: self.w.map(|id| id.0),
            scale: Some(encode_quiver_scale(self.scale)),
            line: Some(encode_line_style(self.line)),
            head_fraction: Some(self.head_fraction),
        }
    }
}

impl Encode for Surface {
    type Message = w::Surface;

    fn encode(&self) -> w::Surface {
        w::Surface {
            id: Some(self.id.0),
            label: self.label.as_ref().map(encode_label),
            visible: Some(self.visible),
            grid: Some(encode_grid(self.grid)),
            z: Some(self.z.0),
            colour: self.colour.map(|id| id.0),
            face: Some(encode_fill_style(self.face)),
            edge: Some(encode_line_style(self.edge)),
            face_alpha: self.face_alpha.map(|id| id.0),
            edge_alpha: self.edge_alpha.map(|id| id.0),
            colour_scale: self.colour_scale.map(|id| id.0),
        }
    }
}

impl Encode for Image {
    type Message = w::Image;

    fn encode(&self) -> w::Image {
        w::Image {
            id: Some(self.id.0),
            label: self.label.as_ref().map(encode_label),
            visible: Some(self.visible),
            pixels: Some(self.pixels.0),
            placement: Some(encode_image_placement(self.placement)),
            opacity: Some(self.opacity),
        }
    }
}

impl Encode for ScalarImage {
    type Message = w::ScalarImage;

    fn encode(&self) -> w::ScalarImage {
        w::ScalarImage {
            id: Some(self.id.0),
            label: self.label.as_ref().map(encode_label),
            visible: Some(self.visible),
            values: Some(self.values.0),
            colour_scale: self.colour_scale.map(|id| id.0),
            placement: Some(encode_image_placement(self.placement)),
            alpha: self.alpha.map(|id| id.0),
            opacity: Some(self.opacity),
        }
    }
}

impl Encode for Bar {
    type Message = w::Bar;

    fn encode(&self) -> w::Bar {
        w::Bar {
            id: Some(self.id.0),
            label: self.label.as_ref().map(encode_label),
            visible: Some(self.visible),
            orientation: self.orientation.to_wire(),
            positions: Some(self.positions.0),
            values: Some(self.values.0),
            base: Some(encode_per_bar(self.base)),
            width: Some(encode_bar_width(self.width)),
            offset: Some(encode_bar_offset(self.offset)),
            face: Some(encode_fill_style(self.face)),
            colour: self.colour.map(|id| id.0),
            colour_scale: self.colour_scale.map(|id| id.0),
            edge: Some(encode_line_style(self.edge)),
            margin: Some(self.margin),
            binning: self.binning.as_ref().map(encode_binning),
        }
    }
}

fn encode_per_bar(base: PerBar) -> w::PerBar {
    let kind = match base {
        PerBar::Constant(constant) => w::PerBarKind::Constant(w::PerBarConstant {
            constant: Some(constant),
        }),
        PerBar::Data(data) => w::PerBarKind::Data(w::PerBarData { data: Some(data.0) }),
    };
    w::PerBar { kind: Some(kind) }
}

fn encode_bar_width(width: BarWidth) -> w::BarWidth {
    let kind = match width {
        BarWidth::Pitch(pitch) => w::BarWidthKind::Pitch(w::BarWidthPitch { pitch: Some(pitch) }),
        BarWidth::Constant(constant) => w::BarWidthKind::Constant(w::BarWidthConstant {
            constant: Some(constant),
        }),
        BarWidth::Data(data) => w::BarWidthKind::Data(w::BarWidthData { data: Some(data.0) }),
    };
    w::BarWidth { kind: Some(kind) }
}

fn encode_bar_offset(offset: BarOffset) -> w::BarOffset {
    let kind = match offset {
        BarOffset::Widths(widths) => w::BarOffsetKind::Widths(w::BarOffsetWidths {
            widths: Some(widths),
        }),
        BarOffset::Absolute(absolute) => w::BarOffsetKind::Absolute(w::BarOffsetAbsolute {
            absolute: Some(absolute),
        }),
    };
    w::BarOffset { kind: Some(kind) }
}

fn encode_bins(bins: &Bins) -> w::Bins {
    let kind = match bins {
        Bins::Count(count) => w::BinsKind::Count(w::BinsCount {
            count: Some(*count),
        }),
        Bins::Width(width) => w::BinsKind::Width(w::BinsWidth {
            width: Some(*width),
        }),
        Bins::Edges(edges) => w::BinsKind::Edges(w::BinsEdges {
            edges: edges.clone(),
        }),
        Bins::Rule(rule) => w::BinsKind::Rule(w::BinsRule {
            rule: rule.to_wire(),
        }),
    };
    w::Bins { kind: Some(kind) }
}

fn encode_bin_range(range: Option<[f64; 2]>) -> Option<w::BinRange> {
    range.map(|[low, high]| w::BinRange {
        low: Some(low),
        high: Some(high),
    })
}

fn encode_binning(binning: &Binning) -> w::Binning {
    w::Binning {
        bins: Some(encode_bins(&binning.bins)),
        range: encode_bin_range(binning.range),
        normalisation: binning.normalisation.to_wire(),
        total: Some(binning.total),
        excluded_non_finite: Some(binning.excluded_non_finite),
        excluded_out_of_range: Some(binning.excluded_out_of_range),
        edges: Some(binning.edges.0),
    }
}

fn encode_binning_2d(binning: &Binning2d) -> w::Binning2d {
    w::Binning2d {
        x_bins: Some(encode_bins(&binning.x_bins)),
        y_bins: Some(encode_bins(&binning.y_bins)),
        x_range: encode_bin_range(binning.x_range),
        y_range: encode_bin_range(binning.y_range),
        normalisation: binning.normalisation.to_wire(),
        min_count: binning.min_count,
        total: Some(binning.total),
        excluded_non_finite: Some(binning.excluded_non_finite),
        excluded_out_of_range: Some(binning.excluded_out_of_range),
        x_edges: Some(binning.x_edges.0),
        y_edges: Some(binning.y_edges.0),
    }
}

impl Encode for Stairs {
    type Message = w::Stairs;

    fn encode(&self) -> w::Stairs {
        w::Stairs {
            id: Some(self.id.0),
            label: self.label.as_ref().map(encode_label),
            visible: Some(self.visible),
            orientation: self.orientation.to_wire(),
            data: Some(encode_stairs_data(self.data)),
            base: self.base,
            line: Some(encode_line_style(self.line)),
            fill: Some(encode_fill_style(self.fill)),
            binning: self.binning.as_ref().map(encode_binning),
        }
    }
}

fn encode_stairs_data(data: StairsData) -> w::StairsData {
    let kind = match data {
        StairsData::Edges { edges, values } => w::StairsDataKind::Edges(w::StairsDataEdges {
            edges: Some(edges.0),
            values: Some(values.0),
        }),
        StairsData::Samples {
            positions: x,
            values,
            step,
        } => w::StairsDataKind::Samples(w::StairsDataSamples {
            positions: Some(x.0),
            values: Some(values.0),
            step: step.to_wire(),
        }),
    };
    w::StairsData { kind: Some(kind) }
}

impl Encode for Cells {
    type Message = w::Cells;

    fn encode(&self) -> w::Cells {
        w::Cells {
            id: Some(self.id.0),
            label: self.label.as_ref().map(encode_label),
            visible: Some(self.visible),
            values: Some(self.values.0),
            columns: Some(encode_cell_edges(self.columns)),
            rows: Some(encode_cell_edges(self.rows)),
            gap: Some(encode_cell_gap(self.gap)),
            face: Some(encode_fill_style(self.face)),
            edge: Some(encode_line_style(self.edge)),
            colour_scale: self.colour_scale.map(|id| id.0),
            alpha: self.alpha.map(|id| id.0),
            binning: self.binning.as_ref().map(encode_binning_2d),
        }
    }
}

fn encode_cell_edges(edges: CellEdges) -> w::CellEdges {
    let kind = match edges {
        CellEdges::Unit => w::CellEdgesKind::Unit(w::CellEdgesUnit {}),
        CellEdges::Edges(edges) => w::CellEdgesKind::Edges(w::CellEdgesEdges {
            edges: Some(edges.0),
        }),
    };
    w::CellEdges { kind: Some(kind) }
}

fn encode_cell_gap(gap: CellGap) -> w::CellGap {
    w::CellGap {
        x: Some(gap.x),
        y: Some(gap.y),
    }
}

impl Encode for ColourScale {
    type Message = w::ColourScale;

    fn encode(&self) -> w::ColourScale {
        w::ColourScale {
            id: Some(self.id.0),
            title: self.title.as_ref().map(encode_title),
            kind: Some(encode_colour_scale_kind(&self.kind)),
            non_finite: Some(encode_colour_scale_out_of_range(&self.non_finite)),
        }
    }
}

fn encode_colour_scale_out_of_range(category: &ColourScaleOutOfRange) -> w::ColourScaleOutOfRange {
    w::ColourScaleOutOfRange {
        policy: Some(encode_out_of_range(category.policy)),
        key: Some(encode_key(&category.key)),
    }
}

fn encode_key(key: &Key) -> w::Key {
    w::Key {
        visible: Some(key.visible),
        label: key.label.as_ref().map(encode_text),
    }
}

fn encode_colour_scale_kind(kind: &ColourScaleKind) -> w::ColourScaleKind {
    let kind = match kind {
        ColourScaleKind::Continuous(scale) => {
            w::ColourScaleKindKind::Continuous(w::ColourScaleKindContinuous {
                continuous: Some(encode_continuous_colour_scale(scale)),
            })
        }
        ColourScaleKind::Discrete(scale) => {
            w::ColourScaleKindKind::Discrete(w::ColourScaleKindDiscrete {
                discrete: Some(encode_discrete_colour_scale(scale)),
            })
        }
        ColourScaleKind::Indexed(scale) => {
            w::ColourScaleKindKind::Indexed(w::ColourScaleKindIndexed {
                indexed: Some(encode_indexed_colour_scale(scale)),
            })
        }
        ColourScaleKind::Categorical(scale) => {
            w::ColourScaleKindKind::Categorical(w::ColourScaleKindCategorical {
                categorical: Some(encode_categorical_colour_scale(scale)),
            })
        }
    };
    w::ColourScaleKind { kind: Some(kind) }
}

fn encode_continuous_colour_scale(scale: &ContinuousColourScale) -> w::ContinuousColourScale {
    w::ContinuousColourScale {
        colourmap: Some(encode_colourmap(&scale.colourmap)),
        limits: Some(encode_limits(scale.limits)),
        norm: scale.norm.to_wire(),
        below: Some(encode_colour_scale_out_of_range(&scale.below)),
        above: Some(encode_colour_scale_out_of_range(&scale.above)),
        ticks: Some(encode_ticks(&scale.ticks)),
        tick_labels: Some(encode_tick_labels(&scale.tick_labels)),
    }
}

fn encode_discrete_colour_scale(scale: &DiscreteColourScale) -> w::DiscreteColourScale {
    w::DiscreteColourScale {
        colourmap: Some(encode_colourmap(&scale.colourmap)),
        levels: Some(encode_colour_scale_levels(&scale.levels)),
        norm: scale.norm.to_wire(),
        below: Some(encode_colour_scale_out_of_range(&scale.below)),
        above: Some(encode_colour_scale_out_of_range(&scale.above)),
        ticks: Some(encode_ticks(&scale.ticks)),
        tick_labels: Some(encode_tick_labels(&scale.tick_labels)),
    }
}

fn encode_indexed_colour_scale(scale: &IndexedColourScale) -> w::IndexedColourScale {
    w::IndexedColourScale {
        colours: scale
            .colours
            .iter()
            .map(|&colour| encode_colour(colour))
            .collect(),
        outside: Some(encode_colour_scale_out_of_range(&scale.outside)),
        ticks: Some(encode_ticks(&scale.ticks)),
        tick_labels: Some(encode_tick_labels(&scale.tick_labels)),
    }
}

fn encode_categorical_colour_scale(scale: &CategoricalColourScale) -> w::CategoricalColourScale {
    w::CategoricalColourScale {
        categories: scale
            .categories
            .iter()
            .map(|category| w::ColourCategory {
                colour: Some(encode_colour(category.colour)),
                label: Some(encode_text(&category.label)),
            })
            .collect(),
        outside: Some(encode_colour_scale_out_of_range(&scale.outside)),
    }
}

fn encode_colourmap(colourmap: &Colourmap) -> w::Colourmap {
    let kind = match colourmap {
        Colourmap::Named { name, reverse } => w::ColourmapKind::Named(w::ColourmapNamed {
            name: name.to_wire(),
            reverse: Some(*reverse),
        }),
        Colourmap::Listed { colours } => w::ColourmapKind::Listed(w::ColourmapListed {
            colours: colours
                .iter()
                .map(|&colour| encode_colour(colour))
                .collect(),
        }),
    };
    w::Colourmap { kind: Some(kind) }
}

fn encode_colour_scale_levels(levels: &ColourScaleLevels) -> w::ColourScaleLevels {
    let kind = match levels {
        ColourScaleLevels::Auto { count, limits } => {
            w::ColourScaleLevelsKind::Auto(w::ColourScaleLevelsAuto {
                count: Some(*count),
                limits: Some(encode_limits(*limits)),
            })
        }
        ColourScaleLevels::Explicit { values } => {
            w::ColourScaleLevelsKind::Explicit(w::ColourScaleLevelsExplicit {
                values: values.clone(),
            })
        }
    };
    w::ColourScaleLevels { kind: Some(kind) }
}

// ---------------------------------------------------------------------------------
// Decoding
// ---------------------------------------------------------------------------------

impl TryFrom<w::Figure> for Figure {
    type Error = IrError;

    fn try_from(wire: w::Figure) -> std::result::Result<Self, Self::Error> {
        Ok(decode_figure(wire)?)
    }
}

/// Returns the path of a field within the message at path `at`, which is empty for the
/// figure.
fn join(at: &str, field: &str) -> String {
    if at.is_empty() {
        field.to_owned()
    } else {
        format!("{at}.{field}")
    }
}

/// Returns a value that has no default, or reports it as missing.
pub(crate) fn required<T>(value: Option<T>, at: &str, field: &str) -> Result<T> {
    value.ok_or_else(|| ProtobufError::MissingField {
        field: join(at, field),
    })
}

/// Returns the identifier of a node, which has no default.
fn node_id(value: Option<u64>, at: &str) -> Result<NodeId> {
    required(value, at, "id").map(NodeId)
}

/// Returns a reference to a node, such as the data array of an artist, which has no
/// default.
fn reference(value: Option<u64>, at: &str, field: &str) -> Result<NodeId> {
    required(value, at, field).map(NodeId)
}

/// Decodes an enum value, taking `default` for the unspecified value, or reporting the
/// unspecified value as missing when there is no default.
fn decode_enum<E: WireEnum>(number: i32, default: Option<E>, at: &str, field: &str) -> Result<E> {
    match E::from_wire(number) {
        Some(Some(value)) => Ok(value),
        Some(None) => default.ok_or_else(|| ProtobufError::MissingField {
            field: join(at, field),
        }),
        None => Err(ProtobufError::UnknownEnumValue {
            field: join(at, field),
            value: number,
        }),
    }
}

fn decode_figure(wire: w::Figure) -> Result<Figure> {
    let default = Figure::default();
    let provenance = wire.provenance.unwrap_or_default();
    let data = wire
        .data
        .into_iter()
        .enumerate()
        .map(|(i, data)| DataArray::decode(data, &format!("data[{i}]")))
        .collect::<Result<Vec<_>>>()?;
    let colour_scales = wire
        .colour_scales
        .into_iter()
        .enumerate()
        .map(|(i, scale)| ColourScale::decode(scale, &format!("colour_scales[{i}]")))
        .collect::<Result<Vec<_>>>()?;
    let axes = wire
        .axes
        .into_iter()
        .enumerate()
        .map(|(i, axes)| Axes::decode(axes, &format!("axes[{i}]")))
        .collect::<Result<Vec<_>>>()?;
    let panels = wire
        .panels
        .into_iter()
        .enumerate()
        .map(|(i, panel)| Panel::decode(panel, &format!("panels[{i}]")))
        .collect::<Result<Vec<_>>>()?;
    let links = decode_links(wire.links, "")?;
    let parameters = wire
        .parameters
        .into_iter()
        .map(|(name, parameter)| {
            let parameter = decode_parameter(parameter, &format!("parameters[{name:?}]"))?;
            Ok((name, parameter))
        })
        .collect::<Result<BTreeMap<_, _>>>()?;
    Ok(Figure {
        schema_version: wire.schema_version,
        id: node_id(wire.id, "")?,
        title: decode_optional_title(wire.title, TitleAlign::Centre, "")?,
        size: wire.size.map_or(default.size, decode_figure_size),
        font_set: decode_enum(wire.font_set, Some(default.font_set), "", "font_set")?,
        font_size_pt: wire.font_size_pt.unwrap_or(default.font_size_pt),
        embolden: decode_enum(wire.embolden, Some(default.embolden), "", "embolden")?,
        background: wire.background.map_or(default.background, decode_colour),
        layout: wire
            .layout
            .map(|layout| decode_tile_layout(layout, "layout"))
            .transpose()?
            .unwrap_or(default.layout),
        data,
        colour_scales,
        axes,
        panels,
        links,
        provenance: Provenance {
            ironlab_version: provenance.ironlab_version,
            typesetter: provenance.typesetter,
            typesetter_version: provenance.typesetter_version,
            fonts: provenance.fonts,
        },
        parameters,
        tags: wire.tags,
        id_allocator: default.id_allocator,
    })
}

/// Decodes the axis links of a figure, whose dimensions have no default.
fn decode_links(wire: Vec<w::AxisLink>, at: &str) -> Result<Vec<AxisLink>> {
    wire.into_iter()
        .enumerate()
        .map(|(i, link)| {
            let at = join(at, &format!("links[{i}]"));
            Ok(AxisLink {
                dimension: decode_enum(link.dimension, None, &at, "dimension")?,
                axes: link.axes.into_iter().map(NodeId).collect(),
            })
        })
        .collect()
}

/// Decodes a parameter, whose kind and value have no default.
fn decode_parameter(wire: w::Parameter, at: &str) -> Result<Parameter> {
    Ok(match required(wire.kind, at, "kind")? {
        w::ParameterKind::Bool(bool) => {
            Parameter::Bool(required(bool.value, &join(at, "bool_value"), "value")?)
        }
        w::ParameterKind::Integer(integer) => Parameter::Integer(required(
            integer.value,
            &join(at, "integer_value"),
            "value",
        )?),
        w::ParameterKind::Number(number) => {
            Parameter::Number(required(number.value, &join(at, "number_value"), "value")?)
        }
        w::ParameterKind::String(string) => Parameter::String(string.value),
    })
}

/// Decodes an array, taking an unspecified element as floating-point values and
/// refusing values in the payload of the other element.
fn decode_array(wire: w::NdArray, at: &str) -> Result<NdArray> {
    let shape = wire
        .shape
        .into_iter()
        .map(|len| {
            usize::try_from(len).map_err(|_| ProtobufError::InvalidValue {
                field: join(at, "shape"),
                reason: format!("the dimension {len} exceeds the address space"),
            })
        })
        .collect::<Result<Vec<_>>>()?;
    let element = decode_enum(wire.element, Some(NdArrayElement::F64), at, "element")?;
    let values = match element {
        NdArrayElement::F64 if wire.u8_values.is_empty() => Values::F64(wire.values),
        NdArrayElement::U8 if wire.values.is_empty() => Values::U8(wire.u8_values),
        NdArrayElement::F64 => {
            return Err(ProtobufError::InvalidValue {
                field: join(at, "u8_values"),
                reason: format!(
                    "the element of the array is f64, whose values belong in `values`, \
                     but `u8_values` holds {} bytes",
                    wire.u8_values.len()
                ),
            });
        }
        NdArrayElement::U8 => {
            return Err(ProtobufError::InvalidValue {
                field: join(at, "values"),
                reason: format!(
                    "the element of the array is u8, whose values belong in `u8_values`, \
                     but `values` holds {} doubles",
                    wire.values.len()
                ),
            });
        }
    };
    Ok(NdArray { shape, values })
}

fn decode_figure_size(wire: w::FigureSize) -> FigureSize {
    let default = FigureSize::default();
    FigureSize {
        width_mm: wire.width_mm.unwrap_or(default.width_mm),
        height_mm: wire.height_mm.unwrap_or(default.height_mm),
    }
}

fn decode_tile_layout(wire: w::TileLayout, at: &str) -> Result<TileLayout> {
    let default = TileLayout::default();
    let sizes = |list: Vec<w::TrackSize>, field: &str| -> Result<Vec<TrackSize>> {
        list.into_iter()
            .enumerate()
            .map(|(i, size)| decode_track_size(size, &join(at, &format!("{field}[{i}]"))))
            .collect()
    };
    Ok(TileLayout {
        rows: wire.rows.unwrap_or(default.rows),
        cols: wire.cols.unwrap_or(default.cols),
        row_weights: sizes(wire.row_weights, "row_weights")?,
        col_weights: sizes(wire.col_weights, "col_weights")?,
    })
}

/// Decodes the size of a row or column, which is a weight of one when unset.
fn decode_track_size(wire: w::TrackSize, at: &str) -> Result<TrackSize> {
    Ok(match wire.kind {
        None => TrackSize::default(),
        Some(w::TrackSizeKind::Weight(weight)) => {
            TrackSize::Weight(required(weight.weight, &join(at, "weight"), "weight")?)
        }
        Some(w::TrackSizeKind::Fit(_)) => TrackSize::Fit,
    })
}

fn decode_cell(wire: w::Cell) -> Cell {
    let default = Cell::default();
    Cell {
        row: wire.row.unwrap_or(default.row),
        col: wire.col.unwrap_or(default.col),
        row_span: wire.row_span.unwrap_or(default.row_span),
        col_span: wire.col_span.unwrap_or(default.col_span),
    }
}

fn decode_view3d(wire: w::View3d) -> View3d {
    let default = View3d::default();
    View3d {
        azimuth_deg: wire.azimuth_deg.unwrap_or(default.azimuth_deg),
        elevation_deg: wire.elevation_deg.unwrap_or(default.elevation_deg),
        zoom: wire.zoom.unwrap_or(default.zoom),
        pan_x: wire.pan_x.unwrap_or(default.pan_x),
        pan_y: wire.pan_y.unwrap_or(default.pan_y),
    }
}

fn decode_legend(wire: w::Legend, at: &str) -> Result<Legend> {
    Ok(match wire.kind {
        None => Legend::default(),
        Some(w::LegendKind::Inside(inside)) => Legend::Inside(match inside.inside {
            None => InsideLegend::default(),
            Some(legend) => decode_inside_legend(legend, &join(at, "inside.inside"))?,
        }),
        Some(w::LegendKind::Panel(panel)) => {
            Legend::Panel(NodeId(required(panel.panel, &join(at, "panel"), "panel")?))
        }
    })
}

fn decode_inside_legend(wire: w::InsideLegend, at: &str) -> Result<InsideLegend> {
    let default = InsideLegend::default();
    Ok(InsideLegend {
        visible: wire.visible.unwrap_or(default.visible),
        location: decode_enum(wire.location, Some(default.location), at, "location")?,
        frame: decode_frame(wire.frame),
        layout: decode_legend_entry_layout(wire.layout, default.layout, &join(at, "layout"))?,
        entries: decode_legend_entries(wire.entries, &join(at, "entries"))?,
    })
}

/// Decodes a data array, whose identifier and array have no default.
impl Decode for DataArray {
    type Message = w::DataArray;

    fn decode(wire: w::DataArray, at: &str) -> Result<Self> {
        Ok(DataArray {
            id: node_id(wire.id, at)?,
            name: wire.name,
            array: decode_array(required(wire.array, at, "array")?, &join(at, "array"))?,
        })
    }
}

impl Decode for Panel {
    type Message = w::Panel;

    fn decode(wire: w::Panel, at: &str) -> Result<Self> {
        Ok(Panel {
            id: node_id(wire.id, at)?,
            cell: wire.cell.map_or(Cell::default(), decode_cell),
            visible: wire.visible.unwrap_or(true),
            location: decode_enum(
                wire.location,
                Some(PanelLocation::default()),
                at,
                "location",
            )?,
            title: decode_optional_title(wire.title, Panel::TITLE_ALIGN, at)?,
            content: decode_panel_content(wire.content, &join(at, "content"))?,
        })
    }
}

/// Decodes the content of a panel, which has no default: a legend is no likelier than
/// any other key.
fn decode_panel_content(wire: Option<w::PanelContent>, at: &str) -> Result<PanelContent> {
    let content = wire.ok_or_else(|| ProtobufError::MissingField {
        field: at.to_owned(),
    })?;
    Ok(match required(content.kind, at, "kind")? {
        w::PanelContentKind::Legend(legend) => {
            let at = join(at, "legend");
            PanelContent::Legend(match legend.legend {
                Some(legend) => decode_panel_legend(legend, &join(&at, "legend"))?,
                None => PanelLegend::default(),
            })
        }
        w::PanelContentKind::Colourbar(content) => {
            let at = join(at, "colourbar");
            let colourbar = required(content.colourbar, &at, "colourbar")?;
            PanelContent::Colourbar(decode_panel_colourbar(colourbar, &join(&at, "colourbar"))?)
        }
    })
}

/// Decodes the colourbar content of a panel, which must name its scale.
fn decode_panel_colourbar(wire: w::PanelColourbar, at: &str) -> Result<PanelColourbar> {
    Ok(PanelColourbar {
        colour_scale: reference(wire.colour_scale, at, "colour_scale")?,
        orientation: decode_enum(
            wire.orientation,
            Some(ColourbarOrientation::default()),
            at,
            "orientation",
        )?,
        length: wire.length,
        title_placement: decode_enum(
            wire.title_placement,
            Some(ColourbarTitlePlacement::default()),
            at,
            "title_placement",
        )?,
    })
}

/// Decodes the colourbar inside an axes, which must name its scale.
fn decode_inside_colourbar(wire: w::InsideColourbar, at: &str) -> Result<InsideColourbar> {
    let default = InsideColourbar::default();
    Ok(InsideColourbar {
        visible: wire.visible.unwrap_or(default.visible),
        colour_scale: reference(wire.colour_scale, at, "colour_scale")?,
        side: decode_enum(wire.side, Some(default.side), at, "side")?,
        length: wire.length.unwrap_or(default.length),
        title_placement: decode_enum(
            wire.title_placement,
            Some(default.title_placement),
            at,
            "title_placement",
        )?,
    })
}

/// Decodes the legend content of a panel onto the defaults of a panel's legend.
fn decode_panel_legend(wire: w::PanelLegend, at: &str) -> Result<PanelLegend> {
    let default = PanelLegend::default();
    Ok(PanelLegend {
        frame: decode_frame(wire.frame),
        layout: decode_legend_entry_layout(wire.layout, default.layout, &join(at, "layout"))?,
        entries: decode_legend_entries(wire.entries, &join(at, "entries"))?,
    })
}

/// Decodes the entries of a legend, which are automatic when absent or unset.
fn decode_legend_entries(wire: Option<w::LegendEntries>, at: &str) -> Result<LegendEntries> {
    Ok(match wire.and_then(|entries| entries.kind) {
        None | Some(w::LegendEntriesKind::Auto(_)) => LegendEntries::Auto,
        Some(w::LegendEntriesKind::Explicit(explicit)) => {
            let at = join(at, "explicit_items");
            LegendEntries::Explicit(
                explicit
                    .items
                    .into_iter()
                    .enumerate()
                    .map(|(i, item)| decode_legend_item(item, &join(&at, &format!("items[{i}]"))))
                    .collect::<Result<_>>()?,
            )
        }
    })
}

/// Decodes an item of an explicit list of legend entries, whose content has no default.
fn decode_legend_item(wire: w::LegendItem, at: &str) -> Result<LegendItem> {
    let content = required(wire.content.and_then(|content| content.kind), at, "content")?;
    let content =
        match content {
            w::LegendItemContentKind::Artist(artist) => LegendItemContent::Artist(NodeId(
                required(artist.artist, &join(at, "content.artist"), "artist")?,
            )),
            w::LegendItemContentKind::Custom(custom) => {
                let at = join(at, "content.custom");
                LegendItemContent::Custom {
                    label: custom
                        .label
                        .map(|label| decode_text(label, &join(&at, "label")))
                        .transpose()?
                        .unwrap_or_default(),
                    sample: decode_legend_sample(custom.sample, &at)?,
                }
            }
            w::LegendItemContentKind::ColourScale(scale) => LegendItemContent::ColourScale {
                colour_scale: NodeId(required(
                    scale.colour_scale,
                    &join(at, "content.colour_scale"),
                    "colour_scale",
                )?),
                rows: scale.rows.unwrap_or(DEFAULT_BAR_ROWS),
            },
        };
    Ok(LegendItem {
        content,
        full_row: wire.full_row.unwrap_or(false),
    })
}

/// Decodes the sample of a legend item, which has no default.
fn decode_legend_sample(wire: Option<w::LegendSample>, at: &str) -> Result<LegendSample> {
    let kind = required(wire.and_then(|sample| sample.kind), at, "sample")?;
    let at = join(at, "sample");
    Ok(match kind {
        w::LegendSampleKind::Line(line) => {
            let at = join(&at, "line");
            LegendSample::Line {
                line: decode_line_style(line.line, LineStyle::default(), &join(&at, "line"))?,
                marker: decode_marker_style(
                    line.marker,
                    MarkerStyle::default(),
                    &join(&at, "marker"),
                )?,
            }
        }
        w::LegendSampleKind::Swatch(swatch) => LegendSample::Swatch {
            colour: swatch.colour.map(decode_colour).unwrap_or_default(),
        },
    })
}

/// Decodes the layout of the entries of a legend, whose absent parts take the parts of
/// the default layout of its context.
fn decode_legend_entry_layout(
    wire: Option<w::LegendEntryLayout>,
    default: LegendEntryLayout,
    at: &str,
) -> Result<LegendEntryLayout> {
    let wire = wire.unwrap_or_default();
    Ok(LegendEntryLayout {
        columns: decode_legend_entry_columns(wire.columns, default.columns, &join(at, "columns"))?,
        order: decode_enum(wire.order, Some(default.order), at, "order")?,
    })
}

/// Decodes a number of legend columns; a fixed number has no default.
fn decode_legend_entry_columns(
    wire: Option<w::LegendEntryColumns>,
    default: LegendEntryColumns,
    at: &str,
) -> Result<LegendEntryColumns> {
    Ok(match wire.and_then(|columns| columns.kind) {
        None => default,
        Some(w::LegendEntryColumnsKind::Auto(_)) => LegendEntryColumns::Auto,
        Some(w::LegendEntryColumnsKind::Count(count)) => {
            LegendEntryColumns::Count(required(count.count, &join(at, "count"), "count")?)
        }
    })
}

fn decode_text(wire: w::Text, at: &str) -> Result<Text> {
    Ok(Text {
        content: wire.content,
        interpreter: decode_enum(
            wire.interpreter,
            Some(Interpreter::default()),
            at,
            "interpreter",
        )?,
    })
}

/// Decodes a title, whose unspecified alignment is `align`: the alignment of a new title
/// of the node that holds it.
fn decode_title(wire: w::Title, align: TitleAlign, at: &str) -> Result<Title> {
    Ok(Title {
        visible: wire.visible.unwrap_or(true),
        text: decode_text(required(wire.text, at, "text")?, &join(at, "text"))?,
        align: decode_enum(wire.align, Some(align), at, "align")?,
    })
}

/// Decodes the optional title of the node at `at`.
fn decode_optional_title(
    wire: Option<w::Title>,
    align: TitleAlign,
    at: &str,
) -> Result<Option<Title>> {
    wire.map(|title| decode_title(title, align, &join(at, "title")))
        .transpose()
}

fn decode_label(wire: w::Label, at: &str) -> Result<Label> {
    Ok(Label {
        visible: wire.visible.unwrap_or(true),
        text: decode_text(required(wire.text, at, "text")?, &join(at, "text"))?,
    })
}

/// Decodes the optional label of the artist or axis at `at`.
fn decode_optional_label(wire: Option<w::Label>, at: &str) -> Result<Option<Label>> {
    wire.map(|label| decode_label(label, &join(at, "label")))
        .transpose()
}

fn decode_colour(wire: w::Colour) -> Colour {
    Colour::rgba(wire.r, wire.g, wire.b, wire.a)
}

fn decode_colour_spec(wire: Option<w::ColourSpec>, default: ColourSpec) -> ColourSpec {
    match wire.and_then(|spec| spec.kind) {
        None => default,
        Some(w::ColourSpecKind::Auto(_)) => ColourSpec::Auto,
        Some(w::ColourSpecKind::Rgba(rgba)) => ColourSpec::Rgba {
            colour: rgba.colour.map(decode_colour).unwrap_or_default(),
        },
        Some(w::ColourSpecKind::Colourmapped(_)) => ColourSpec::Colourmapped,
    }
}

fn decode_line_style(
    wire: Option<w::LineStyle>,
    default: LineStyle,
    at: &str,
) -> Result<LineStyle> {
    let wire = wire.unwrap_or_default();
    Ok(LineStyle {
        visible: wire.visible.unwrap_or(default.visible),
        colour: decode_colour_spec(wire.colour, default.colour),
        width_pt: wire.width_pt.unwrap_or(default.width_pt),
        dash: decode_enum(wire.dash, Some(default.dash), at, "dash")?,
        opacity: wire.opacity.unwrap_or(default.opacity),
    })
}

fn decode_fill_style(wire: Option<w::FillStyle>, default: FillStyle) -> FillStyle {
    let wire = wire.unwrap_or_default();
    FillStyle {
        visible: wire.visible.unwrap_or(default.visible),
        colour: decode_colour_spec(wire.colour, default.colour),
        opacity: wire.opacity.unwrap_or(default.opacity),
    }
}

fn decode_marker_style(
    wire: Option<w::MarkerStyle>,
    default: MarkerStyle,
    at: &str,
) -> Result<MarkerStyle> {
    let wire = wire.unwrap_or_default();
    Ok(MarkerStyle {
        visible: wire.visible.unwrap_or(default.visible),
        shape: decode_enum(wire.shape, Some(default.shape), at, "shape")?,
        size_pt: wire.size_pt.unwrap_or(default.size_pt),
        face: decode_fill_style(wire.face, default.face),
        edge: decode_line_style(wire.edge, default.edge, &join(at, "edge"))?,
    })
}

fn decode_limits(wire: Option<w::Limits>, default: Limits, at: &str) -> Result<Limits> {
    Ok(match wire.and_then(|limits| limits.kind) {
        None => default,
        Some(w::LimitsKind::Auto(_)) => Limits::Auto,
        Some(w::LimitsKind::Manual(manual)) => {
            let at = join(at, "manual");
            Limits::Manual {
                min: required(manual.min, &at, "min")?,
                max: required(manual.max, &at, "max")?,
            }
        }
    })
}

fn decode_aspect(wire: Option<w::Aspect>, at: &str) -> Result<Aspect> {
    Ok(match wire.and_then(|aspect| aspect.kind) {
        None => Aspect::default(),
        Some(w::AspectKind::Auto(_)) => Aspect::Auto,
        Some(w::AspectKind::Equal(_)) => Aspect::Equal,
        Some(w::AspectKind::Ratio(ratio)) => {
            let at = join(at, "ratio");
            Aspect::Ratio {
                y: required(ratio.y, &at, "y")?,
                z: required(ratio.z, &at, "z")?,
            }
        }
    })
}

fn decode_ticks(wire: Option<w::Ticks>, at: &str) -> Result<Ticks> {
    Ok(match wire.and_then(|ticks| ticks.kind) {
        None => Ticks::default(),
        Some(w::TicksKind::Auto(_)) => Ticks::Auto,
        Some(w::TicksKind::Step(step)) => {
            let at = join(at, "step");
            Ticks::Step {
                step: required(step.step, &at, "step")?,
                origin: required(step.origin, &at, "origin")?,
            }
        }
        Some(w::TicksKind::Values(values)) => Ticks::Values(values.values),
    })
}

fn decode_tick_labels(wire: Option<w::TickLabels>, at: &str) -> Result<TickLabels> {
    let default = TickLabels::default();
    let Some(wire) = wire else {
        return Ok(default);
    };
    Ok(TickLabels {
        visible: wire.visible.unwrap_or(default.visible),
        text: decode_tick_label_text(wire.text, &join(at, "text"))?,
        angle_deg: wire.angle_deg.unwrap_or(default.angle_deg),
    })
}

fn decode_tick_label_text(wire: Option<w::TickLabelText>, at: &str) -> Result<TickLabelText> {
    Ok(match wire.and_then(|labels| labels.kind) {
        None => TickLabelText::default(),
        Some(w::TickLabelTextKind::Auto(_)) => TickLabelText::Auto,
        Some(w::TickLabelTextKind::Custom(text)) => {
            let at = join(at, "custom");
            TickLabelText::Custom {
                labels: text
                    .labels
                    .into_iter()
                    .enumerate()
                    .map(|(i, label)| decode_text(label, &join(&at, &format!("labels[{i}]"))))
                    .collect::<Result<Vec<Text>>>()?,
            }
        }
    })
}

fn decode_axis_line(wire: Option<w::AxisLine>) -> AxisLine {
    let default = AxisLine::default();
    AxisLine {
        visible: wire
            .and_then(|line| line.visible)
            .unwrap_or(default.visible),
    }
}

fn decode_tick_marks(wire: Option<w::TickMarks>) -> TickMarks {
    let default = TickMarks::default();
    TickMarks {
        visible: wire
            .and_then(|marks| marks.visible)
            .unwrap_or(default.visible),
    }
}

fn decode_frame(wire: Option<w::Frame>) -> Frame {
    let default = Frame::default();
    Frame {
        visible: wire
            .and_then(|frame| frame.visible)
            .unwrap_or(default.visible),
    }
}

fn decode_grid_lines(wire: Option<w::GridLines>) -> GridLines {
    let default = GridLines::default();
    GridLines {
        visible: wire
            .and_then(|grid| grid.visible)
            .unwrap_or(default.visible),
    }
}

fn decode_axis(wire: Option<w::Axis>, at: &str) -> Result<Axis> {
    let default = Axis::default();
    let wire = wire.unwrap_or_default();
    Ok(Axis {
        label: decode_optional_label(wire.label, at)?,
        scale: decode_enum(wire.scale, Some(default.scale), at, "scale")?,
        limits: decode_limits(wire.limits, default.limits, &join(at, "limits"))?,
        reverse: wire.reverse.unwrap_or(default.reverse),
        ticks: decode_ticks(wire.ticks, &join(at, "ticks"))?,
        tick_labels: decode_tick_labels(wire.tick_labels, &join(at, "tick_labels"))?,
        grid: decode_grid_lines(wire.grid),
        line: decode_axis_line(wire.line),
        tick_marks: decode_tick_marks(wire.tick_marks),
        visible: wire.visible.unwrap_or(default.visible),
        side: decode_enum(wire.side, Some(default.side), at, "side")?,
    })
}

fn decode_projection(
    wire: Option<w::Projection>,
    default: Projection,
    at: &str,
) -> Result<Projection> {
    Ok(match wire.and_then(|projection| projection.kind) {
        None => default,
        Some(w::ProjectionKind::TwoD(_)) => Projection::TwoD,
        Some(w::ProjectionKind::ThreeD(three_d)) => Projection::ThreeD {
            view3d: decode_view3d(three_d.view3d.unwrap_or_default()),
        },
        Some(w::ProjectionKind::Polar(polar)) => Projection::Polar {
            polar: decode_polar_view(polar.polar.unwrap_or_default(), &join(at, "polar.polar"))?,
        },
        Some(w::ProjectionKind::Cylindrical(cylindrical)) => Projection::Cylindrical {
            view3d: decode_view3d(cylindrical.view3d.unwrap_or_default()),
            polar: decode_polar_view(
                cylindrical.polar.unwrap_or_default(),
                &join(at, "cylindrical.polar"),
            )?,
        },
        Some(w::ProjectionKind::Spherical(spherical)) => Projection::Spherical {
            view3d: decode_view3d(spherical.view3d.unwrap_or_default()),
            spherical: decode_spherical_view(
                spherical.spherical.unwrap_or_default(),
                &join(at, "spherical.spherical"),
            )?,
        },
    })
}

fn decode_angle_units(wire: Option<w::AngleUnits>, at: &str) -> Result<AngleUnits> {
    Ok(match wire.and_then(|units| units.kind) {
        None => AngleUnits::default(),
        Some(w::AngleUnitsKind::Degrees(_)) => AngleUnits::Degrees,
        Some(w::AngleUnitsKind::Radians(_)) => AngleUnits::Radians,
        Some(w::AngleUnitsKind::PerTurn(per_turn)) => AngleUnits::PerTurn(required(
            per_turn.per_turn,
            &join(at, "per_turn"),
            "per_turn",
        )?),
    })
}

fn decode_polar_view(wire: w::PolarView, at: &str) -> Result<PolarView> {
    let default = PolarView::default();
    Ok(PolarView {
        angle_units: decode_angle_units(wire.angle_units, &join(at, "angle_units"))?,
        zero_deg: wire.zero_deg.unwrap_or(default.zero_deg),
        hole: wire.hole.unwrap_or(default.hole),
        radial_axis_angle: wire.radial_axis_angle,
    })
}

fn decode_spherical_view(wire: w::SphericalView, at: &str) -> Result<SphericalView> {
    let default = SphericalView::default();
    Ok(SphericalView {
        angle_units: decode_angle_units(wire.angle_units, &join(at, "angle_units"))?,
        polar_angle: decode_enum(
            wire.polar_angle,
            Some(default.polar_angle),
            at,
            "polar_angle",
        )?,
    })
}

impl Decode for Axes {
    type Message = w::Axes;

    fn decode(wire: w::Axes, at: &str) -> Result<Self> {
        let default = Axes::default();
        let legend = wire
            .legend
            .map(|legend| decode_legend(legend, &join(at, "legend")))
            .transpose()?;
        let artists = wire
            .artists
            .into_iter()
            .enumerate()
            .map(|(i, artist)| Artist::decode(artist, &format!("{at}.artists[{i}]")))
            .collect::<Result<Vec<_>>>()?;
        Ok(Axes {
            id: node_id(wire.id, at)?,
            cell: wire.cell.map_or(default.cell, decode_cell),
            projection: decode_projection(
                wire.projection,
                default.projection,
                &join(at, "projection"),
            )?,
            title: decode_optional_title(wire.title, TitleAlign::Centre, at)?,
            aspect: decode_aspect(wire.aspect, &join(at, "aspect"))?,
            aspect_adjust: decode_enum(
                wire.aspect_adjust,
                Some(default.aspect_adjust),
                at,
                "aspect_adjust",
            )?,
            x: decode_axis(wire.x, &join(at, "x"))?,
            y: decode_axis(wire.y, &join(at, "y"))?,
            z: decode_axis(wire.z, &join(at, "z"))?,
            colourbar: wire
                .colourbar
                .map(|colourbar| decode_inside_colourbar(colourbar, &join(at, "colourbar")))
                .transpose()?,
            frame: decode_frame(wire.frame),
            legend,
            artists,
        })
    }
}

impl Decode for Series {
    type Message = w::Series;

    fn decode(wire: w::Series, at: &str) -> Result<Self> {
        let default = Series::default();
        Ok(Series {
            id: node_id(wire.id, at)?,
            label: decode_optional_label(wire.label, at)?,
            visible: wire.visible.unwrap_or(default.visible),
            x: reference(wire.x, at, "x")?,
            y: reference(wire.y, at, "y")?,
            z: wire.z.map(NodeId),
            line: decode_line_style(wire.line, default.line, &join(at, "line"))?,
            marker: decode_marker_style(wire.marker, default.marker, &join(at, "marker"))?,
            size_pt: wire.size_pt.map(NodeId),
            colour: wire.colour.map(NodeId),
            colour_scale: wire.colour_scale.map(NodeId),
            x_coords: decode_enum(wire.x_coords, Some(default.x_coords), at, "x_coords")?,
            y_coords: decode_enum(wire.y_coords, Some(default.y_coords), at, "y_coords")?,
            clip: wire.clip.unwrap_or(default.clip),
            base: wire.base,
            fill: decode_fill_style(wire.fill, default.fill),
        })
    }
}

/// Decodes the levels of a contour.
fn decode_levels(wire: Option<w::Levels>) -> Levels {
    match wire.and_then(|levels| levels.kind) {
        None => Levels::default(),
        Some(w::LevelsKind::Auto(auto)) => {
            let Levels::Auto { count } = Levels::default() else {
                unreachable!("the default levels are automatic");
            };
            Levels::Auto {
                count: auto.count.unwrap_or(count),
            }
        }
        Some(w::LevelsKind::Explicit(explicit)) => Levels::Explicit {
            values: explicit.values,
        },
    }
}

/// Decodes the placement of a contour.
fn decode_contour_placement(wire: Option<w::ContourPlacement>) -> ContourPlacement {
    match wire.and_then(|placement| placement.kind) {
        None => ContourPlacement::default(),
        Some(w::ContourPlacementKind::Plane(plane)) => ContourPlacement::Plane { z: plane.z },
        Some(w::ContourPlacementKind::AtLevel(_)) => ContourPlacement::AtLevel,
    }
}

/// Decodes the scaling of quiver arrows; `at` is the path of the scaling itself.
fn decode_quiver_scale(wire: Option<w::QuiverScale>, at: &str) -> Result<QuiverScale> {
    Ok(match wire.and_then(|scale| scale.kind) {
        None => QuiverScale::default(),
        Some(w::QuiverScaleKind::Auto(_)) => QuiverScale::Auto,
        Some(w::QuiverScaleKind::Factor(factor)) => QuiverScale::Factor {
            value: required(factor.value, at, "factor.value")?,
        },
        Some(w::QuiverScaleKind::Off(_)) => QuiverScale::Off,
    })
}

/// Decodes the grid of a contour or surface, which has no default; `at` is the path of
/// the grid itself.
fn decode_grid(wire: Option<w::Grid>, at: &str) -> Result<Grid> {
    let wire = wire.ok_or_else(|| ProtobufError::MissingField {
        field: at.to_owned(),
    })?;
    Ok(match required(wire.kind, at, "kind")? {
        w::GridKind::Rectilinear(grid) => {
            let at = join(at, "rectilinear");
            Grid::Rectilinear {
                x: reference(grid.x, &at, "x")?,
                y: reference(grid.y, &at, "y")?,
            }
        }
        w::GridKind::Curvilinear(grid) => {
            let at = join(at, "curvilinear");
            Grid::Curvilinear {
                x: reference(grid.x, &at, "x")?,
                y: reference(grid.y, &at, "y")?,
            }
        }
    })
}

impl Decode for Contour {
    type Message = w::Contour;

    fn decode(wire: w::Contour, at: &str) -> Result<Self> {
        let default = Contour::default();
        let levels = wire.levels.map(|levels| decode_levels(Some(levels)));
        let placement = decode_contour_placement(wire.placement);
        Ok(Contour {
            id: node_id(wire.id, at)?,
            label: decode_optional_label(wire.label, at)?,
            visible: wire.visible.unwrap_or(default.visible),
            grid: decode_grid(wire.grid, &join(at, "grid"))?,
            z: reference(wire.z, at, "z")?,
            levels,
            fill: decode_fill_style(wire.fill, default.fill),
            placement,
            line: decode_line_style(wire.line, default.line, &join(at, "line"))?,
            colour_scale: wire.colour_scale.map(NodeId),
        })
    }
}

impl Decode for Quiver {
    type Message = w::Quiver;

    fn decode(wire: w::Quiver, at: &str) -> Result<Self> {
        let default = Quiver::default();
        let scale = decode_quiver_scale(wire.scale, &join(at, "scale"))?;
        Ok(Quiver {
            id: node_id(wire.id, at)?,
            label: decode_optional_label(wire.label, at)?,
            visible: wire.visible.unwrap_or(default.visible),
            x: reference(wire.x, at, "x")?,
            y: reference(wire.y, at, "y")?,
            z: wire.z.map(NodeId),
            u: reference(wire.u, at, "u")?,
            v: reference(wire.v, at, "v")?,
            w: wire.w.map(NodeId),
            scale,
            line: decode_line_style(wire.line, default.line, &join(at, "line"))?,
            head_fraction: wire.head_fraction.unwrap_or(default.head_fraction),
        })
    }
}

impl Decode for Surface {
    type Message = w::Surface;

    fn decode(wire: w::Surface, at: &str) -> Result<Self> {
        let default = Surface::default();
        Ok(Surface {
            id: node_id(wire.id, at)?,
            label: decode_optional_label(wire.label, at)?,
            visible: wire.visible.unwrap_or(default.visible),
            grid: decode_grid(wire.grid, &join(at, "grid"))?,
            z: reference(wire.z, at, "z")?,
            colour: wire.colour.map(NodeId),
            face: decode_fill_style(wire.face, default.face),
            edge: decode_line_style(wire.edge, default.edge, &join(at, "edge"))?,
            colour_scale: wire.colour_scale.map(NodeId),
            face_alpha: wire.face_alpha.map(NodeId),
            edge_alpha: wire.edge_alpha.map(NodeId),
        })
    }
}

/// Decodes the centres of the first and last pixels of an image along an axis, neither
/// of which has a default, because one centre alone places nothing; `at` is the path of
/// the range itself.
fn decode_pixel_range(wire: w::PixelRange, at: &str) -> Result<PixelRange> {
    Ok(PixelRange {
        first: required(wire.first, at, "first")?,
        last: required(wire.last, at, "last")?,
    })
}

/// Decodes the plane of an image, taking an unset plane as the default and an absent
/// offset as the low end of the third axis.
fn decode_image_plane(wire: Option<w::ImagePlane>) -> ImagePlane {
    match wire.and_then(|plane| plane.kind) {
        None => ImagePlane::default(),
        Some(w::ImagePlaneKind::Xy(xy)) => ImagePlane::Xy { z: xy.z },
        Some(w::ImagePlaneKind::Xz(xz)) => ImagePlane::Xz { y: xz.y },
        Some(w::ImagePlaneKind::Yz(yz)) => ImagePlane::Yz { x: yz.x },
    }
}

/// Decodes the placement of an image, taking an absent placement as the default and an
/// absent pixel range as absent; `at` is the path of the placement itself.
fn decode_image_placement(wire: Option<w::ImagePlacement>, at: &str) -> Result<ImagePlacement> {
    let wire = wire.unwrap_or_default();
    Ok(ImagePlacement {
        plane: decode_image_plane(wire.plane),
        columns: wire
            .columns
            .map(|range| decode_pixel_range(range, &join(at, "columns")))
            .transpose()?,
        rows: wire
            .rows
            .map(|range| decode_pixel_range(range, &join(at, "rows")))
            .transpose()?,
    })
}

/// Decodes an out-of-range policy, taking an unset policy as `default`, the default of
/// its context, and a fixed colour without a colour as black, as a fixed colour
/// specification is taken.
fn decode_out_of_range(wire: Option<w::OutOfRange>, default: OutOfRange) -> OutOfRange {
    match wire.and_then(|policy| policy.kind) {
        None => default,
        Some(w::OutOfRangeKind::Strict(_)) => OutOfRange::Strict,
        Some(w::OutOfRangeKind::Transparent(_)) => OutOfRange::Transparent,
        Some(w::OutOfRangeKind::Clamp(_)) => OutOfRange::Clamp,
        Some(w::OutOfRangeKind::Rgba(rgba)) => OutOfRange::Rgba {
            colour: rgba.colour.map(decode_colour).unwrap_or_default(),
        },
    }
}

impl Decode for Image {
    type Message = w::Image;

    fn decode(wire: w::Image, at: &str) -> Result<Self> {
        let default = Image::default();
        Ok(Image {
            id: node_id(wire.id, at)?,
            label: decode_optional_label(wire.label, at)?,
            visible: wire.visible.unwrap_or(default.visible),
            pixels: reference(wire.pixels, at, "pixels")?,
            placement: decode_image_placement(wire.placement, &join(at, "placement"))?,
            opacity: wire.opacity.unwrap_or(default.opacity),
        })
    }
}

impl Decode for ScalarImage {
    type Message = w::ScalarImage;

    fn decode(wire: w::ScalarImage, at: &str) -> Result<Self> {
        let default = ScalarImage::default();
        Ok(ScalarImage {
            id: node_id(wire.id, at)?,
            label: decode_optional_label(wire.label, at)?,
            visible: wire.visible.unwrap_or(default.visible),
            values: reference(wire.values, at, "values")?,
            colour_scale: wire.colour_scale.map(NodeId),
            placement: decode_image_placement(wire.placement, &join(at, "placement"))?,
            alpha: wire.alpha.map(NodeId),
            opacity: wire.opacity.unwrap_or(default.opacity),
        })
    }
}

impl Decode for Bar {
    type Message = w::Bar;

    fn decode(wire: w::Bar, at: &str) -> Result<Self> {
        let default = Bar::default();
        Ok(Bar {
            id: node_id(wire.id, at)?,
            label: decode_optional_label(wire.label, at)?,
            visible: wire.visible.unwrap_or(default.visible),
            orientation: decode_enum(
                wire.orientation,
                Some(default.orientation),
                at,
                "orientation",
            )?,
            positions: reference(wire.positions, at, "positions")?,
            values: reference(wire.values, at, "values")?,
            base: decode_per_bar(wire.base, default.base, &join(at, "base"))?,
            width: decode_bar_width(wire.width, default.width, &join(at, "width"))?,
            offset: decode_bar_offset(wire.offset, default.offset, &join(at, "offset"))?,
            face: decode_fill_style(wire.face, default.face),
            colour: wire.colour.map(NodeId),
            colour_scale: wire.colour_scale.map(NodeId),
            edge: decode_line_style(wire.edge, default.edge, &join(at, "edge"))?,
            margin: wire.margin.unwrap_or(default.margin),
            binning: wire
                .binning
                .map(|binning| decode_binning(binning, &join(at, "binning")))
                .transpose()?,
        })
    }
}

/// Decodes a number given once for every bar or once per bar, taking an unset one as
/// `default`; `at` is the path of the number itself.
fn decode_per_bar(wire: Option<w::PerBar>, default: PerBar, at: &str) -> Result<PerBar> {
    Ok(match wire.and_then(|base| base.kind) {
        None => default,
        Some(w::PerBarKind::Constant(constant)) => PerBar::Constant(required(
            constant.constant,
            &join(at, "constant"),
            "constant",
        )?),
        Some(w::PerBarKind::Data(data)) => {
            PerBar::Data(reference(data.data, &join(at, "data"), "data")?)
        }
    })
}

/// Decodes the width of bars, taking an unset width as `default`; `at` is the path of the
/// width itself.
fn decode_bar_width(wire: Option<w::BarWidth>, default: BarWidth, at: &str) -> Result<BarWidth> {
    Ok(match wire.and_then(|width| width.kind) {
        None => default,
        Some(w::BarWidthKind::Pitch(pitch)) => {
            BarWidth::Pitch(required(pitch.pitch, &join(at, "pitch"), "pitch")?)
        }
        Some(w::BarWidthKind::Constant(constant)) => BarWidth::Constant(required(
            constant.constant,
            &join(at, "constant"),
            "constant",
        )?),
        Some(w::BarWidthKind::Data(data)) => {
            BarWidth::Data(reference(data.data, &join(at, "data"), "data")?)
        }
    })
}

/// Decodes the offset of bars, taking an unset offset as `default`; `at` is the path of
/// the offset itself.
fn decode_bar_offset(
    wire: Option<w::BarOffset>,
    default: BarOffset,
    at: &str,
) -> Result<BarOffset> {
    Ok(match wire.and_then(|offset| offset.kind) {
        None => default,
        Some(w::BarOffsetKind::Widths(widths)) => {
            BarOffset::Widths(required(widths.widths, &join(at, "widths"), "widths")?)
        }
        Some(w::BarOffsetKind::Absolute(absolute)) => BarOffset::Absolute(required(
            absolute.absolute,
            &join(at, "absolute"),
            "absolute",
        )?),
    })
}

/// Decodes a specification of bins, which has no default; `at` is the path of the bins
/// themselves.
fn decode_bins(wire: Option<w::Bins>, at: &str) -> Result<Bins> {
    let wire = wire.ok_or_else(|| ProtobufError::MissingField {
        field: at.to_owned(),
    })?;
    Ok(match required(wire.kind, at, "kind")? {
        w::BinsKind::Count(count) => {
            Bins::Count(required(count.count, &join(at, "count"), "count")?)
        }
        w::BinsKind::Width(width) => {
            Bins::Width(required(width.width, &join(at, "width"), "width")?)
        }
        w::BinsKind::Edges(edges) => Bins::Edges(edges.edges),
        w::BinsKind::Rule(rule) => {
            Bins::Rule(decode_enum(rule.rule, None, &join(at, "rule"), "rule")?)
        }
    })
}

/// Decodes the range of a binning record; `at` is the path of the range itself.
fn decode_bin_range(wire: Option<w::BinRange>, at: &str) -> Result<Option<[f64; 2]>> {
    wire.map(|range| {
        Ok([
            required(range.low, at, "low")?,
            required(range.high, at, "high")?,
        ])
    })
    .transpose()
}

/// Decodes a binning record of one dimension; `at` is the path of the record itself.
fn decode_binning(wire: w::Binning, at: &str) -> Result<Binning> {
    Ok(Binning {
        bins: decode_bins(wire.bins, &join(at, "bins"))?,
        edges: reference(wire.edges, at, "edges")?,
        range: decode_bin_range(wire.range, &join(at, "range"))?,
        normalisation: decode_enum(wire.normalisation, None, at, "normalisation")?,
        total: required(wire.total, at, "total")?,
        excluded_non_finite: wire.excluded_non_finite.unwrap_or(0),
        excluded_out_of_range: wire.excluded_out_of_range.unwrap_or(0),
    })
}

/// Decodes a binning record of two dimensions; `at` is the path of the record itself.
fn decode_binning_2d(wire: w::Binning2d, at: &str) -> Result<Binning2d> {
    Ok(Binning2d {
        x_bins: decode_bins(wire.x_bins, &join(at, "x_bins"))?,
        y_bins: decode_bins(wire.y_bins, &join(at, "y_bins"))?,
        x_edges: reference(wire.x_edges, at, "x_edges")?,
        y_edges: reference(wire.y_edges, at, "y_edges")?,
        x_range: decode_bin_range(wire.x_range, &join(at, "x_range"))?,
        y_range: decode_bin_range(wire.y_range, &join(at, "y_range"))?,
        normalisation: decode_enum(wire.normalisation, None, at, "normalisation")?,
        min_count: wire.min_count,
        total: required(wire.total, at, "total")?,
        excluded_non_finite: wire.excluded_non_finite.unwrap_or(0),
        excluded_out_of_range: wire.excluded_out_of_range.unwrap_or(0),
    })
}

impl Decode for Stairs {
    type Message = w::Stairs;

    fn decode(wire: w::Stairs, at: &str) -> Result<Self> {
        let default = Stairs::default();
        Ok(Stairs {
            id: node_id(wire.id, at)?,
            label: decode_optional_label(wire.label, at)?,
            visible: wire.visible.unwrap_or(default.visible),
            orientation: decode_enum(
                wire.orientation,
                Some(default.orientation),
                at,
                "orientation",
            )?,
            data: decode_stairs_data(wire.data, &join(at, "data"))?,
            base: wire.base,
            line: decode_line_style(wire.line, default.line, &join(at, "line"))?,
            fill: decode_fill_style(wire.fill, default.fill),
            binning: wire
                .binning
                .map(|binning| decode_binning(binning, &join(at, "binning")))
                .transpose()?,
        })
    }
}

/// Decodes the steps of stairs, which have no default because they name the data; `at`
/// is the path of the steps themselves.
fn decode_stairs_data(wire: Option<w::StairsData>, at: &str) -> Result<StairsData> {
    let wire = wire.ok_or_else(|| ProtobufError::MissingField {
        field: at.to_owned(),
    })?;
    Ok(match required(wire.kind, at, "kind")? {
        w::StairsDataKind::Edges(edges) => {
            let at = join(at, "edges");
            StairsData::Edges {
                edges: reference(edges.edges, &at, "edges")?,
                values: reference(edges.values, &at, "values")?,
            }
        }
        w::StairsDataKind::Samples(samples) => {
            let at = join(at, "samples");
            StairsData::Samples {
                positions: reference(samples.positions, &at, "positions")?,
                values: reference(samples.values, &at, "values")?,
                step: decode_enum(samples.step, Some(StepAt::default()), &at, "step")?,
            }
        }
    })
}

impl Decode for Cells {
    type Message = w::Cells;

    fn decode(wire: w::Cells, at: &str) -> Result<Self> {
        let default = Cells::default();
        Ok(Cells {
            id: node_id(wire.id, at)?,
            label: decode_optional_label(wire.label, at)?,
            visible: wire.visible.unwrap_or(default.visible),
            values: reference(wire.values, at, "values")?,
            columns: decode_cell_edges(wire.columns, default.columns, &join(at, "columns"))?,
            rows: decode_cell_edges(wire.rows, default.rows, &join(at, "rows"))?,
            gap: decode_cell_gap(wire.gap, default.gap),
            face: decode_fill_style(wire.face, default.face),
            edge: decode_line_style(wire.edge, default.edge, &join(at, "edge"))?,
            colour_scale: wire.colour_scale.map(NodeId),
            alpha: wire.alpha.map(NodeId),
            binning: wire
                .binning
                .map(|binning| decode_binning_2d(binning, &join(at, "binning")))
                .transpose()?,
        })
    }
}

/// Decodes the edges of cells, taking unset edges as `default`; `at` is the path of the
/// edges themselves.
fn decode_cell_edges(
    wire: Option<w::CellEdges>,
    default: CellEdges,
    at: &str,
) -> Result<CellEdges> {
    Ok(match wire.and_then(|edges| edges.kind) {
        None => default,
        Some(w::CellEdgesKind::Unit(_)) => CellEdges::Unit,
        Some(w::CellEdgesKind::Edges(edges)) => {
            CellEdges::Edges(reference(edges.edges, &join(at, "edges"), "edges")?)
        }
    })
}

/// Decodes the gap of cells, taking an absent gap or fraction as `default`.
fn decode_cell_gap(wire: Option<w::CellGap>, default: CellGap) -> CellGap {
    let wire = wire.unwrap_or_default();
    CellGap {
        x: wire.x.unwrap_or(default.x),
        y: wire.y.unwrap_or(default.y),
    }
}

impl Decode for ColourScale {
    type Message = w::ColourScale;

    fn decode(wire: w::ColourScale, at: &str) -> Result<Self> {
        let default = ColourScale::default();
        Ok(ColourScale {
            id: node_id(wire.id, at)?,
            title: decode_optional_title(wire.title, TitleAlign::Centre, at)?,
            kind: decode_colour_scale_kind(wire.kind, &join(at, "kind"))?,
            non_finite: decode_colour_scale_out_of_range(
                wire.non_finite,
                default.non_finite.policy,
                &join(at, "non_finite"),
            )?,
        })
    }
}

/// Decodes an out-of-range category of a colour scale, whose policy takes
/// `default_policy`, the default of the category, when it is absent; `at` is the path of
/// the category itself.
fn decode_colour_scale_out_of_range(
    wire: Option<w::ColourScaleOutOfRange>,
    default_policy: OutOfRange,
    at: &str,
) -> Result<ColourScaleOutOfRange> {
    let wire = wire.unwrap_or_default();
    let default = ColourScaleOutOfRange::new(default_policy);
    Ok(ColourScaleOutOfRange {
        policy: decode_out_of_range(wire.policy, default.policy),
        key: decode_key(wire.key, &join(at, "key"))?,
    })
}

/// Decodes the key of an out-of-range category, which is hidden with the standard label
/// when absent; `at` is the path of the key itself.
fn decode_key(wire: Option<w::Key>, at: &str) -> Result<Key> {
    let wire = wire.unwrap_or_default();
    let default = Key::default();
    Ok(Key {
        visible: wire.visible.unwrap_or(default.visible),
        label: wire
            .label
            .map(|label| decode_text(label, &join(at, "label")))
            .transpose()?,
    })
}

/// Decodes the kind of a colour scale, taking an absent or unset kind, and an absent
/// scale of a kind, as the defaults; `at` is the path of the kind itself.
fn decode_colour_scale_kind(wire: Option<w::ColourScaleKind>, at: &str) -> Result<ColourScaleKind> {
    Ok(match wire.and_then(|kind| kind.kind) {
        None => ColourScaleKind::default(),
        Some(w::ColourScaleKindKind::Continuous(kind)) => {
            let at = join(at, "continuous");
            ColourScaleKind::Continuous(decode_continuous_colour_scale(
                kind.continuous.unwrap_or_default(),
                &join(&at, "continuous"),
            )?)
        }
        Some(w::ColourScaleKindKind::Discrete(kind)) => {
            let at = join(at, "discrete");
            ColourScaleKind::Discrete(decode_discrete_colour_scale(
                kind.discrete.unwrap_or_default(),
                &join(&at, "discrete"),
            )?)
        }
        Some(w::ColourScaleKindKind::Indexed(kind)) => {
            let at = join(at, "indexed");
            ColourScaleKind::Indexed(decode_indexed_colour_scale(
                kind.indexed.unwrap_or_default(),
                &join(&at, "indexed"),
            )?)
        }
        Some(w::ColourScaleKindKind::Categorical(kind)) => {
            let at = join(at, "categorical");
            ColourScaleKind::Categorical(decode_categorical_colour_scale(
                kind.categorical.unwrap_or_default(),
                &join(&at, "categorical"),
            )?)
        }
    })
}

fn decode_continuous_colour_scale(
    wire: w::ContinuousColourScale,
    at: &str,
) -> Result<ContinuousColourScale> {
    let default = ContinuousColourScale::default();
    Ok(ContinuousColourScale {
        colourmap: decode_colourmap(wire.colourmap, &join(at, "colourmap"))?,
        limits: decode_limits(wire.limits, default.limits, &join(at, "limits"))?,
        norm: decode_enum(wire.norm, Some(default.norm), at, "norm")?,
        below: decode_colour_scale_out_of_range(
            wire.below,
            default.below.policy,
            &join(at, "below"),
        )?,
        above: decode_colour_scale_out_of_range(
            wire.above,
            default.above.policy,
            &join(at, "above"),
        )?,
        ticks: decode_ticks(wire.ticks, &join(at, "ticks"))?,
        tick_labels: decode_tick_labels(wire.tick_labels, &join(at, "tick_labels"))?,
    })
}

fn decode_discrete_colour_scale(
    wire: w::DiscreteColourScale,
    at: &str,
) -> Result<DiscreteColourScale> {
    let default = DiscreteColourScale::default();
    Ok(DiscreteColourScale {
        colourmap: decode_colourmap(wire.colourmap, &join(at, "colourmap"))?,
        levels: decode_colour_scale_levels(wire.levels, &join(at, "levels"))?,
        norm: decode_enum(wire.norm, Some(default.norm), at, "norm")?,
        below: decode_colour_scale_out_of_range(
            wire.below,
            default.below.policy,
            &join(at, "below"),
        )?,
        above: decode_colour_scale_out_of_range(
            wire.above,
            default.above.policy,
            &join(at, "above"),
        )?,
        ticks: decode_ticks(wire.ticks, &join(at, "ticks"))?,
        tick_labels: decode_tick_labels(wire.tick_labels, &join(at, "tick_labels"))?,
    })
}

fn decode_indexed_colour_scale(
    wire: w::IndexedColourScale,
    at: &str,
) -> Result<IndexedColourScale> {
    let default = IndexedColourScale::default();
    Ok(IndexedColourScale {
        colours: wire.colours.into_iter().map(decode_colour).collect(),
        outside: decode_colour_scale_out_of_range(
            wire.outside,
            default.outside.policy,
            &join(at, "outside"),
        )?,
        ticks: decode_ticks(wire.ticks, &join(at, "ticks"))?,
        tick_labels: decode_tick_labels(wire.tick_labels, &join(at, "tick_labels"))?,
    })
}

/// Decodes a categorical colour scale, whose every category must have a label.
fn decode_categorical_colour_scale(
    wire: w::CategoricalColourScale,
    at: &str,
) -> Result<CategoricalColourScale> {
    let default = CategoricalColourScale::default();
    Ok(CategoricalColourScale {
        categories: wire
            .categories
            .into_iter()
            .enumerate()
            .map(|(i, category)| {
                let at = join(at, &format!("categories[{i}]"));
                Ok(ColourCategory {
                    colour: category.colour.map(decode_colour).unwrap_or_default(),
                    label: decode_text(
                        required(category.label, &at, "label")?,
                        &join(&at, "label"),
                    )?,
                })
            })
            .collect::<Result<Vec<_>>>()?,
        outside: decode_colour_scale_out_of_range(
            wire.outside,
            default.outside.policy,
            &join(at, "outside"),
        )?,
    })
}

/// Decodes a colourmap, taking an absent or unset colourmap as viridis and an unspecified
/// name as viridis; `at` is the path of the colourmap itself.
fn decode_colourmap(wire: Option<w::Colourmap>, at: &str) -> Result<Colourmap> {
    Ok(match wire.and_then(|colourmap| colourmap.kind) {
        None => Colourmap::default(),
        Some(w::ColourmapKind::Named(named)) => Colourmap::Named {
            name: decode_enum(
                named.name,
                Some(ColourmapName::default()),
                &join(at, "named"),
                "name",
            )?,
            reverse: named.reverse.unwrap_or_default(),
        },
        Some(w::ColourmapKind::Listed(listed)) => Colourmap::Listed {
            colours: listed.colours.into_iter().map(decode_colour).collect(),
        },
    })
}

/// Decodes the band edges of a discrete colour scale, taking absent or unset edges as the
/// default and the absent count or limits of automatic edges as theirs; `at` is the path
/// of the edges themselves.
fn decode_colour_scale_levels(
    wire: Option<w::ColourScaleLevels>,
    at: &str,
) -> Result<ColourScaleLevels> {
    Ok(match wire.and_then(|levels| levels.kind) {
        None => ColourScaleLevels::default(),
        Some(w::ColourScaleLevelsKind::Auto(auto)) => {
            let ColourScaleLevels::Auto { count, limits } = ColourScaleLevels::default() else {
                unreachable!("the default band edges are automatic");
            };
            ColourScaleLevels::Auto {
                count: auto.count.unwrap_or(count),
                limits: decode_limits(auto.limits, limits, &join(at, "automatic.limits"))?,
            }
        }
        Some(w::ColourScaleLevelsKind::Explicit(explicit)) => ColourScaleLevels::Explicit {
            values: explicit.values,
        },
    })
}

// ---------------------------------------------------------------------------------
// Transactions
// ---------------------------------------------------------------------------------

impl From<&Transaction> for w::Transaction {
    /// Encodes a transaction, writing every field that has a value.
    fn from(transaction: &Transaction) -> Self {
        w::Transaction {
            edits: transaction.edits.iter().map(encode_edit).collect(),
        }
    }
}

fn encode_edit(edit: &Edit) -> w::Edit {
    let kind = match edit {
        Edit::Set { node, path, value } => w::EditKind::Set(w::EditSet {
            node: Some(node.0),
            path: path.to_string(),
            value: Some(encode_value(value)),
        }),
        Edit::Insert {
            parent,
            index,
            node,
        } => w::EditKind::Insert(w::EditInsert {
            parent: Some(parent.0),
            index: *index,
            node: Some(node.encode()),
        }),
        Edit::Remove { node } => w::EditKind::Remove(w::EditRemove { node: Some(node.0) }),
        Edit::Move {
            node,
            parent,
            index,
        } => w::EditKind::Move(w::EditMove {
            node: Some(node.0),
            parent: Some(parent.0),
            index: *index,
        }),
        Edit::ReplaceData { node, array } => w::EditKind::ReplaceData(w::EditReplaceData {
            node: Some(node.0),
            array: Some(encode_array(array)),
        }),
        Edit::AppendData {
            node,
            array,
            retain,
        } => w::EditKind::AppendData(w::EditAppendData {
            node: Some(node.0),
            array: Some(encode_array(array)),
            retain: *retain,
        }),
    };
    w::Edit { kind: Some(kind) }
}

fn encode_value(value: &Value) -> w::Value {
    let kind = match value {
        Value::Unset => w::ValueKind::Unset(w::ValueUnset {}),
        Value::Bool(v) => w::ValueKind::Bool(w::ValueBool { value: Some(*v) }),
        Value::UInt32(v) => w::ValueKind::Uint32(w::ValueUint32 { value: Some(*v) }),
        Value::Double(v) => w::ValueKind::Double(w::ValueDouble { value: Some(*v) }),
        Value::Float(v) => w::ValueKind::Float(w::ValueFloat { value: Some(*v) }),
        Value::String(v) => w::ValueKind::String(w::ValueString { value: v.clone() }),
        Value::NodeId(v) => w::ValueKind::NodeId(w::ValueNodeId { value: Some(v.0) }),
        Value::Doubles(v) => w::ValueKind::Doubles(w::ValueDoubles { values: v.clone() }),
        Value::TrackSizes(v) => w::ValueKind::TrackSizes(w::ValueTrackSizes {
            sizes: v.iter().map(|&size| encode_track_size(size)).collect(),
        }),
        Value::Strings(v) => w::ValueKind::Strings(w::ValueStrings { values: v.clone() }),
        Value::Texts(v) => w::ValueKind::Texts(w::ValueTexts {
            values: v.iter().map(encode_text).collect(),
        }),
        Value::Text(v) => w::ValueKind::Text(w::ValueText {
            value: Some(encode_text(v)),
        }),
        Value::Title(v) => w::ValueKind::Title(w::ValueTitle {
            value: Some(encode_title(v)),
        }),
        Value::Label(v) => w::ValueKind::Label(w::ValueLabel {
            value: Some(encode_label(v)),
        }),
        Value::Interpreter(v) => {
            w::ValueKind::Interpreter(w::ValueInterpreter { value: v.to_wire() })
        }
        Value::FigureSize(v) => w::ValueKind::FigureSize(w::ValueFigureSize {
            value: Some(encode_figure_size(*v)),
        }),
        Value::FontSetId(v) => w::ValueKind::FontSetId(w::ValueFontSetId { value: v.to_wire() }),
        Value::Embolden(v) => w::ValueKind::Embolden(w::ValueEmbolden { value: v.to_wire() }),
        Value::Colour(v) => w::ValueKind::Colour(w::ValueColour {
            value: Some(encode_colour(*v)),
        }),
        Value::TileLayout(v) => w::ValueKind::TileLayout(w::ValueTileLayout {
            value: Some(encode_tile_layout(v)),
        }),
        Value::Links(v) => w::ValueKind::Links(w::ValueLinks {
            links: encode_links(v),
        }),
        Value::Parameters(v) => w::ValueKind::Parameters(w::ValueParameters {
            parameters: v
                .iter()
                .map(|(name, parameter)| (name.clone(), encode_parameter(parameter)))
                .collect(),
        }),
        Value::Cell(v) => w::ValueKind::Cell(w::ValueCell {
            value: Some(encode_cell(*v)),
        }),
        Value::Projection(v) => w::ValueKind::Projection(w::ValueProjection {
            value: Some(encode_projection(*v)),
        }),
        Value::View3d(v) => w::ValueKind::View3d(w::ValueView3d {
            value: Some(encode_view3d(*v)),
        }),
        Value::PolarView(v) => w::ValueKind::PolarView(w::ValuePolarView {
            value: Some(encode_polar_view(*v)),
        }),
        Value::SphericalView(v) => w::ValueKind::SphericalView(w::ValueSphericalView {
            value: Some(encode_spherical_view(*v)),
        }),
        Value::AngleUnits(v) => w::ValueKind::AngleUnits(w::ValueAngleUnits {
            value: Some(encode_angle_units(*v)),
        }),
        Value::PolarAngle(v) => w::ValueKind::PolarAngle(w::ValuePolarAngle { value: v.to_wire() }),
        Value::AxisSide(v) => w::ValueKind::AxisSide(w::ValueAxisSide { value: v.to_wire() }),
        Value::Axis(v) => w::ValueKind::Axis(w::ValueAxis {
            value: Some(encode_axis(v)),
        }),
        Value::Scale(v) => w::ValueKind::Scale(w::ValueScale { value: v.to_wire() }),
        Value::Limits(v) => w::ValueKind::Limits(w::ValueLimits {
            value: Some(encode_limits(*v)),
        }),
        Value::ColourmapName(v) => {
            w::ValueKind::ColourmapName(w::ValueColourmapName { value: v.to_wire() })
        }
        Value::Legend(v) => w::ValueKind::Legend(w::ValueLegend {
            value: Some(encode_legend(v)),
        }),
        Value::InsideLegend(v) => w::ValueKind::InsideLegend(w::ValueInsideLegend {
            value: Some(encode_inside_legend(v)),
        }),
        Value::LegendLocation(v) => {
            w::ValueKind::LegendLocation(w::ValueLegendLocation { value: v.to_wire() })
        }
        Value::PanelLocation(v) => {
            w::ValueKind::PanelLocation(w::ValuePanelLocation { value: v.to_wire() })
        }
        Value::PanelContent(v) => w::ValueKind::PanelContent(w::ValuePanelContent {
            value: Some(encode_panel_content(v)),
        }),
        Value::PanelLegend(v) => w::ValueKind::PanelLegend(w::ValuePanelLegend {
            value: Some(encode_panel_legend(v)),
        }),
        Value::LegendEntryLayout(v) => w::ValueKind::LegendEntryLayout(w::ValueLegendEntryLayout {
            value: Some(encode_legend_entry_layout(*v)),
        }),
        Value::LegendEntryColumns(v) => {
            w::ValueKind::LegendEntryColumns(w::ValueLegendEntryColumns {
                value: Some(encode_legend_entry_columns(*v)),
            })
        }
        Value::LegendEntryOrder(v) => {
            w::ValueKind::LegendEntryOrder(w::ValueLegendEntryOrder { value: v.to_wire() })
        }
        Value::Aspect(v) => w::ValueKind::Aspect(w::ValueAspect {
            value: Some(encode_aspect(*v)),
        }),
        Value::AspectAdjust(v) => {
            w::ValueKind::AspectAdjust(w::ValueAspectAdjust { value: v.to_wire() })
        }
        Value::TitleAlign(v) => w::ValueKind::TitleAlign(w::ValueTitleAlign { value: v.to_wire() }),
        Value::Ticks(v) => w::ValueKind::Ticks(w::ValueTicks {
            value: Some(encode_ticks(v)),
        }),
        Value::TickLabels(v) => w::ValueKind::TickLabels(w::ValueTickLabels {
            value: Some(encode_tick_labels(v)),
        }),
        Value::TickLabelText(v) => w::ValueKind::TickLabelText(w::ValueTickLabelText {
            value: Some(encode_tick_label_text(v)),
        }),
        Value::AxisLine(v) => w::ValueKind::AxisLine(w::ValueAxisLine {
            value: Some(encode_axis_line(*v)),
        }),
        Value::TickMarks(v) => w::ValueKind::TickMarks(w::ValueTickMarks {
            value: Some(encode_tick_marks(*v)),
        }),
        Value::GridLines(v) => w::ValueKind::GridLines(w::ValueGridLines {
            value: Some(encode_grid_lines(*v)),
        }),
        Value::Frame(v) => w::ValueKind::Frame(w::ValueFrame {
            value: Some(encode_frame(*v)),
        }),
        Value::Key(v) => w::ValueKind::Key(w::ValueKey {
            value: Some(encode_key(v)),
        }),
        Value::ColourSpec(v) => w::ValueKind::ColourSpec(w::ValueColourSpec {
            value: Some(encode_colour_spec(*v)),
        }),
        Value::LineStyle(v) => w::ValueKind::LineStyle(w::ValueLineStyle {
            value: Some(encode_line_style(*v)),
        }),
        Value::FillStyle(v) => w::ValueKind::FillStyle(w::ValueFillStyle {
            value: Some(encode_fill_style(*v)),
        }),
        Value::DashStyle(v) => w::ValueKind::DashStyle(w::ValueDashStyle { value: v.to_wire() }),
        Value::Coords(v) => w::ValueKind::Coords(w::ValueCoords { value: v.to_wire() }),
        Value::MarkerStyle(v) => w::ValueKind::MarkerStyle(w::ValueMarkerStyle {
            value: Some(encode_marker_style(*v)),
        }),
        Value::MarkerShape(v) => {
            w::ValueKind::MarkerShape(w::ValueMarkerShape { value: v.to_wire() })
        }
        Value::Grid(v) => w::ValueKind::Grid(w::ValueGrid {
            value: Some(encode_grid(*v)),
        }),
        Value::Levels(v) => w::ValueKind::Levels(w::ValueLevels {
            value: Some(encode_levels(v)),
        }),
        Value::ContourPlacement(v) => w::ValueKind::ContourPlacement(w::ValueContourPlacement {
            value: Some(encode_contour_placement(*v)),
        }),
        Value::QuiverScale(v) => w::ValueKind::QuiverScale(w::ValueQuiverScale {
            value: Some(encode_quiver_scale(*v)),
        }),
        Value::ImagePlacement(v) => w::ValueKind::ImagePlacement(w::ValueImagePlacement {
            value: Some(encode_image_placement(*v)),
        }),
        Value::PixelRange(v) => w::ValueKind::PixelRange(w::ValuePixelRange {
            value: Some(encode_pixel_range(*v)),
        }),
        Value::ImagePlane(v) => w::ValueKind::ImagePlane(w::ValueImagePlane {
            value: Some(encode_image_plane(*v)),
        }),
        Value::OutOfRange(v) => w::ValueKind::OutOfRange(w::ValueOutOfRange {
            value: Some(encode_out_of_range(*v)),
        }),
        Value::ColourScaleOutOfRange(v) => {
            w::ValueKind::ColourScaleOutOfRange(w::ValueColourScaleOutOfRange {
                value: Some(encode_colour_scale_out_of_range(v)),
            })
        }
        Value::ColourScaleKind(v) => w::ValueKind::ColourScaleKind(w::ValueColourScaleKind {
            value: Some(encode_colour_scale_kind(v)),
        }),
        Value::ContinuousColourScale(v) => {
            w::ValueKind::ContinuousColourScale(w::ValueContinuousColourScale {
                value: Some(encode_continuous_colour_scale(v)),
            })
        }
        Value::DiscreteColourScale(v) => {
            w::ValueKind::DiscreteColourScale(w::ValueDiscreteColourScale {
                value: Some(encode_discrete_colour_scale(v)),
            })
        }
        Value::IndexedColourScale(v) => {
            w::ValueKind::IndexedColourScale(w::ValueIndexedColourScale {
                value: Some(encode_indexed_colour_scale(v)),
            })
        }
        Value::CategoricalColourScale(v) => {
            w::ValueKind::CategoricalColourScale(w::ValueCategoricalColourScale {
                value: Some(encode_categorical_colour_scale(v)),
            })
        }
        Value::Colourmap(v) => w::ValueKind::Colourmap(w::ValueColourmap {
            value: Some(encode_colourmap(v)),
        }),
        Value::ColourScaleNorm(v) => {
            w::ValueKind::ColourScaleNorm(w::ValueColourScaleNorm { value: v.to_wire() })
        }
        Value::ColourScaleLevels(v) => w::ValueKind::ColourScaleLevels(w::ValueColourScaleLevels {
            value: Some(encode_colour_scale_levels(v)),
        }),
        Value::PanelColourbar(v) => w::ValueKind::PanelColourbar(w::ValuePanelColourbar {
            value: Some(encode_panel_colourbar(*v)),
        }),
        Value::ColourbarOrientation(v) => {
            w::ValueKind::ColourbarOrientation(w::ValueColourbarOrientation { value: v.to_wire() })
        }
        Value::InsideColourbar(v) => w::ValueKind::InsideColourbar(w::ValueInsideColourbar {
            value: Some(encode_inside_colourbar(*v)),
        }),
        Value::InsideColourbarSide(v) => {
            w::ValueKind::InsideColourbarSide(w::ValueInsideColourbarSide { value: v.to_wire() })
        }
        Value::ColourbarTitlePlacement(v) => {
            w::ValueKind::ColourbarTitlePlacement(w::ValueColourbarTitlePlacement {
                value: v.to_wire(),
            })
        }
        Value::Orientation(v) => {
            w::ValueKind::Orientation(w::ValueOrientation { value: v.to_wire() })
        }
        Value::PerBar(v) => w::ValueKind::PerBar(w::ValuePerBar {
            value: Some(encode_per_bar(*v)),
        }),
        Value::BarWidth(v) => w::ValueKind::BarWidth(w::ValueBarWidth {
            value: Some(encode_bar_width(*v)),
        }),
        Value::BarOffset(v) => w::ValueKind::BarOffset(w::ValueBarOffset {
            value: Some(encode_bar_offset(*v)),
        }),
        Value::Binning(v) => w::ValueKind::Binning(w::ValueBinning {
            value: Some(encode_binning(v)),
        }),
        Value::Binning2d(v) => w::ValueKind::Binning2d(w::ValueBinning2d {
            value: Some(encode_binning_2d(v)),
        }),
        Value::Bins(v) => w::ValueKind::Bins(w::ValueBins {
            value: Some(encode_bins(v)),
        }),
        Value::BinRule(v) => w::ValueKind::BinRule(w::ValueBinRule { value: v.to_wire() }),
        Value::HistNorm(v) => w::ValueKind::HistNorm(w::ValueHistNorm { value: v.to_wire() }),
        Value::UInt64(v) => w::ValueKind::Uint64(w::ValueUint64 { value: Some(*v) }),
        Value::StairsData(v) => w::ValueKind::StairsData(w::ValueStairsData {
            value: Some(encode_stairs_data(*v)),
        }),
        Value::StepAt(v) => w::ValueKind::StepAt(w::ValueStepAt { value: v.to_wire() }),
        Value::CellEdges(v) => w::ValueKind::CellEdges(w::ValueCellEdges {
            value: Some(encode_cell_edges(*v)),
        }),
        Value::CellGap(v) => w::ValueKind::CellGap(w::ValueCellGap {
            value: Some(encode_cell_gap(*v)),
        }),
    };
    w::Value { kind: Some(kind) }
}

impl TryFrom<w::Transaction> for Transaction {
    type Error = IrError;

    /// Decodes a transaction. Error paths start at the transaction, such as
    /// `edits[0].set_property.value.kind`.
    fn try_from(wire: w::Transaction) -> std::result::Result<Self, Self::Error> {
        let edits = wire
            .edits
            .into_iter()
            .enumerate()
            .map(|(i, edit)| decode_edit(edit, &format!("edits[{i}]")))
            .collect::<Result<Vec<_>>>()?;
        Ok(Transaction { edits })
    }
}

fn decode_edit(wire: w::Edit, at: &str) -> Result<Edit> {
    Ok(match required(wire.kind, at, "kind")? {
        w::EditKind::Set(set) => {
            let at = join(at, "set_property");
            let node = NodeId(required(set.node, &at, "node")?);
            let path = set
                .path
                .parse()
                .map_err(|reason| ProtobufError::InvalidValue {
                    field: join(&at, "path"),
                    reason: format!("{reason}"),
                })?;
            let value = required(set.value, &at, "value")?;
            Edit::Set {
                node,
                path,
                value: decode_value(value, &join(&at, "value"))?,
            }
        }
        w::EditKind::Insert(insert) => {
            let at = join(at, "insert_node");
            Edit::Insert {
                parent: NodeId(required(insert.parent, &at, "parent")?),
                index: insert.index,
                node: Node::decode_field(required(insert.node, &at, "node")?, &at, "node")?,
            }
        }
        w::EditKind::Remove(remove) => Edit::Remove {
            node: NodeId(required(remove.node, &join(at, "remove_node"), "node")?),
        },
        w::EditKind::Move(move_node) => {
            let at = join(at, "move_node");
            Edit::Move {
                node: NodeId(required(move_node.node, &at, "node")?),
                parent: NodeId(required(move_node.parent, &at, "parent")?),
                index: move_node.index,
            }
        }
        w::EditKind::ReplaceData(replace) => {
            let at = join(at, "replace_data");
            Edit::ReplaceData {
                node: NodeId(required(replace.node, &at, "node")?),
                array: decode_array(required(replace.array, &at, "array")?, &join(&at, "array"))?,
            }
        }
        w::EditKind::AppendData(append) => {
            let at = join(at, "append_data");
            Edit::AppendData {
                node: NodeId(required(append.node, &at, "node")?),
                array: decode_array(required(append.array, &at, "array")?, &join(&at, "array"))?,
                retain: append.retain,
            }
        }
    })
}

/// Returns the message held by a variant of a value message, with the path of that
/// message for the errors of the values within it.
fn value_message<T>(value: Option<T>, at: &str, variant: &str) -> Result<(T, String)> {
    let at = join(at, variant);
    let message = required(value, &at, "value")?;
    let within = join(&at, "value");
    Ok((message, within))
}

/// Decodes the value of a set. A value has no enclosing node to give it a context, so
/// the message that a value holds must be present and its enum value specified, while
/// the values within that message take the defaults of their types.
fn decode_value(wire: w::Value, at: &str) -> Result<Value> {
    Ok(match required(wire.kind, at, "kind")? {
        w::ValueKind::Unset(_) => Value::Unset,
        w::ValueKind::Bool(v) => Value::Bool(required(v.value, &join(at, "bool_value"), "value")?),
        w::ValueKind::Uint32(v) => {
            Value::UInt32(required(v.value, &join(at, "uint32_value"), "value")?)
        }
        w::ValueKind::Double(v) => {
            Value::Double(required(v.value, &join(at, "double_value"), "value")?)
        }
        w::ValueKind::Float(v) => {
            Value::Float(required(v.value, &join(at, "float_value"), "value")?)
        }
        w::ValueKind::String(v) => Value::String(v.value),
        w::ValueKind::Doubles(v) => Value::Doubles(v.values),
        w::ValueKind::TrackSizes(v) => {
            let at = join(at, "track_sizes_value");
            Value::TrackSizes(
                v.sizes
                    .into_iter()
                    .enumerate()
                    .map(|(i, size)| decode_track_size(size, &join(&at, &format!("sizes[{i}]"))))
                    .collect::<Result<_>>()?,
            )
        }
        w::ValueKind::Strings(v) => Value::Strings(v.values),
        w::ValueKind::Texts(v) => {
            let at = join(at, "texts_value");
            Value::Texts(
                v.values
                    .into_iter()
                    .enumerate()
                    .map(|(i, text)| decode_text(text, &join(&at, &format!("values[{i}]"))))
                    .collect::<Result<Vec<Text>>>()?,
            )
        }
        w::ValueKind::NodeId(v) => Value::NodeId(NodeId(required(
            v.value,
            &join(at, "node_id_value"),
            "value",
        )?)),
        w::ValueKind::Text(v) => {
            let (text, at) = value_message(v.value, at, "text_value")?;
            Value::Text(decode_text(text, &at)?)
        }
        w::ValueKind::Title(v) => {
            let (title, at) = value_message(v.value, at, "title_value")?;
            Value::Title(decode_title(title, TitleAlign::default(), &at)?)
        }
        w::ValueKind::Label(v) => {
            let (label, at) = value_message(v.value, at, "label_value")?;
            Value::Label(decode_label(label, &at)?)
        }
        w::ValueKind::Interpreter(v) => Value::Interpreter(decode_enum(
            v.value,
            None,
            &join(at, "interpreter_value"),
            "value",
        )?),
        w::ValueKind::FigureSize(v) => {
            let (size, _) = value_message(v.value, at, "figure_size_value")?;
            Value::FigureSize(decode_figure_size(size))
        }
        w::ValueKind::FontSetId(v) => Value::FontSetId(decode_enum(
            v.value,
            None,
            &join(at, "font_set_id_value"),
            "value",
        )?),
        w::ValueKind::Embolden(v) => Value::Embolden(decode_enum(
            v.value,
            None,
            &join(at, "embolden_value"),
            "value",
        )?),
        w::ValueKind::Colour(v) => {
            let (colour, _) = value_message(v.value, at, "colour_value")?;
            Value::Colour(decode_colour(colour))
        }
        w::ValueKind::TileLayout(v) => {
            let (layout, _) = value_message(v.value, at, "tile_layout_value")?;
            Value::TileLayout(decode_tile_layout(layout, &join(at, "tile_layout_value"))?)
        }
        w::ValueKind::Links(v) => {
            let at = join(at, "links_value");
            Value::Links(decode_links(v.links, &at)?)
        }
        w::ValueKind::Parameters(v) => {
            let at = join(at, "parameters_value");
            Value::Parameters(
                v.parameters
                    .into_iter()
                    .map(|(name, parameter)| {
                        let at = format!("{at}.parameters[{name:?}]");
                        Ok((name, decode_parameter(parameter, &at)?))
                    })
                    .collect::<Result<BTreeMap<_, _>>>()?,
            )
        }
        w::ValueKind::Cell(v) => {
            let (cell, _) = value_message(v.value, at, "cell_value")?;
            Value::Cell(decode_cell(cell))
        }
        w::ValueKind::Projection(v) => {
            let (projection, at) = value_message(v.value, at, "projection_value")?;
            Value::Projection(decode_projection(
                Some(projection),
                Projection::default(),
                &at,
            )?)
        }
        w::ValueKind::PolarView(v) => {
            let (view, at) = value_message(v.value, at, "polar_view_value")?;
            Value::PolarView(decode_polar_view(view, &at)?)
        }
        w::ValueKind::SphericalView(v) => {
            let (view, at) = value_message(v.value, at, "spherical_view_value")?;
            Value::SphericalView(decode_spherical_view(view, &at)?)
        }
        w::ValueKind::AngleUnits(v) => {
            let (units, at) = value_message(v.value, at, "angle_units_value")?;
            Value::AngleUnits(decode_angle_units(Some(units), &at)?)
        }
        w::ValueKind::PolarAngle(v) => Value::PolarAngle(decode_enum(
            v.value,
            None,
            &join(at, "polar_angle_value"),
            "value",
        )?),
        w::ValueKind::AxisSide(v) => Value::AxisSide(decode_enum(
            v.value,
            None,
            &join(at, "axis_side_value"),
            "value",
        )?),
        w::ValueKind::View3d(v) => {
            let (view, _) = value_message(v.value, at, "view3d_value")?;
            Value::View3d(decode_view3d(view))
        }
        w::ValueKind::Axis(v) => {
            let (axis, at) = value_message(v.value, at, "axis_value")?;
            Value::Axis(decode_axis(Some(axis), &at)?)
        }
        w::ValueKind::Scale(v) => Value::Scale(decode_enum(
            v.value,
            None,
            &join(at, "scale_value"),
            "value",
        )?),
        w::ValueKind::Limits(v) => {
            let (limits, at) = value_message(v.value, at, "limits_value")?;
            Value::Limits(decode_limits(Some(limits), Limits::default(), &at)?)
        }
        w::ValueKind::ColourmapName(v) => Value::ColourmapName(decode_enum(
            v.value,
            None,
            &join(at, "colourmap_name_value"),
            "value",
        )?),
        w::ValueKind::Legend(v) => {
            let (legend, at) = value_message(v.value, at, "legend_value")?;
            Value::Legend(decode_legend(legend, &at)?)
        }
        w::ValueKind::LegendLocation(v) => Value::LegendLocation(decode_enum(
            v.value,
            None,
            &join(at, "legend_location_value"),
            "value",
        )?),
        w::ValueKind::PanelLocation(v) => Value::PanelLocation(decode_enum(
            v.value,
            None,
            &join(at, "panel_location_value"),
            "value",
        )?),
        w::ValueKind::PanelContent(v) => {
            let at = join(at, "panel_content_value");
            Value::PanelContent(decode_panel_content(v.value, &join(&at, "value"))?)
        }
        w::ValueKind::PanelLegend(v) => {
            let (legend, at) = value_message(v.value, at, "panel_legend_value")?;
            Value::PanelLegend(decode_panel_legend(legend, &at)?)
        }
        w::ValueKind::InsideLegend(v) => {
            let (legend, at) = value_message(v.value, at, "inside_legend_value")?;
            Value::InsideLegend(decode_inside_legend(legend, &at)?)
        }
        w::ValueKind::LegendEntryLayout(v) => {
            let (layout, at) = value_message(v.value, at, "legend_entry_layout_value")?;
            Value::LegendEntryLayout(decode_legend_entry_layout(
                Some(layout),
                LegendEntryLayout::default(),
                &at,
            )?)
        }
        w::ValueKind::LegendEntryColumns(v) => {
            let (columns, at) = value_message(v.value, at, "legend_entry_columns_value")?;
            Value::LegendEntryColumns(decode_legend_entry_columns(
                Some(columns),
                LegendEntryLayout::default().columns,
                &at,
            )?)
        }
        w::ValueKind::LegendEntryOrder(v) => Value::LegendEntryOrder(decode_enum(
            v.value,
            None,
            &join(at, "legend_entry_order_value"),
            "value",
        )?),
        w::ValueKind::Aspect(v) => {
            let (aspect, at) = value_message(v.value, at, "aspect_value")?;
            Value::Aspect(decode_aspect(Some(aspect), &at)?)
        }
        w::ValueKind::AspectAdjust(v) => Value::AspectAdjust(decode_enum(
            v.value,
            None,
            &join(at, "aspect_adjust_value"),
            "value",
        )?),
        w::ValueKind::TitleAlign(v) => Value::TitleAlign(decode_enum(
            v.value,
            None,
            &join(at, "title_align_value"),
            "value",
        )?),
        w::ValueKind::Ticks(v) => {
            let (ticks, at) = value_message(v.value, at, "ticks_value")?;
            Value::Ticks(decode_ticks(Some(ticks), &at)?)
        }
        w::ValueKind::TickLabels(v) => {
            let (labels, at) = value_message(v.value, at, "tick_labels_value")?;
            Value::TickLabels(decode_tick_labels(Some(labels), &at)?)
        }
        w::ValueKind::TickLabelText(v) => {
            let (text, at) = value_message(v.value, at, "tick_label_text_value")?;
            Value::TickLabelText(decode_tick_label_text(Some(text), &at)?)
        }
        w::ValueKind::AxisLine(v) => {
            let (line, _) = value_message(v.value, at, "axis_line_value")?;
            Value::AxisLine(decode_axis_line(Some(line)))
        }
        w::ValueKind::TickMarks(v) => {
            let (marks, _) = value_message(v.value, at, "tick_marks_value")?;
            Value::TickMarks(decode_tick_marks(Some(marks)))
        }
        w::ValueKind::GridLines(v) => {
            let (grid, _) = value_message(v.value, at, "grid_lines_value")?;
            Value::GridLines(decode_grid_lines(Some(grid)))
        }
        w::ValueKind::Frame(v) => {
            let (frame, _) = value_message(v.value, at, "frame_value")?;
            Value::Frame(decode_frame(Some(frame)))
        }
        w::ValueKind::Key(v) => {
            let (key, at) = value_message(v.value, at, "key_value")?;
            Value::Key(decode_key(Some(key), &at)?)
        }
        w::ValueKind::ColourSpec(v) => {
            let (spec, _) = value_message(v.value, at, "colour_spec_value")?;
            Value::ColourSpec(decode_colour_spec(Some(spec), ColourSpec::default()))
        }
        w::ValueKind::LineStyle(v) => {
            let (style, at) = value_message(v.value, at, "line_style_value")?;
            Value::LineStyle(decode_line_style(Some(style), LineStyle::default(), &at)?)
        }
        w::ValueKind::FillStyle(v) => {
            let (style, _) = value_message(v.value, at, "fill_style_value")?;
            Value::FillStyle(decode_fill_style(Some(style), FillStyle::default()))
        }
        w::ValueKind::DashStyle(v) => Value::DashStyle(decode_enum(
            v.value,
            None,
            &join(at, "dash_style_value"),
            "value",
        )?),
        w::ValueKind::Coords(v) => Value::Coords(decode_enum(
            v.value,
            None,
            &join(at, "coords_value"),
            "value",
        )?),
        w::ValueKind::MarkerStyle(v) => {
            let (style, at) = value_message(v.value, at, "marker_style_value")?;
            Value::MarkerStyle(decode_marker_style(
                Some(style),
                MarkerStyle::default(),
                &at,
            )?)
        }
        w::ValueKind::MarkerShape(v) => Value::MarkerShape(decode_enum(
            v.value,
            None,
            &join(at, "marker_shape_value"),
            "value",
        )?),
        w::ValueKind::Grid(v) => {
            let (grid, at) = value_message(v.value, at, "grid_value")?;
            Value::Grid(decode_grid(Some(grid), &at)?)
        }
        w::ValueKind::Levels(v) => {
            let (levels, _) = value_message(v.value, at, "levels_value")?;
            Value::Levels(decode_levels(Some(levels)))
        }
        w::ValueKind::ContourPlacement(v) => {
            let (placement, _) = value_message(v.value, at, "contour_placement_value")?;
            Value::ContourPlacement(decode_contour_placement(Some(placement)))
        }
        w::ValueKind::QuiverScale(v) => {
            let (scale, at) = value_message(v.value, at, "quiver_scale_value")?;
            Value::QuiverScale(decode_quiver_scale(Some(scale), &at)?)
        }
        w::ValueKind::ImagePlacement(v) => {
            let (placement, at) = value_message(v.value, at, "image_placement_value")?;
            Value::ImagePlacement(decode_image_placement(Some(placement), &at)?)
        }
        w::ValueKind::PixelRange(v) => {
            let (range, at) = value_message(v.value, at, "pixel_range_value")?;
            Value::PixelRange(decode_pixel_range(range, &at)?)
        }
        w::ValueKind::ImagePlane(v) => {
            let (plane, _) = value_message(v.value, at, "image_plane_value")?;
            Value::ImagePlane(decode_image_plane(Some(plane)))
        }
        w::ValueKind::OutOfRange(v) => {
            let (policy, _) = value_message(v.value, at, "out_of_range_value")?;
            Value::OutOfRange(decode_out_of_range(Some(policy), OutOfRange::default()))
        }
        // A category has no context from which to take its default policy, so an absent
        // policy within it is transparent, the default of the policy type.
        w::ValueKind::ColourScaleOutOfRange(v) => {
            let (category, at) = value_message(v.value, at, "colour_scale_out_of_range_value")?;
            Value::ColourScaleOutOfRange(decode_colour_scale_out_of_range(
                Some(category),
                OutOfRange::default(),
                &at,
            )?)
        }
        w::ValueKind::ColourScaleKind(v) => {
            let (kind, at) = value_message(v.value, at, "colour_scale_kind_value")?;
            Value::ColourScaleKind(decode_colour_scale_kind(Some(kind), &at)?)
        }
        w::ValueKind::ContinuousColourScale(v) => {
            let (scale, at) = value_message(v.value, at, "continuous_colour_scale_value")?;
            Value::ContinuousColourScale(decode_continuous_colour_scale(scale, &at)?)
        }
        w::ValueKind::DiscreteColourScale(v) => {
            let (scale, at) = value_message(v.value, at, "discrete_colour_scale_value")?;
            Value::DiscreteColourScale(decode_discrete_colour_scale(scale, &at)?)
        }
        w::ValueKind::IndexedColourScale(v) => {
            let (scale, at) = value_message(v.value, at, "indexed_colour_scale_value")?;
            Value::IndexedColourScale(decode_indexed_colour_scale(scale, &at)?)
        }
        w::ValueKind::CategoricalColourScale(v) => {
            let (scale, at) = value_message(v.value, at, "categorical_colour_scale_value")?;
            Value::CategoricalColourScale(decode_categorical_colour_scale(scale, &at)?)
        }
        w::ValueKind::Colourmap(v) => {
            let (colourmap, at) = value_message(v.value, at, "colourmap_value")?;
            Value::Colourmap(decode_colourmap(Some(colourmap), &at)?)
        }
        w::ValueKind::ColourScaleNorm(v) => Value::ColourScaleNorm(decode_enum(
            v.value,
            None,
            &join(at, "colour_scale_norm_value"),
            "value",
        )?),
        w::ValueKind::ColourScaleLevels(v) => {
            let (levels, at) = value_message(v.value, at, "colour_scale_levels_value")?;
            Value::ColourScaleLevels(decode_colour_scale_levels(Some(levels), &at)?)
        }
        w::ValueKind::PanelColourbar(v) => {
            let (colourbar, at) = value_message(v.value, at, "panel_colourbar_value")?;
            Value::PanelColourbar(decode_panel_colourbar(colourbar, &at)?)
        }
        w::ValueKind::ColourbarOrientation(v) => Value::ColourbarOrientation(decode_enum(
            v.value,
            None,
            &join(at, "colourbar_orientation_value"),
            "value",
        )?),
        w::ValueKind::InsideColourbar(v) => {
            let (colourbar, at) = value_message(v.value, at, "inside_colourbar_value")?;
            Value::InsideColourbar(decode_inside_colourbar(colourbar, &at)?)
        }
        w::ValueKind::InsideColourbarSide(v) => Value::InsideColourbarSide(decode_enum(
            v.value,
            None,
            &join(at, "inside_colourbar_side_value"),
            "value",
        )?),
        w::ValueKind::ColourbarTitlePlacement(v) => Value::ColourbarTitlePlacement(decode_enum(
            v.value,
            None,
            &join(at, "colourbar_title_placement_value"),
            "value",
        )?),
        w::ValueKind::Orientation(v) => Value::Orientation(decode_enum(
            v.value,
            None,
            &join(at, "orientation_value"),
            "value",
        )?),
        w::ValueKind::PerBar(v) => {
            let (base, at) = value_message(v.value, at, "per_bar_value")?;
            Value::PerBar(decode_per_bar(Some(base), PerBar::default(), &at)?)
        }
        w::ValueKind::BarWidth(v) => {
            let (width, at) = value_message(v.value, at, "bar_width_value")?;
            Value::BarWidth(decode_bar_width(Some(width), BarWidth::default(), &at)?)
        }
        w::ValueKind::BarOffset(v) => {
            let (offset, at) = value_message(v.value, at, "bar_offset_value")?;
            Value::BarOffset(decode_bar_offset(Some(offset), BarOffset::default(), &at)?)
        }
        w::ValueKind::Binning(v) => {
            let (binning, at) = value_message(v.value, at, "binning_value")?;
            Value::Binning(decode_binning(binning, &at)?)
        }
        w::ValueKind::Binning2d(v) => {
            let (binning, at) = value_message(v.value, at, "binning2d_value")?;
            Value::Binning2d(decode_binning_2d(binning, &at)?)
        }
        w::ValueKind::Bins(v) => {
            let (bins, at) = value_message(v.value, at, "bins_value")?;
            Value::Bins(decode_bins(Some(bins), &at)?)
        }
        w::ValueKind::BinRule(v) => Value::BinRule(decode_enum(
            v.value,
            None,
            &join(at, "bin_rule_value"),
            "value",
        )?),
        w::ValueKind::HistNorm(v) => Value::HistNorm(decode_enum(
            v.value,
            None,
            &join(at, "hist_norm_value"),
            "value",
        )?),
        w::ValueKind::Uint64(v) => {
            Value::UInt64(required(v.value, &join(at, "uint64_value"), "value")?)
        }
        w::ValueKind::StairsData(v) => {
            let (data, at) = value_message(v.value, at, "stairs_data_value")?;
            Value::StairsData(decode_stairs_data(Some(data), &at)?)
        }
        w::ValueKind::StepAt(v) => Value::StepAt(decode_enum(
            v.value,
            None,
            &join(at, "step_at_value"),
            "value",
        )?),
        w::ValueKind::CellEdges(v) => {
            let (edges, at) = value_message(v.value, at, "cell_edges_value")?;
            Value::CellEdges(decode_cell_edges(Some(edges), CellEdges::default(), &at)?)
        }
        w::ValueKind::CellGap(v) => {
            let (gap, _) = value_message(v.value, at, "cell_gap_value")?;
            Value::CellGap(decode_cell_gap(Some(gap), CellGap::default()))
        }
    })
}
