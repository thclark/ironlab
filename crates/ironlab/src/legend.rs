//! The handles to a panel and to the legend it holds.

use ironlab_ir::{
    Legend, LegendEntries, LegendEntryColumns, LegendEntryOrder, LegendItem, LegendSample, NodeId,
    Panel, PanelColourbar, PanelContent, PanelLegend, PanelLocation, Text, TitleAlign,
};

use crate::colourbar::PanelColourbarMut;
use crate::figure::{set_title, set_title_align, set_title_visible};

/// A handle to one panel of a figure, returned by [`Figure::panel`](crate::Figure::panel)
/// and [`Figure::panel_span`](crate::Figure::panel_span), through which its placement and
/// its content are set.
///
/// A panel occupies cells of the figure's tile layout, as an axes does, and holds one key:
/// a legend, set with [`legend`](PanelMut::legend), or a colourbar, set with
/// [`colourbar`](PanelMut::colourbar). A panel created without a call to either holds a
/// legend with the default settings.
///
/// Like [`AxesMut`](crate::AxesMut), the handle borrows the figure mutably, so it is
/// short-lived: keep its [`id`](PanelMut::id) to point axes at the panel later.
///
/// ```
/// use ironlab::prelude::*;
///
/// let mut fig = Figure::new().tiles(1, 2);
/// let key = fig
///     .panel(0, 1)
///     .align(PanelLocation::NorthWest)
///     .legend()
///     .boxed(false)
///     .id();
/// assert_eq!(fig.panel(0, 1).id(), key);
/// ```
#[derive(Debug)]
pub struct PanelMut<'f> {
    pub(crate) fig: &'f mut ironlab_ir::Figure,
    pub(crate) id: NodeId,
}

impl<'f> PanelMut<'f> {
    /// Creates a handle to the panel with the given identifier, which must be a panel of
    /// the figure.
    pub(crate) fn new(fig: &'f mut ironlab_ir::Figure, id: NodeId) -> Self {
        Self { fig, id }
    }
}

impl PanelMut<'_> {
    /// Returns the node identifier of the panel, which axes name to list their entries
    /// in it.
    #[must_use]
    pub fn id(&self) -> NodeId {
        self.id
    }

    /// Sets where the content is placed within the panel. The default is the centre.
    ///
    /// ```
    /// use ironlab::prelude::*;
    ///
    /// let mut fig = Figure::new().tiles(1, 2);
    /// fig.panel(0, 1).align(PanelLocation::NorthWest);
    /// ```
    pub fn align(&mut self, location: PanelLocation) -> &mut Self {
        self.panel().location = location;
        self
    }

    /// Shows or hides the panel, keeping its title and its content. A hidden panel draws
    /// nothing and keeps its cells: a row or column sized by weight keeps its size, and a
    /// row or column that fits its content takes no room for the panel. Axes that list
    /// their entries in a hidden panel still do so, so they are listed nowhere until the
    /// panel is shown again.
    ///
    /// ```
    /// use ironlab::prelude::*;
    ///
    /// let mut fig = Figure::new().tiles(1, 2);
    /// fig.panel(0, 1).visible(false);
    /// ```
    pub fn visible(&mut self, visible: bool) -> &mut Self {
        self.panel().visible = visible;
        self
    }

    /// Sets the heading drawn at the top of the panel's content. In a framed legend the
    /// heading lies inside the border, above the entries; above a vertical colourbar that
    /// spans plots it lies in the margin above them, as an axes title does. The title is the
    /// panel's, so it stays when the content changes between a legend and a colourbar, and
    /// the viewer's tree names the panel by it.
    ///
    /// ```
    /// use ironlab::prelude::*;
    ///
    /// let mut fig = Figure::new().tiles(1, 2);
    /// fig.panel(0, 1).title("Key").legend();
    /// ```
    pub fn title(&mut self, title: impl Into<Text>) -> &mut Self {
        set_title(&mut self.panel().title, title.into(), Panel::TITLE_ALIGN);
        self
    }

    /// Shows or hides the title, keeping its text and its alignment. A hidden title takes
    /// no room, so the panel is laid out as it is without a title, and the viewer still
    /// names the panel by the text. A panel without a title is left as it is.
    pub fn title_visible(&mut self, visible: bool) -> &mut Self {
        set_title_visible(&mut self.panel().title, visible);
        self
    }

    /// Sets how the title is aligned with the content of the panel: with its left edge
    /// (the default), its centre or its right edge.
    ///
    /// ```
    /// use ironlab::prelude::*;
    ///
    /// let mut fig = Figure::new().tiles(1, 2);
    /// fig.panel(0, 1).title("Key").title_align(TitleAlign::Centre);
    /// ```
    pub fn title_align(&mut self, align: TitleAlign) -> &mut Self {
        set_title_align(&mut self.panel().title, align);
        self
    }

    /// Makes the content of the panel a legend, keeping the legend the panel already
    /// holds, and returns the handle through which the legend is set. A colourbar the panel
    /// holds is replaced by a legend with the default settings.
    ///
    /// ```
    /// use ironlab::prelude::*;
    ///
    /// let mut fig = Figure::new().tiles(2, 1);
    /// fig.panel(1, 0).legend().columns(LegendEntryColumns::Count(4));
    /// ```
    pub fn legend(&mut self) -> PanelLegendMut<'_> {
        let panel = self.panel();
        if !matches!(panel.content, PanelContent::Legend(_)) {
            panel.content = PanelContent::Legend(PanelLegend::default());
        }
        PanelLegendMut::new(self.fig, self.id)
    }

    /// Makes the content of the panel a colourbar that shows the colour scale with the
    /// given identifier (MATLAB's and matplotlib's `colorbar`), and returns the handle
    /// through which the colourbar is set.
    ///
    /// A colourbar the panel already holds keeps its orientation, its length and the
    /// placement of its title, and takes the new scale; a legend the panel holds is replaced
    /// by a vertical colourbar of automatic length, with the scale's title along it. The bar
    /// runs along the cells of the panel, so a panel spanning a row of axes, in a row whose
    /// size fits its content, shows one scale for the whole row. An identifier that names no colour
    /// scale is reported by [`Figure::validate`](crate::Figure::validate).
    ///
    /// ```
    /// use ironlab::prelude::*;
    ///
    /// let field = Matrix::from_fn(8, 8, |row, col| (row * col) as f64);
    /// let mut fig = Figure::new().tiles(1, 2).fit_col(1);
    /// fig.axes(0, 0).scalar_image(&field);
    /// let s = fig.axes(0, 0).colour_scale().title("Intensity").id();
    /// fig.panel(0, 1).colourbar(s);
    /// assert!(fig.validate().is_valid());
    /// ```
    pub fn colourbar(&mut self, scale: NodeId) -> PanelColourbarMut<'_> {
        let panel = self.panel();
        match &mut panel.content {
            PanelContent::Colourbar(colourbar) => colourbar.colour_scale = scale,
            PanelContent::Legend(_) => {
                panel.content = PanelContent::Colourbar(PanelColourbar {
                    colour_scale: scale,
                    ..PanelColourbar::default()
                });
            }
        }
        PanelColourbarMut::new(self.fig, self.id)
    }

    /// Returns the panel, which exists because the handle is only created for a panel of
    /// the figure.
    fn panel(&mut self) -> &mut Panel {
        self.fig
            .panel_mut(self.id)
            .expect("a panel handle names a panel of the figure")
    }
}

