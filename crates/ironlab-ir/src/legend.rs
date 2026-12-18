//! Legends: the legend of an axes, the legend content of a panel, and the layout of legend
//! entries.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::flat;
use crate::ids::NodeId;
use crate::style::{
    Colour, ColourSpec, FillStyle, Frame, LineStyle, MarkerShape, MarkerStyle, is_shown, shown,
};
use crate::text::Text;

/// The legend of an axes, which lists the artists of the axes that have a label.
///
/// The entries of an axes are shown either in a legend drawn inside its own plot area or
/// in a panel of the figure that holds a legend, never in both. In JSON a legend is an object whose
/// `type` names the variant and whose `value` holds its content, such as
/// `{"type": "inside", "location": "north_east", ...}` or
/// `{"type": "panel", "panel": 7}`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Legend {
    /// The entries are listed in a legend drawn inside the plot area of the axes.
    Inside(InsideLegend),
    /// The entries are listed in the panel of the figure with this node identifier, which
    /// must hold a legend, together with the entries of every other axes that names the
    /// same panel.
    #[serde(with = "flat::panel")]
    #[schemars(with = "flat::panel::Property<NodeId>")]
    Panel(NodeId),
}

impl Default for Legend {
    /// Returns a legend inside the plot area, with the defaults of [`InsideLegend`].
    fn default() -> Self {
        Legend::Inside(InsideLegend::default())
    }
}

/// A legend drawn inside the plot area of its axes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct InsideLegend {
    /// Whether the legend is drawn. A hidden legend keeps its properties and its entries,
    /// and the axes is drawn exactly as an axes without a legend is.
    ///
    /// The property is omitted from JSON when it is true, and is true when JSON omits it.
    #[serde(default = "shown", skip_serializing_if = "is_shown")]
    pub visible: bool,
    /// Where the legend is placed inside the plot area.
    pub location: LegendLocation,
    /// The frame of the legend: its background and outline.
    pub frame: Frame,
    /// How the entries are arranged in columns.
    pub layout: LegendEntryLayout,
    /// Which entries the legend lists, and in what order: the labelled artists of its axes
    /// in artist order, or an explicit list of items. An item that names an artist must
    /// name an artist of the same axes.
    ///
    /// The property is omitted from JSON when the entries are automatic.
    #[serde(default, skip_serializing_if = "LegendEntries::is_auto")]
    pub entries: LegendEntries,
}

impl Default for InsideLegend {
    /// Returns a visible, framed legend in the top-right corner, with its entries in one
    /// column.
    fn default() -> Self {
        Self {
            visible: true,
            location: LegendLocation::NorthEast,
            frame: Frame::default(),
            layout: LegendEntryLayout::default(),
            entries: LegendEntries::Auto,
        }
    }
}

/// The legend content of a panel, which lists the entries of every axes whose legend
/// names the panel.
///
/// Where the panel lies and where its content sits in it are properties of the
/// [`Panel`](crate::Panel); a legend content says only what is listed and how.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct PanelLegend {
    /// The frame of the legend: a border that outlines the area of the panel, drawn as
    /// the frame of an axes is drawn. The area of a panel is aligned with the plot areas
    /// of the axes in its rows and columns, so the border continues the edges of their
    /// frames. The border has no background, and the entries are kept inset from it.
    pub frame: Frame,
    /// How the entries are arranged in columns.
    pub layout: LegendEntryLayout,
    /// Which entries the panel lists, and in what order: the labelled artists of every
    /// axes that names the panel, merged by label and look, in the reading order of the
    /// layout, or an explicit list of items. An item that names an artist may name an
    /// artist of any axes of the figure.
    ///
    /// The property is omitted from JSON when the entries are automatic.
    #[serde(default, skip_serializing_if = "LegendEntries::is_auto")]
    pub entries: LegendEntries,
}

impl Default for PanelLegend {
    /// Returns a framed legend whose entries are arranged in as few columns as fit the
    /// panel.
    fn default() -> Self {
        Self {
            frame: Frame::default(),
            layout: LegendEntryLayout {
                columns: LegendEntryColumns::Auto,
                order: LegendEntryOrder::ColumnMajor,
            },
            entries: LegendEntries::Auto,
        }
    }
}