/// A handle to the legend held by one panel of a figure, returned by
/// [`PanelMut::legend`], through which its properties are set.
///
/// The legend lists the entries of every axes whose legend names the panel (see
/// [`AxesMut::legend_in`](crate::AxesMut::legend_in)). Entries of different axes with the
/// same label and the same look are listed once.
///
/// The handle borrows the figure mutably, so it is short-lived: keep its
/// [`id`](PanelLegendMut::id), which is the identifier of the panel, to point axes at the
/// panel later. Property setters return the handle so that they can be chained.
///
/// ```
/// use ironlab::prelude::*;
///
/// let x = linspace(0.0, 1.0, 11);
/// let mut fig = Figure::new().tiles(2, 2).row_weights([3.0, 1.0]);
/// let key = fig.panel_span(1, 0, 1, 2).legend().id();
/// for col in 0..2 {
///     let mut ax = fig.axes(0, col);
///     ax.plot(&x, &x).label("Linear");
///     ax.legend_in(key);
/// }
/// ```
#[derive(Debug)]
pub struct PanelLegendMut<'f> {
    pub(crate) fig: &'f mut ironlab_ir::Figure,
    pub(crate) id: NodeId,
}

impl<'f> PanelLegendMut<'f> {
    /// Creates a handle to the legend of the panel with the given identifier, which must
    /// be a panel of the figure that holds a legend.
    pub(crate) fn new(fig: &'f mut ironlab_ir::Figure, id: NodeId) -> Self {
        Self { fig, id }
    }
}

impl PanelLegendMut<'_> {
    /// Returns the node identifier of the panel, which axes name to list their entries
    /// in it.
    #[must_use]
    pub fn id(&self) -> NodeId {
        self.id
    }

    /// Sets whether the area of the panel is outlined by a border, which is the default.
    /// The border is drawn as the frame of an axes is drawn, and continues the edges of the
    /// frames of the axes in the panel's rows and columns, because the area of the panel is
    /// aligned with their plot areas.
    ///
    /// ```
    /// use ironlab::prelude::*;
    ///
    /// let mut fig = Figure::new().tiles(1, 2);
    /// fig.panel(0, 1).legend().boxed(false);
    /// ```
    pub fn boxed(&mut self, on: bool) -> &mut Self {
        self.panel().frame.visible = on;
        self
    }

    /// Sets the number of columns in which the entries are arranged.
    ///
    /// ```
    /// use ironlab::prelude::*;
    ///
    /// let mut fig = Figure::new().tiles(2, 1);
    /// fig.panel(1, 0).legend().columns(LegendEntryColumns::Count(4));
    /// ```
    pub fn columns(&mut self, columns: LegendEntryColumns) -> &mut Self {
        self.panel().layout.columns = columns;
        self
    }

    /// Sets the order in which the entries fill the columns.
    ///
    /// ```
    /// use ironlab::prelude::*;
    ///
    /// let mut fig = Figure::new().tiles(2, 1);
    /// fig.panel(1, 0)
    ///     .legend()
    ///     .columns(LegendEntryColumns::Count(3))
    ///     .order(LegendEntryOrder::RowMajor);
    /// ```
    pub fn order(&mut self, order: LegendEntryOrder) -> &mut Self {
        self.panel().layout.order = order;
        self
    }

    /// Sets which entries the panel lists, and in what order.
    ///
    /// `LegendEntries::Auto`, the default, lists every artist with a label of the
    /// axes that name the panel, merged by label and look, in the reading order of the
    /// layout. An explicit list names exactly the items to list, in their order. The
    /// item setters [`item`](PanelLegendMut::item),
    /// [`full_row`](PanelLegendMut::full_row) and
    /// [`custom_item`](PanelLegendMut::custom_item) build such a list one item at a time.
    ///
    /// ```
    /// use ironlab::prelude::*;
    ///
    /// let mut fig = Figure::new().tiles(2, 1);
    /// fig.panel(1, 0).legend().entries(LegendEntries::Explicit(vec![LegendItem::custom(
    ///     LegendSample::swatch(Colour::rgb(0.9, 0.6, 0.0)),
    ///     "Upper surface",
    /// )]));
    /// ```
    pub fn entries(&mut self, entries: LegendEntries) -> &mut Self {
        self.panel().entries = entries;
        self
    }

    /// Appends an item to the explicit list of entries of the panel, starting an empty
    /// list if the entries are automatic.
    ///
    /// The item is either a [`LegendItem`], appended as it is, or a node identifier, which
    /// is resolved when the call is made: the identifier of a colour scale of the figure
    /// lists that scale, and any other identifier lists the artist it names, labelled by
    /// its label beside the sample drawn for it, so that validation reports an identifier
    /// that names no artist.
    ///
    /// The artist may belong to any axes of the figure. The item also stands for every
    /// artist of the axes that name the panel whose label and look match it, so that
    /// clicking it in the viewer hides or shows a series drawn in several axes at once.
    ///
    /// A colour scale may be any scale of the figure, whether or not an artist uses it. A
    /// categorical scale is listed as one entry per category, and any other scale as a
    /// vertical bar five entry rows long in one column, ticked and titled along its length
    /// as its colourbar is, with each key it shows as an entry row of its own (see the
    /// colour guide); `LegendItem::colour_scale(id).with_rows(n)` asks for another length.
    ///
    /// Items are listed in the order they are appended, whatever the order in which their
    /// artists are drawn, so a reference series drawn last, on top of the others, can be
    /// listed first.
    ///
    /// ```
    /// use ironlab::prelude::*;
    ///
    /// let x = linspace(0.0, 1.0, 11);
    /// let mut fig = Figure::new().tiles(2, 1);
    /// let mut ax = fig.axes(0, 0);
    /// let member = ax.plot(&x, &x).label("Member").id();
    /// let reference = ax.plot(&x, &x).label("Reference").id();
    /// let speed = fig.colour_scale().limits(0.0, 1.0).title("Speed (m/s)").id();
    /// fig.panel(1, 0).legend().item(reference).item(member).item(speed);
    /// assert!(fig.validate().is_valid());
    /// ```
    pub fn item(&mut self, item: impl Into<LegendItemRef>) -> &mut Self {
        let item = self.resolve(item.into(), false);
        let panel = self.panel();
        match &mut panel.entries {
            LegendEntries::Explicit(items) => items.push(item),
            LegendEntries::Auto => panel.entries = LegendEntries::Explicit(vec![item]),
        }
        self
    }

    /// Returns the item that a reference stands for, on a row of its own when `full_row`
    /// (and as given when it is a whole item): a scale item for the identifier of a colour
    /// scale of the figure, and an artist item for any other identifier.
    fn resolve(&self, item: LegendItemRef, full_row: bool) -> LegendItem {
        match item {
            LegendItemRef::Item(item) => item,
            LegendItemRef::Id(id) => {
                let item = if self.fig.colour_scale(id).is_some() {
                    LegendItem::colour_scale(id)
                } else {
                    LegendItem::artist(id)
                };
                LegendItem { full_row, ..item }
            }
        }
    }

    /// Appends an item that lists an artist or a colour scale on a row of its own,
    /// spanning every column, to the explicit list of entries of the panel, resolving the
    /// identifier as [`item`](PanelLegendMut::item) does. The label of the item does not
    /// set the width of any column. A categorical scale on a row of its own puts each of
    /// its entries on a row of its own, and any other scale lies as a horizontal bar
    /// across the width of the legend.
    ///
    /// ```
    /// use ironlab::prelude::*;
    ///
    /// let x = linspace(0.0, 1.0, 11);
    /// let mut fig = Figure::new().tiles(2, 1);
    /// let mut ax = fig.axes(0, 0);
    /// let small = ax.plot(&x, &x).label("Small").id();
    /// let large = ax.plot(&x, &x).label("Large").id();
    /// let base = ax.plot(&x, &x).label("Base case, drawn on top").id();
    /// fig.panel(1, 0)
    ///     .legend()
    ///     .full_row(base)
    ///     .item(small)
    ///     .item(large)
    ///     .columns(LegendEntryColumns::Count(2));
    /// ```
    pub fn full_row(&mut self, id: NodeId) -> &mut Self {
        let item = self.resolve(LegendItemRef::Id(id), true);
        self.item(item)
    }

    /// Appends an item that shows a sample and a label and stands for no artist to the
    /// explicit list of entries of the panel, as [`item`](PanelLegendMut::item) does.
    ///
    /// Such an item explains an encoding that many artists share, such as a marker shape
    /// that stands for a kind of point whatever its colour. A panel that no axes names
    /// may list such items alone, as a second key.
    ///
    /// ```
    /// use ironlab::prelude::*;
    ///
    /// let grey = Colour::rgb(0.45, 0.45, 0.45);
    /// let mut fig = Figure::new().tiles(2, 1);
    /// fig.panel(1, 0)
    ///     .legend()
    ///     .custom_item(LegendSample::marker(Marker::Square, grey), "Transition")
    ///     .custom_item(LegendSample::marker(Marker::TriangleUp, grey), "Separation")
    ///     .custom_item(LegendSample::swatch(Colour::rgb(0.9, 0.6, 0.0)), "Upper surface");
    /// assert!(fig.validate().is_valid());
    /// ```
    pub fn custom_item(&mut self, sample: LegendSample, label: impl Into<Text>) -> &mut Self {
        self.item(LegendItem::custom(sample, label))
    }

    /// Points the legend of every axes the figure has when this is called at this panel,
    /// replacing any legend inside their plot areas. Axes created afterwards are not
    /// affected.
    ///
    /// ```
    /// use ironlab::prelude::*;
    ///
    /// let x = linspace(0.0, 1.0, 11);
    /// let mut fig = Figure::new().tiles(1, 3);
    /// for col in 0..2 {
    ///     fig.axes(0, col).plot(&x, &x).label("Linear");
    /// }
    /// fig.panel(0, 2).legend().collect_all();
    /// assert!(fig.validate().warnings.is_empty());
    /// ```
    pub fn collect_all(&mut self) -> &mut Self {
        for axes in &mut self.fig.axes {
            axes.legend = Some(Legend::Panel(self.id));
        }
        self
    }

    /// Returns the legend of the panel, which exists because the handle is only created
    /// for a panel of the figure that holds a legend.
    fn panel(&mut self) -> &mut PanelLegend {
        let panel = self
            .fig
            .panel_mut(self.id)
            .expect("a panel legend handle names a panel of the figure");
        match &mut panel.content {
            PanelContent::Legend(legend) => legend,
            PanelContent::Colourbar(_) => {
                unreachable!("a panel legend handle names a panel that holds a legend")
            }
        }
    }
}

/// What [`PanelLegendMut::item`] appends: a whole [`LegendItem`], or a node identifier
/// that the call resolves to an item listing a colour scale or an artist.
#[derive(Debug, Clone, PartialEq)]
pub enum LegendItemRef {
    /// A node identifier: of a colour scale of the figure, which the item shows, or of an
    /// artist, which the item lists.
    Id(NodeId),
    /// An item, appended as it is.
    Item(LegendItem),
}

impl From<NodeId> for LegendItemRef {
    fn from(id: NodeId) -> Self {
        LegendItemRef::Id(id)
    }
}

impl From<LegendItem> for LegendItemRef {
    fn from(item: LegendItem) -> Self {
        LegendItemRef::Item(item)
    }
}