/// Which entries a legend lists, and in what order.
///
/// In JSON the entries are an object whose `type` names the variant, such as
/// `{"type": "auto"}` or `{"type": "explicit", "items": [...]}`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum LegendEntries {
    /// Every artist with a label, in the order of the legend: for a legend inside a plot
    /// area, the artists of its axes in artist order; for the legend of a panel, the
    /// artists of every axes that names the panel, in the reading order of the layout,
    /// with the entries of the same label and look merged into one.
    #[default]
    Auto,
    /// Exactly these items, in this order. The order of the items is independent of the
    /// order in which the artists are drawn, so a series drawn last, on top of the
    /// others, can be listed first.
    #[serde(with = "flat::items")]
    #[schemars(with = "flat::items::Property<Vec<LegendItem>>")]
    Explicit(Vec<LegendItem>),
}

impl LegendEntries {
    /// Returns whether the entries are automatic.
    pub fn is_auto(&self) -> bool {
        matches!(self, LegendEntries::Auto)
    }
}

/// One item of an explicit list of legend entries.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct LegendItem {
    /// What the item lists: an artist, a label and sample that stand for no artist, or a
    /// colour scale.
    pub content: LegendItemContent,
    /// Whether the item spans every column of the legend, on a row of its own at its
    /// position in the list. The label of such an item does not set the width of any
    /// column.
    pub full_row: bool,
}

impl LegendItem {
    /// Returns an item, not on a row of its own, that lists the artist with this node
    /// identifier.
    pub fn artist(artist: NodeId) -> Self {
        Self {
            content: LegendItemContent::Artist(artist),
            full_row: false,
        }
    }

    /// Returns an item, not on a row of its own, that shows a sample and a label and
    /// stands for no artist.
    pub fn custom(sample: LegendSample, label: impl Into<Text>) -> Self {
        Self {
            content: LegendItemContent::Custom {
                label: label.into(),
                sample,
            },
            full_row: false,
        }
    }

    /// Returns an item, not on a row of its own, that shows the colour scale with this
    /// node identifier, whose bar runs along [`DEFAULT_BAR_ROWS`] entry rows.
    pub fn colour_scale(colour_scale: NodeId) -> Self {
        Self {
            content: LegendItemContent::ColourScale {
                colour_scale,
                rows: DEFAULT_BAR_ROWS,
            },
            full_row: false,
        }
    }

    /// Returns the item with the bar of a colour-scale item `rows` entry rows long; an item
    /// of any other content is returned unchanged.
    #[must_use]
    pub fn with_rows(mut self, rows: u32) -> Self {
        if let LegendItemContent::ColourScale { rows: r, .. } = &mut self.content {
            *r = rows;
        }
        self
    }
}

/// The number of entry rows along which the bar of a colour-scale item runs unless the
/// item says otherwise.
pub const DEFAULT_BAR_ROWS: u32 = 5;

impl From<NodeId> for LegendItem {
    /// Returns an item, not on a row of its own, that lists the artist with this node
    /// identifier.
    fn from(artist: NodeId) -> Self {
        LegendItem::artist(artist)
    }
}

/// What an item of an explicit list of legend entries lists.
///
/// In JSON the content is an object whose `type` names the variant, such as
/// `{"type": "artist", "artist": 12}`,
/// `{"type": "custom", "label": {...}, "sample": {...}}` or
/// `{"type": "colour_scale", "colour_scale": 4, "rows": 5}`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum LegendItemContent {
    /// The artist with this node identifier, labelled by its label beside the sample
    /// drawn for it. Clicking the item in the viewer hides or shows the artist.
    #[serde(with = "flat::artist")]
    #[schemars(with = "flat::artist::Property<NodeId>")]
    Artist(NodeId),
    /// A label beside a sample, standing for no artist, such as the meaning of a marker
    /// shape that many artists share. Clicking the item does nothing.
    Custom {
        /// The label shown beside the sample.
        label: Text,
        /// The sample drawn beside the label.
        sample: LegendSample,
    },
    /// The colour scale with this node identifier, which may be any scale of the figure.
    /// A categorical scale is listed as one entry per category, labelled with the label
    /// of the category beside a swatch of its colour, followed by an entry for each of
    /// its out-of-range keys that is shown; these are ordinary entries, which a legend
    /// panel merges with any other entry of the same label and look, and a legend inside
    /// a plot area merges with nothing. A continuous, discrete or indexed scale
    /// is drawn as a vertical bar `rows` entry rows long in one column, ticked on the side
    /// of the labels and titled along the bar beyond its tick labels, as a colourbar of the
    /// scale is drawn; each of its out-of-range keys that is shown is an entry row of its
    /// own, a swatch beside a label, directly above the bar (the above key) or below it
    /// (the below or outside key, then the non-finite key). On a row of its own, the bar is
    /// horizontal, spans the width of the legend and is titled below its tick labels.
    /// Clicking the item does nothing, because a scale is not an artist.
    ColourScale {
        /// The node identifier of the colour scale.
        colour_scale: NodeId,
        /// The number of entry rows along which a standing bar runs: at least 1. It is
        /// ignored by a categorical scale, which lists one entry per category, and by an
        /// item on a row of its own, whose bar lies across the legend; it is validated
        /// whatever the kind of the scale or the row of the item.
        rows: u32,
    },
}

/// The sample of a legend item that stands for no artist.
///
/// In JSON a sample is an object whose `type` names the variant, such as
/// `{"type": "swatch", "colour": "#e69f00"}`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum LegendSample {
    /// A sample drawn as the sample of a series is drawn: a horizontal line with a
    /// marker at its centre. A hidden line leaves only the marker, and a hidden marker
    /// leaves only the line. A line colour of `auto` is the
    /// ink in which the axes and labels of the figure are drawn, because the item belongs
    /// to no axes whose colour order could supply one, and a marker colour of `auto`
    /// takes the line colour, as it does for a series.
    Line {
        /// The style of the line.
        line: LineStyle,
        /// The style of the marker at the centre of the line.
        marker: MarkerStyle,
    },
    /// A square of a colour outlined in thin black, smaller than its row so that a
    /// margin separates it from the swatches of neighbouring rows. It is the sample that
    /// the category of a categorical scale draws, so in a legend panel a swatch of the
    /// same label and colour as a category is merged with the entry of the category.
    Swatch {
        /// The colour of the rectangle.
        colour: Colour,
    },
}

impl LegendSample {
    /// Returns a sample of a solid line of the given colour, without a marker.
    pub fn line(colour: Colour) -> Self {
        LegendSample::Line {
            line: LineStyle {
                colour: ColourSpec::Rgba { colour },
                ..LineStyle::default()
            },
            marker: MarkerStyle::default(),
        }
    }

    /// Returns a sample of a single filled marker of the given shape and colour, outlined
    /// 0.75 points wide in that colour, without a line.
    pub fn marker(shape: MarkerShape, colour: Colour) -> Self {
        LegendSample::Line {
            line: LineStyle {
                visible: false,
                colour: ColourSpec::Rgba { colour },
                ..LineStyle::default()
            },
            marker: MarkerStyle {
                visible: true,
                shape,
                face: FillStyle::default(),
                edge: LineStyle::default(),
                ..MarkerStyle::default()
            },
        }
    }

    /// Returns a sample of an outlined square of the given colour.
    pub fn swatch(colour: Colour) -> Self {
        LegendSample::Swatch { colour }
    }
}

/// How the entries of a legend are arranged in columns.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub struct LegendEntryLayout {
    /// The number of columns.
    pub columns: LegendEntryColumns,
    /// The order in which the entries fill the columns.
    pub order: LegendEntryOrder,
}

impl Default for LegendEntryLayout {
    /// Returns a single column filled from top to bottom, which is the layout of an
    /// inside legend by default.
    fn default() -> Self {
        Self {
            columns: LegendEntryColumns::Count(1),
            order: LegendEntryOrder::ColumnMajor,
        }
    }
}

/// The number of columns in which the entries of a legend are arranged.
///
/// In JSON the number is an object whose `type` names the variant, such as
/// `{"type": "auto"}` or `{"type": "count", "count": 3}`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum LegendEntryColumns {
    /// The fewest columns in which the entries fit the height available to the legend.
    Auto,
    /// A fixed number of columns, which must be at least one.
    #[serde(with = "flat::count")]
    #[schemars(with = "flat::count::Property<u32>")]
    Count(u32),
}

/// The order in which the entries of a legend fill its columns.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum LegendEntryOrder {
    /// Each column is filled from top to bottom before the next column is started.
    #[default]
    ColumnMajor,
    /// Each row is filled from left to right before the next row is started.
    RowMajor,
}

/// The placement of a legend inside the plot area of its axes.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum LegendLocation {
    /// The top-right corner.
    #[default]
    NorthEast,
    /// The top-left corner.
    NorthWest,
    /// The bottom-right corner.
    SouthEast,
    /// The bottom-left corner.
    SouthWest,
    /// The centre of the top edge.
    North,
    /// The centre of the bottom edge.
    South,
    /// The centre of the right edge.
    East,
    /// The centre of the left edge.
    West,
    /// The centre. A legend inside a plot area at this location covers the data at the
    /// centre of the plot.
    Centre,
    /// The corner that overlaps the least data.
    Best,
}
