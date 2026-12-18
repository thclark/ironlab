//! The figure builder.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::OnceLock;

use ironlab_ir::{
    Axes, Cell, Colour, Dimension, NodeId, Panel, PanelContent, PanelLegend, PanelLocation,
    Parameter, Projection, Text, Title, TitleAlign, TrackSize, ValidationReport,
};
use ironlab_text::TextEngine;

use crate::axes::AxesMut;
use crate::colour_scale::{self, ColourScaleMut};
use crate::data::{DataArrayMut, DataSource};
use crate::error::Error;
use crate::legend::PanelMut;
use crate::{Embolden, ExportReport, PdfExport, PngExport, SceneWarning};

/// A figure: a page of a fixed physical size holding axes arranged in a grid of tiles.
///
/// Figure-level properties are set with consuming builder methods when the figure is
/// created, and axes are then obtained with [`axes`](Figure::axes),
/// [`axes3`](Figure::axes3) or [`axes_span`](Figure::axes_span).
///
/// ```
/// use ironlab::prelude::*;
///
/// # fn main() -> Result<(), ironlab::Error> {
/// let mut fig = Figure::new()
///     .size_mm(160.0, 60.0)
///     .tiles(1, 2)
///     .title("Two panels")
///     .font_size_pt(8.0);
/// fig.axes(0, 0).plot([0.0, 1.0], [0.0, 1.0]);
/// fig.axes(0, 1).plot([0.0, 1.0], [1.0, 0.0]);
/// fig.link_all_y()?;
/// # Ok(())
/// # }
/// ```
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Figure {
    ir: ironlab_ir::Figure,
}

impl Figure {
    /// Creates an empty figure with default properties: 160 mm by 100 mm, a base font
    /// size of 9 pt, a white background and a layout of one tile.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Sets the physical width and height of the figure in millimetres.
    #[must_use]
    pub fn size_mm(mut self, width: f64, height: f64) -> Self {
        self.ir.size.width_mm = width;
        self.ir.size.height_mm = height;
        self
    }

    /// Sets the title drawn above all axes (MATLAB's `sgtitle`).
    ///
    /// Segments of the title delimited by `$…$` are typeset as LaTeX mathematics; pass
    /// [`Text::plain`] to render dollar signs literally.
    #[must_use]
    pub fn title(mut self, title: impl Into<Text>) -> Self {
        set_title(&mut self.ir.title, title.into(), TitleAlign::Centre);
        self
    }

    /// Sets how the title is aligned with the page inside its padding: centred on it (the
    /// default), or with its left or right edge on the left or right edge of it.
    ///
    /// ```
    /// use ironlab::prelude::*;
    ///
    /// let fig = Figure::new()
    ///     .title("Section pressures")
    ///     .title_align(TitleAlign::Left);
    /// assert!(fig.validate().is_valid());
    /// ```
    #[must_use]
    pub fn title_align(mut self, align: TitleAlign) -> Self {
        set_title_align(&mut self.ir.title, align);
        self
    }

    /// Shows or hides the title, keeping its text and its alignment. A hidden title takes
    /// no room, so the figure is laid out as it is without a title, and the viewer still
    /// names the figure by the text. A figure without a title is left as it is.
    #[must_use]
    pub fn title_visible(mut self, visible: bool) -> Self {
        set_title_visible(&mut self.ir.title, visible);
        self
    }

    /// Sets how much heavier than designed the figure is drawn: the rendering of its text
    /// and the thickness of its lines and edges, but not the size of its markers, the length
    /// of its ticks or its spacing.
    ///
    /// An export can draw the figure at another step without changing it, through
    /// [`PdfExport::embolden`] and [`PngExport::embolden`].
    #[must_use]
    pub fn embolden(mut self, embolden: Embolden) -> Self {
        self.ir.embolden = embolden;
        self
    }

    /// Sets the base font size in points, from which title and tick label sizes are
    /// scaled.
    #[must_use]
    pub fn font_size_pt(mut self, size: f64) -> Self {
        self.ir.font_size_pt = size;
        self
    }

    /// Sets the number of rows and columns of tiles in which axes are placed (MATLAB's
    /// `tiledlayout`).
    ///
    /// Axes placed outside the layout are not rejected when they are created; they
    /// are reported by [`validate`](Figure::validate).
    #[must_use]
    pub fn tiles(mut self, rows: u32, cols: u32) -> Self {
        self.ir.layout.rows = rows;
        self.ir.layout.cols = cols;
        self
    }

    /// Sets the sizes of the rows of tiles, from the top.
    ///
    /// Each size is a weight, given as a number, or [`TrackSize::Fit`]. The margins of the
    /// axes are taken out of the height of the figure first; the fitted rows then take the
    /// height that their legend panels need, and the plot areas of the weighted rows share
    /// the rest in proportion to their weights. A row without a size, because fewer sizes
    /// than rows are given, has a weight of one, so equal weights give the same layout as
    /// none. Weights that are not finite and positive, or more sizes than rows, are
    /// reported by
    /// [`validate`](Figure::validate).
    ///
    /// ```
    /// use ironlab::prelude::*;
    ///
    /// // The plots of the top row are three times the height of those of the bottom row.
    /// let fig = Figure::new().tiles(2, 1).row_weights([3.0, 1.0]);
    /// assert_eq!(
    ///     fig.ir().layout.row_weights,
    ///     vec![TrackSize::Weight(3.0), TrackSize::Weight(1.0)]
    /// );
    ///
    /// // Two rows of plots, and a row as tall as the legend panel it holds.
    /// let fig = Figure::new()
    ///     .tiles(3, 1)
    ///     .row_weights([TrackSize::Weight(1.0), TrackSize::Weight(1.0), TrackSize::Fit]);
    /// ```
    #[must_use]
    pub fn row_weights(mut self, weights: impl IntoIterator<Item = impl Into<TrackSize>>) -> Self {
        self.ir.layout.row_weights = weights.into_iter().map(Into::into).collect();
        self
    }

    /// Fits the height of a row to the content of the legend panels in it, keeping the
    /// sizes of the other rows.
    ///
    /// A fitted row is as tall as the entries of the tallest panel that lies in that row
    /// alone, with its border and the margins that align it with the plot areas around
    /// it, so the panel neither clips its entries nor leaves space empty. The weighted
    /// rows share the rest of the height. An axes that lies in fitted rows alone is
    /// reported by [`validate`](Figure::validate), because an axes has no content height
    /// of its own.
    ///
    /// ```
    /// use ironlab::prelude::*;
    ///
    /// let fig = Figure::new().tiles(3, 1).fit_row(2);
    /// assert_eq!(
    ///     fig.ir().layout.row_weights,
    ///     vec![TrackSize::Weight(1.0), TrackSize::Weight(1.0), TrackSize::Fit]
    /// );
    /// ```
    #[must_use]
    pub fn fit_row(mut self, row: u32) -> Self {
        fit(&mut self.ir.layout.row_weights, row);
        self
    }

    /// Fits the width of a column to the content of the legend panels in it, keeping the
    /// sizes of the other columns, as [`fit_row`](Figure::fit_row) does for a row.
    ///
    /// ```
    /// use ironlab::prelude::*;
    ///
    /// let fig = Figure::new().tiles(1, 2).fit_col(1);
    /// assert_eq!(
    ///     fig.ir().layout.col_weights,
    ///     vec![TrackSize::Weight(1.0), TrackSize::Fit]
    /// );
    /// ```
    #[must_use]
    pub fn fit_col(mut self, col: u32) -> Self {
        fit(&mut self.ir.layout.col_weights, col);
        self
    }

    /// Sets the sizes of the columns of tiles, from the left, as
    /// [`row_weights`](Figure::row_weights) does for the rows.
    ///
    /// ```
    /// use ironlab::prelude::*;
    ///
    /// // Two wide columns of plots and a narrow column for a legend panel.
    /// let fig = Figure::new().tiles(1, 3).col_weights([2.0, 2.0, 1.0]);
    /// assert_eq!(
    ///     fig.ir().layout.col_weights,
    ///     vec![TrackSize::Weight(2.0), TrackSize::Weight(2.0), TrackSize::Weight(1.0)]
    /// );
    /// ```
    #[must_use]
    pub fn col_weights(mut self, weights: impl IntoIterator<Item = impl Into<TrackSize>>) -> Self {
        self.ir.layout.col_weights = weights.into_iter().map(Into::into).collect();
        self
    }

    /// Sets a named parameter that describes the figure, replacing any parameter of the
    /// same name.
    ///
    /// Parameters do not affect drawing; they are saved with the figure so that
    /// collections of figures can be sorted, filtered and searched. A value may be a
    /// `bool`, an integer (`i32` or `i64`), an `f64` or a string, and keeps that kind
    /// when it is saved in either format. A name that is empty, or a number that is not
    /// finite, is reported by [`validate`](Figure::validate).
    ///
    /// ```
    /// use ironlab::prelude::*;
    ///
    /// let fig = Figure::new()
    ///     .parameter("reynolds_number", 1e5)
    ///     .parameter("mesh_cells", 250_000)
    ///     .parameter("solver", "k–ω SST")
    ///     .parameter("converged", true);
    /// assert_eq!(fig.parameters()["mesh_cells"], Parameter::Integer(250_000));
    /// ```
    #[must_use]
    pub fn parameter(mut self, name: impl Into<String>, value: impl Into<Parameter>) -> Self {
        self.ir.parameters.insert(name.into(), value.into());
        self
    }

    /// Returns the parameters of the figure, in ascending order of name.
    #[must_use]
    pub fn parameters(&self) -> &BTreeMap<String, Parameter> {
        &self.ir.parameters
    }

    /// Adds a tag describing the figure, keeping the tags it already has.
    ///
    /// A tag is what a parameter cannot be: a figure carries any number of them, and none
    /// of them is a name with a value under it. "surface" and "3d" are tags; the Reynolds
    /// number is a parameter. Like parameters, tags are never drawn; they are saved with
    /// the figure so that collections of figures can be filtered and grouped by them in
    /// the figure browser.
    ///
    /// Tags are compared exactly, so tags differing only in case are distinct. A tag that
    /// is empty, or one added twice, is kept and reported by
    /// [`validate`](Figure::validate).
    ///
    /// ```
    /// use ironlab::prelude::*;
    ///
    /// let fig = Figure::new().tag("surface").tag("3d");
    /// assert_eq!(fig.tags(), ["surface", "3d"]);
    /// assert!(fig.validate().is_valid());
    /// ```
    #[must_use]
    pub fn tag(mut self, tag: impl Into<String>) -> Self {
        self.ir.tags.push(tag.into());
        self
    }

    /// Returns the tags of the figure, in the order they were given.
    #[must_use]
    pub fn tags(&self) -> &[String] {
        &self.ir.tags
    }

    /// Adds a named data array to the figure and returns a handle to it, whose
    /// [`id`](DataArrayMut::id) plotting calls and setters accept in place of values.
    ///
    /// Every artist given the identifier shares the array, so a long record plotted in
    /// several axes, or by several artists, is stored once, and an edit of the array
    /// changes every artist that refers to it. The values are copied, so the caller's
    /// values may be dropped or changed afterwards. The name identifies the array to tools
    /// such as the inspector of the viewer and is never drawn.
    ///
    /// An array created here is never deleted by the builder, even when a setter replaces
    /// it and no artist refers to it any more, because the caller holds its identifier and
    /// may plot it again. An array that no artist refers to is reported by
    /// [`validate`](Figure::validate) with the warning `UnusedData`, which never prevents
    /// an export.
    ///
    /// Given the identifier of a data array the figure already holds, the call names that
    /// array and copies nothing; an identifier that names no data array is returned as it
    /// is, and validation reports it wherever it is used.
    ///
    /// ```
    /// use ironlab::prelude::*;
    ///
    /// let t = linspace(0.0, 10.0, 1001);
    /// let p: Vec<f64> = t.iter().map(|t| t.sin()).collect();
    /// let q: Vec<f64> = t.iter().map(|t| t.cos()).collect();
    ///
    /// let mut fig = Figure::new().tiles(2, 1);
    /// let time = fig.data("time (s)", &t).id();
    /// fig.axes(0, 0).plot(time, &p).label("p");
    /// fig.axes(1, 0).plot(time, &q).label("q");
    /// assert_eq!(fig.ir().data.len(), 3, "the time base is stored once");
    /// assert!(fig.validate().is_valid());
    /// ```
    pub fn data(
        &mut self,
        name: impl Into<String>,
        values: impl Into<DataSource>,
    ) -> DataArrayMut<'_> {
        let id = values.into().store(&mut self.ir);
        let mut handle = DataArrayMut::new(&mut self.ir, id);
        handle.name(name);
        handle
    }

    /// Adds a continuous colour scale to the figure and returns a handle to it, whose
    /// [`id`](ColourScaleMut::id) the `colour_scale` setters of artist handles accept.
    ///
    /// The scale has the defaults of its kind: viridis between automatic limits in linear
    /// space, which clamps values beyond its limits to its end colours and draws nothing
    /// for a value that is not finite. Automatic limits are the exact range of the values
    /// of every artist that names the scale, in every axes, so artists in several axes
    /// that name one scale share its colours: this is how a row of plots is given one
    /// colour scale. [`ColourScaleMut::discrete`] and [`ColourScaleMut::bands`] make the
    /// scale discrete.
    ///
    /// A scale that no artist names is valid, because a colourbar may show a scale of its
    /// own.
    ///
    /// ```
    /// use ironlab::prelude::*;
    ///
    /// let x = linspace(0.0, 1.0, 11);
    /// let z = Matrix::from_fn(x.len(), x.len(), |row, col| x[col] - x[row]);
    ///
    /// let mut fig = Figure::new().tiles(1, 2);
    /// let shared = fig.colour_scale().colourmap(Colourmap::Coolwarm).title("Difference").id();
    /// fig.axes(0, 0).surface(&x, &x, &z).colour_scale(shared);
    /// fig.axes(0, 1).contourf(&x, &x, &z).colour_scale(shared);
    /// assert_eq!(fig.ir().colour_scales.len(), 1);
    /// ```
    pub fn colour_scale(&mut self) -> ColourScaleMut<'_> {
        ColourScaleMut::add(&mut self.ir, colour_scale::continuous())
    }

    /// Adds an indexed colour scale to the figure: a palette of which a whole number `i`
    /// takes entry `i`, as an indexed image takes its colours from a colourmap (MATLAB's
    /// `image` with an indexed array).
    ///
    /// Any other value, a fractional one included, names no entry and is a validation
    /// error by default; [`ColourScaleMut::outside`] chooses another policy, such as a
    /// clamp for indices computed as floating-point numbers. An 8-bit value always names
    /// an entry of a 256-entry palette. [`ColourmapSample::sample`](crate::ColourmapSample::sample)
    /// builds a palette from a colourmap.
    ///
    /// ```
    /// use ironlab::prelude::*;
    ///
    /// let mut fig = Figure::new();
    /// let terrain = fig
    ///     .indexed_scale([
    ///         Colour::rgb(0.2, 0.4, 0.8), // water
    ///         Colour::rgb(0.3, 0.6, 0.2), // land
    ///         Colour::WHITE,              // ice
    ///     ])
    ///     .id();
    /// let codes = ByteMatrix::from_rows(&[[0, 1, 1], [1, 2, 2]]);
    /// fig.axes(0, 0).scalar_image(&codes).colour_scale(terrain);
    /// assert!(fig.validate().is_valid());
    /// ```
    pub fn indexed_scale(
        &mut self,
        colours: impl IntoIterator<Item = Colour>,
    ) -> ColourScaleMut<'_> {
        ColourScaleMut::add(&mut self.ir, colour_scale::indexed(colours))
    }

    /// Adds a categorical colour scale to the figure, built from pairs of a colour and the
    /// label of its category: a whole number `i` takes category `i`, in the order given.
    ///
    /// Every category is labelled, so that a key can tell every category apart. As for an
    /// indexed scale, a value that names no category is a validation error by default.
    ///
    /// ```
    /// use ironlab::prelude::*;
    ///
    /// let mut fig = Figure::new();
    /// let status = fig
    ///     .categorical_scale([
    ///         (Colour::rgb(0.0, 0.6, 0.3), "converged"),
    ///         (Colour::rgb(0.8, 0.2, 0.1), "diverged"),
    ///     ])
    ///     .id();
    /// let outcome = ByteMatrix::from_rows(&[[0, 0, 1], [0, 1, 1]]);
    /// fig.axes(0, 0).scalar_image(&outcome).colour_scale(status);
    /// assert!(fig.validate().is_valid());
    /// ```
    pub fn categorical_scale<T: Into<Text>>(
        &mut self,
        categories: impl IntoIterator<Item = (Colour, T)>,
    ) -> ColourScaleMut<'_> {
        ColourScaleMut::add(&mut self.ir, colour_scale::categorical(categories))
    }

    /// Returns the axes that occupies the tile at a zero-based row and column,
    /// creating a two-dimensional axes in that single tile if no axes occupies it.
    ///
    /// Calling this again with the same tile returns the same axes, and a tile covered
    /// by an axes that spans several tiles returns that axes. An existing axes keeps
    /// its projection, so a three-dimensional axes is returned unchanged.
    ///
    /// ```
    /// use ironlab::prelude::*;
    ///
    /// let mut fig = Figure::new().tiles(2, 1);
    /// let top = fig.axes(0, 0).id();
    /// assert_eq!(fig.axes(0, 0).id(), top);
    /// assert_ne!(fig.axes(1, 0).id(), top);
    /// ```
    pub fn axes(&mut self, row: u32, col: u32) -> AxesMut<'_> {
        let covers = |cell: &Cell| {
            row.checked_sub(cell.row)
                .is_some_and(|offset| offset < cell.row_span)
                && col
                    .checked_sub(cell.col)
                    .is_some_and(|offset| offset < cell.col_span)
        };
        let id = match self.ir.axes.iter().find(|axes| covers(&axes.cell)) {
            Some(axes) => axes.id,
            None => self.add_axes(Cell {
                row,
                col,
                ..Cell::default()
            }),
        };
        AxesMut::new(&mut self.ir, id)
    }

    /// Returns the axes that occupies the tile at a zero-based row and column as a
    /// three-dimensional axes, creating one if no axes occupies the tile.
    ///
    /// An existing two-dimensional axes is converted to three dimensions with the
    /// default view (azimuth −37.5°, elevation 30°), keeping its artists and
    /// properties; an existing three-dimensional axes keeps its view.
    pub fn axes3(&mut self, row: u32, col: u32) -> AxesMut<'_> {
        let mut axes = self.axes(row, col);
        axes.make_3d();
        axes
    }

    /// Returns the axes that occupies the tile at a zero-based row and column as a polar
    /// axes, creating one if no axes occupies the tile (MATLAB's `polaraxes`).
    ///
    /// An axes that is not yet polar is converted as [`AxesMut::make_polar`] converts it,
    /// keeping its artists, and both of its grids are turned on, so that the spokes and the
    /// circles that a polar plot is read by are drawn; a three-dimensional axes becomes
    /// cylindrical, with the grids that [`Figure::cylindrical_axes`] turns on. An existing
    /// polar axes keeps its view and its grids.
    ///
    /// ```
    /// use ironlab::prelude::*;
    ///
    /// let theta = linspace(0.0, 360.0, 73);
    /// let r: Vec<f64> = theta.iter().map(|t| 1.0 + t.to_radians().cos()).collect();
    /// let mut fig = Figure::new();
    /// fig.polar_axes(0, 0).theta_zero(ThetaZero::North).clockwise(true).plot(&theta, &r);
    /// assert!(fig.validate().is_valid());
    /// ```
    pub fn polar_axes(&mut self, row: u32, col: u32) -> AxesMut<'_> {
        let id = self.axes(row, col).id();
        self.polar(id)
    }

    /// Returns the axes that occupies the tile at a zero-based row and column as a
    /// cylindrical axes, creating one if no axes occupies the tile.
    ///
    /// In a cylindrical axes x is the angle about the z axis, y the distance from it and z
    /// the height. An axes that is not yet cylindrical is converted as
    /// [`AxesMut::make_cylindrical`] converts it, keeping its artists, and its x and y grids
    /// are turned on, so that the spokes and the circles on the floor, by which the angle and
    /// the radius are read, are drawn. An existing cylindrical axes keeps its camera, its
    /// polar view and its grids.
    ///
    /// ```
    /// use ironlab::prelude::*;
    ///
    /// let t = linspace(0.0, 720.0, 145);
    /// let r = vec![1.0; t.len()];
    /// let z: Vec<f64> = t.iter().map(|t| t / 360.0).collect();
    /// let mut fig = Figure::new();
    /// fig.cylindrical_axes(0, 0).plot3(&t, &r, &z);
    /// assert!(fig.validate().is_valid());
    /// ```
    pub fn cylindrical_axes(&mut self, row: u32, col: u32) -> AxesMut<'_> {
        let id = self.axes(row, col).id();
        self.curved(id, |axes| {
            axes.make_cylindrical();
        })
    }

    /// Returns the axes that occupies the tile at a zero-based row and column as a
    /// spherical axes, creating one if no axes occupies the tile.
    ///
    /// In a spherical axes x is the azimuth, y the polar angle and z the distance from the
    /// centre. An axes that is not yet spherical is converted as
    /// [`AxesMut::make_spherical`] converts it, keeping its artists, and all three of its
    /// grids are turned on, so that the spokes in the planes of the equator and the meridian,
    /// by which the angles are read, and the circles of constant radius in both planes are
    /// drawn. An existing spherical axes keeps its camera, its spherical view and its grids.
    pub fn spherical_axes(&mut self, row: u32, col: u32) -> AxesMut<'_> {
        let id = self.axes(row, col).id();
        self.curved(id, |axes| {
            axes.make_spherical();
        })
    }

    /// Returns the axes whose top-left tile is at a zero-based row and column as a polar axes
    /// spanning the given numbers of rows and columns, as [`Figure::axes_span`] places it and
    /// [`Figure::polar_axes`] converts it.
    pub fn polar_axes_span(
        &mut self,
        row: u32,
        col: u32,
        row_span: u32,
        col_span: u32,
    ) -> AxesMut<'_> {
        let id = self.axes_span(row, col, row_span, col_span).id();
        self.polar(id)
    }

    /// Converts the axes `id` to polar axes, as [`curved`](Self::curved) converts it.
    fn polar(&mut self, id: NodeId) -> AxesMut<'_> {
        self.curved(id, |axes| {
            axes.make_polar();
        })
    }

    /// Converts the axes `id` by `convert` and, when that changes its kind to polar, cylindrical
    /// or spherical, turns on the grids by which that kind is read: the x and y grids of a polar
    /// or cylindrical axes (the spokes and the circles), and every grid of a spherical axes (the
    /// spokes in both planes and the circles of constant radius). An axes that keeps its kind
    /// keeps its grids.
    fn curved(&mut self, id: NodeId, convert: impl FnOnce(&mut AxesMut<'_>)) -> AxesMut<'_> {
        let mut axes = AxesMut::new(&mut self.ir, id);
        let kind = |p: &Projection| std::mem::discriminant(p);
        let before = kind(&axes.axes().projection);
        convert(&mut axes);
        let ir = axes.axes();
        if kind(&ir.projection) != before {
            let grids = match ir.projection {
                Projection::Polar { .. } | Projection::Cylindrical { .. } => [true, true, false],
                Projection::Spherical { .. } => [true; 3],
                Projection::TwoD | Projection::ThreeD { .. } => [false; 3],
            };
            for (axis, on) in [&mut ir.x, &mut ir.y, &mut ir.z].into_iter().zip(grids) {
                axis.grid.visible |= on;
            }
        }
        axes
    }

    /// Returns the axes whose top-left tile is at a zero-based row and column, and
    /// makes it span the given numbers of rows and columns.
    ///
    /// A two-dimensional axes is created when no axes has that top-left tile.
    ///
    /// ```
    /// use ironlab::prelude::*;
    ///
    /// let mut fig = Figure::new().tiles(2, 2);
    /// let wide = fig.axes_span(0, 0, 1, 2).id();
    /// assert_eq!(fig.axes(0, 1).id(), wide);
    /// ```
    pub fn axes_span(&mut self, row: u32, col: u32, row_span: u32, col_span: u32) -> AxesMut<'_> {
        let cell = Cell {
            row,
            col,
            row_span,
            col_span,
        };
        let existing = self
            .ir
            .axes
            .iter_mut()
            .find(|axes| (axes.cell.row, axes.cell.col) == (row, col));
        let id = match existing {
            Some(axes) => {
                axes.cell = cell;
                axes.id
            }
            None => self.add_axes(cell),
        };
        AxesMut::new(&mut self.ir, id)
    }

    /// Returns the panel whose top-left tile is at a zero-based row and column, creating
    /// one in that single tile if there is none.
    ///
    /// A new panel centres its content and holds a legend, which is outlined by a border
    /// and arranges its entries in as few columns as fit the panel. Axes list their
    /// entries in it once their legend names it, with [`AxesMut::legend_in`] or
    /// [`PanelLegendMut::collect_all`](crate::PanelLegendMut::collect_all).
    ///
    /// The panel is placed in the tile whether or not an axes already covers it. A panel
    /// over an axes is drawn on top of the plot, and [`Figure::validate`] reports the pair
    /// with the warning `OverlappingCells`.
    ///
    /// ```
    /// use ironlab::prelude::*;
    ///
    /// let mut fig = Figure::new().tiles(1, 2);
    /// let key = fig.panel(0, 1).legend().boxed(false).id();
    /// assert_eq!(fig.panel(0, 1).id(), key);
    /// ```
    pub fn panel(&mut self, row: u32, col: u32) -> PanelMut<'_> {
        let id = match self.panel_at(row, col) {
            Some(index) => self.ir.panels[index].id,
            None => self.add_panel(Cell {
                row,
                col,
                ..Cell::default()
            }),
        };
        PanelMut::new(&mut self.ir, id)
    }

    /// Returns the panel whose top-left tile is at a zero-based row and column, and makes
    /// it span the given numbers of rows and columns.
    ///
    /// A panel is created, with the defaults of [`panel`](Figure::panel), when no panel
    /// has that top-left tile. As with `panel`, a panel whose cells cover a tile of an
    /// axes is placed there all the same and reported by [`Figure::validate`] with the
    /// warning `OverlappingCells`.
    ///
    /// ```
    /// use ironlab::prelude::*;
    ///
    /// // A legend panel across the full width of the bottom row.
    /// let mut fig = Figure::new().tiles(2, 2).row_weights([3.0, 1.0]);
    /// let key = fig.panel_span(1, 0, 1, 2).legend().id();
    /// assert_eq!(fig.panel(1, 0).id(), key);
    /// ```
    pub fn panel_span(&mut self, row: u32, col: u32, row_span: u32, col_span: u32) -> PanelMut<'_> {
        let cell = Cell {
            row,
            col,
            row_span,
            col_span,
        };
        let id = match self.panel_at(row, col) {
            Some(index) => {
                let panel = &mut self.ir.panels[index];
                panel.cell = cell;
                panel.id
            }
            None => self.add_panel(cell),
        };
        PanelMut::new(&mut self.ir, id)
    }

    /// Links the limits of the given axes along a dimension, so that zooming or
    /// panning one of them, or setting its limits, changes all of them.
    ///
    /// Linking axes that already belong to a group for that dimension merges the
    /// groups. The limits of every axes in the group are set to those of the first
    /// given axes.
    ///
    /// ```
    /// use ironlab::prelude::*;
    ///
    /// # fn main() -> Result<(), ironlab::Error> {
    /// let t = linspace(0.0, 10.0, 101);
    /// let decay: Vec<f64> = t.iter().map(|t| (-t / 3.0).exp()).collect();
    /// let growth: Vec<f64> = t.iter().map(|t| (t / 3.0).exp()).collect();
    ///
    /// let mut fig = Figure::new().tiles(1, 3);
    /// let left = fig.axes(0, 0).id();
    /// fig.axes(0, 0).plot(&t, &decay);
    /// fig.axes(0, 1).semilogy(&t, &growth);
    /// let right = fig.axes(0, 2).id();
    /// fig.axes(0, 2).plot(&t, &growth);
    ///
    /// // The outer panels share their time axis; the middle panel pans independently.
    /// fig.link(Dim::X, &[left, right])?;
    /// # Ok(())
    /// # }
    /// ```
    ///
    /// # Errors
    ///
    /// Returns [`Error::Ir`] when an identifier is not an axes of this figure, or when an
    /// axes of the group cannot show the limits it would take, such as limits that reach
    /// below zero on a logarithmic axis. Axes that cannot share limits cannot be linked,
    /// so the whole change is refused and no links are changed.
    pub fn link(&mut self, dim: Dimension, axes: &[NodeId]) -> Result<&mut Self, Error> {
        self.ir.link(dim, axes)?;
        Ok(self)
    }

    /// Links the limits of every axes of the figure along a dimension.
    ///
    /// Only axes that exist when this is called are linked.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Ir`] when an axes of the figure cannot show the limits of the
    /// first axes, as [`link`](Figure::link) describes; no links are then changed.
    pub fn link_all(&mut self, dim: Dimension) -> Result<&mut Self, Error> {
        self.ir.link_all(dim)?;
        Ok(self)
    }

    /// Links the x limits of every axes of the figure (MATLAB's `linkaxes(ax, 'x')`).
    ///
    /// # Errors
    ///
    /// As [`link_all`](Figure::link_all).
    pub fn link_all_x(&mut self) -> Result<&mut Self, Error> {
        self.link_all(Dimension::X)
    }

    /// Links the y limits of every axes of the figure (MATLAB's `linkaxes(ax, 'y')`).
    ///
    /// # Errors
    ///
    /// As [`link_all`](Figure::link_all).
    pub fn link_all_y(&mut self) -> Result<&mut Self, Error> {
        self.link_all(Dimension::Y)
    }

    /// Returns the figure IR.
    #[must_use]
    pub fn ir(&self) -> &ironlab_ir::Figure {
        &self.ir
    }

    /// Returns the figure IR, mutably, for properties that the builder does not cover.
    pub fn ir_mut(&mut self) -> &mut ironlab_ir::Figure {
        &mut self.ir
    }

    /// Consumes the figure and returns its IR.
    #[must_use]
    pub fn into_ir(self) -> ironlab_ir::Figure {
        self.ir
    }

    /// Wraps an existing figure IR, for example one built by hand or loaded by another
    /// tool, so that it can be extended with the builder.
    #[must_use]
    pub fn from_ir(ir: ironlab_ir::Figure) -> Self {
        Self { ir }
    }

    /// Checks the figure for problems such as arrays of different lengths, axes outside
    /// the tile layout or invalid limits.
    ///
    /// The builder never panics because of such problems, so this is the place to
    /// find them; exporting and showing a figure check it first.
    #[must_use]
    pub fn validate(&self) -> ValidationReport {
        self.ir.validate()
    }

    /// Saves the figure in the format named by the extension of `path`.
    ///
    /// A path ending in `.fig` is written in the default Protocol Buffers format, and a
    /// path ending in `.json` (including `.fig.json`) is written as JSON. Extensions are
    /// matched without regard to case. Both formats describe the figure completely and
    /// are described in the figure schema reference of the documentation.
    ///
    /// The figure is saved even if it has validation errors, so that a figure can be
    /// inspected or repaired later.
    ///
    /// ```no_run
    /// use ironlab::prelude::*;
    ///
    /// # fn main() -> Result<(), ironlab::Error> {
    /// let mut fig = Figure::new();
    /// fig.axes(0, 0).plot([0.0, 1.0, 2.0], [0.0, 1.0, 4.0]);
    /// fig.save("squares.fig")?;
    /// fig.save("squares.fig.json")?;
    /// assert_eq!(Figure::load("squares.fig")?, fig);
    /// # Ok(())
    /// # }
    /// ```
    ///
    /// # Errors
    ///
    /// Returns [`Error::UnsupportedFormat`] when the extension is neither `.fig` nor
    /// `.json` (and writes no file), and [`Error::Io`] when the file cannot be written.
    pub fn save(&self, path: impl AsRef<Path>) -> Result<(), Error> {
        let path = path.as_ref();
        match Format::of(path)? {
            Format::Protobuf => std::fs::write(path, self.to_protobuf())?,
            Format::Json => self.save_json(path)?,
        }
        Ok(())
    }

    /// Loads a figure from a file in the format named by the extension of `path`: a
    /// `.fig` file is read as Protocol Buffers and a `.json` file (including
    /// `.fig.json`) as JSON, as for [`save`](Figure::save).
    ///
    /// The loaded figure is not validated; call [`validate`](Figure::validate) to
    /// check it.
    ///
    /// # Errors
    ///
    /// Returns [`Error::UnsupportedFormat`] when the extension is neither `.fig` nor
    /// `.json` (without reading the file), [`Error::Io`] when the file cannot be read,
    /// and [`Error::Ir`] when its content is not a figure of a compatible schema
    /// version in that format.
    pub fn load(path: impl AsRef<Path>) -> Result<Self, Error> {
        let path = path.as_ref();
        match Format::of(path)? {
            Format::Protobuf => Ok(Self::from_protobuf(&std::fs::read(path)?)?),
            Format::Json => Self::load_json(path),
        }
    }

    /// Saves the figure as JSON, whatever the extension of `path`.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Io`] when the file cannot be written.
    pub fn save_json(&self, path: impl AsRef<Path>) -> Result<(), Error> {
        std::fs::write(path, self.ir.to_json())?;
        Ok(())
    }

    /// Loads a figure from a JSON file, whatever the extension of `path`.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Io`] when the file cannot be read, and [`Error::Ir`] when its
    /// content is not a JSON figure of a compatible schema version.
    pub fn load_json(path: impl AsRef<Path>) -> Result<Self, Error> {
        let json = std::fs::read_to_string(path)?;
        Ok(Self::from_ir(ironlab_ir::Figure::from_json(&json)?))
    }

    /// Encodes the figure as Protocol Buffers bytes, the content of a `.fig` file and
    /// the form in which figures are transported between processes.
    #[must_use]
    pub fn to_protobuf(&self) -> Vec<u8> {
        self.ir.to_protobuf()
    }

    /// Decodes a figure from Protocol Buffers bytes, as written by
    /// [`to_protobuf`](Figure::to_protobuf).
    ///
    /// # Errors
    ///
    /// Returns [`Error::Ir`] when the bytes are not a figure of a compatible schema
    /// version.
    pub fn from_protobuf(bytes: &[u8]) -> Result<Self, Error> {
        Ok(Self::from_ir(ironlab_ir::Figure::from_protobuf(bytes)?))
    }

    /// Lays the figure out, without exporting or showing it, and returns the warnings the
    /// scene compiler raised.
    ///
    /// The warnings are those of the `scene` list of the [`ExportReport`] that an export
    /// returns, such as a [`LegendOverflow`](crate::SceneWarningKind::LegendOverflow) for a
    /// legend whose entries do not fit the space available to them, so that a program can
    /// choose the number of columns of a legend, or the size of a row, without exporting
    /// a file to find out. The figure is laid out with the bundled fonts and needs no
    /// graphics adapter, so the call works on a machine without a GPU. It does not
    /// validate the figure: [`validate`](Figure::validate) does that.
    ///
    /// ```
    /// use ironlab::prelude::*;
    /// use ironlab::SceneWarningKind;
    ///
    /// let x = linspace(0.0, 1.0, 11);
    /// let mut fig = Figure::new().size_mm(80.0, 60.0).tiles(2, 1).row_weights([6.0, 1.0]);
    /// let key = fig.panel(1, 0).legend().columns(LegendEntryColumns::Count(1)).id();
    /// let mut ax = fig.axes(0, 0);
    /// for k in 0..8 {
    ///     ax.plot(&x, &x).label(format!("Case {k}"));
    /// }
    /// ax.legend_in(key);
    ///
    /// // Eight entries in one column do not fit a short row...
    /// let overflows = |fig: &Figure| {
    ///     fig.layout_warnings()
    ///         .iter()
    ///         .any(|warning| matches!(warning.kind, SceneWarningKind::LegendOverflow { .. }))
    /// };
    /// assert!(overflows(&fig));
    /// // ...but they fit a row fitted to them.
    /// let fig = fig.fit_row(1);
    /// assert!(!overflows(&fig));
    /// ```
    #[must_use]
    pub fn layout_warnings(&self) -> Vec<SceneWarning> {
        ironlab_scene::compile(&self.ir, text_engine()).warnings
    }

    /// Exports the figure as a single-page PDF whose page is the size of the figure.
    ///
    /// Text is embedded as real, selectable text in the bundled fonts, so the PDF can
    /// be included unscaled in a LaTeX document. An artist too dense to be worth writing
    /// as vector paths, such as a surface of many thousands of faces, is drawn as an
    /// image rendered by the same pipeline that draws the viewer; axes, ticks, labels,
    /// legends and every other artist stay vector.
    ///
    /// The returned [`ExportReport`] holds the validation warnings of the figure and the
    /// warnings the scene compiler raised while drawing it, each naming the node it
    /// concerns, so that a program learns from the call itself what was left off the
    /// page: an artist with nothing to draw, data a logarithmic axis cannot show, or a
    /// piece of LaTeX the typesetter does not support. Both lists are empty when nothing
    /// was left out. Nothing is printed or logged.
    ///
    /// ```no_run
    /// # fn main() -> Result<(), ironlab::Error> {
    /// # let fig = ironlab::Figure::new();
    /// let report = fig.export_pdf("pressure.pdf")?;
    /// for issue in &report.validation {
    ///     eprintln!("{:?}: {}", issue.node, issue.message);
    /// }
    /// # Ok(())
    /// # }
    /// ```
    ///
    /// # Errors
    ///
    /// Returns [`Error::Invalid`] when the figure has validation errors (and writes no
    /// file), [`Error::Export`] when the exporter fails or the figure needs rasterising
    /// and no graphics adapter is available, and [`Error::Io`] when the file cannot be
    /// written.
    pub fn export_pdf(&self, path: impl AsRef<Path>) -> Result<ExportReport, Error> {
        self.export_pdf_with(path, PdfExport::default())
    }

    /// Exports the figure as a PDF, choosing how dense artists and three-dimensional axes
    /// are drawn and at what resolution they are rasterised.
    ///
    /// [`RasterOptions::policy`] overrides the decision that [`export_pdf`](Figure::export_pdf)
    /// makes from the cell count, [`RasterOptions::depth`] the one it makes for a
    /// three-dimensional axes, and [`RasterOptions::dpi`] sets the resolution, in dots per
    /// inch, of the rasterised part of the page.
    ///
    /// ```no_run
    /// # fn main() -> Result<(), ironlab::Error> {
    /// # let fig = ironlab::Figure::new();
    /// use ironlab::{PdfExport, RasterOptions, RasterPolicy};
    ///
    /// fig.export_pdf_with(
    ///     "pressure.pdf",
    ///     PdfExport {
    ///         raster: RasterOptions {
    ///             policy: RasterPolicy::Never,
    ///             ..RasterOptions::default()
    ///         },
    ///         ..PdfExport::default()
    ///     },
    /// )?;
    /// # Ok(())
    /// # }
    /// ```
    ///
    /// The report is the one [`export_pdf`](Figure::export_pdf) returns; the raster
    /// options do not change what is left off the page, only what its `export` warnings
    /// say reached the page as an image or unverified.
    ///
    /// # Errors
    ///
    /// As for [`export_pdf`](Figure::export_pdf).
    pub fn export_pdf_with(
        &self,
        path: impl AsRef<Path>,
        export: PdfExport,
    ) -> Result<ExportReport, Error> {
        let validation = self.check_valid()?;
        let text = text_engine();
        let options = ironlab_pdf::PdfOptions {
            raster: export.raster,
            embolden: export.embolden,
            ..ironlab_pdf::PdfOptions::for_figure(&self.ir)
        };
        let exported = ironlab_canvas::export_pdf(&self.ir, text, &options)?;
        std::fs::write(path, exported.bytes)?;
        Ok(ExportReport {
            validation: validation.warnings,
            scene: exported.warnings,
            export: exported.export,
        })
    }

    /// Exports the figure as a PNG image at [`DEFAULT_PNG_DPI`] dots per inch.
    ///
    /// The image is the figure as the viewer and the documentation gallery draw it,
    /// rendered by the same pipeline at the size of the figure, with an alpha channel, so a
    /// figure with a transparent background stays transparent. It is the format for a
    /// slide, a web page, the fallback content of an embedded figure and a quick look;
    /// [`export_pdf`](Figure::export_pdf) remains the format for print, where text stays
    /// selectable and lines stay vector.
    ///
    /// Rendering needs a graphics adapter, which a machine without a graphics device
    /// provides through a software adapter such as lavapipe; without one the export fails
    /// with a message naming the remedy.
    ///
    /// The returned [`ExportReport`] holds the validation warnings of the figure and the
    /// warnings the scene compiler raised while drawing it, as
    /// [`export_pdf`](Figure::export_pdf) returns them. Its `export` list is always empty:
    /// nothing in a PNG is rasterised selectively, because the whole image is the render.
    ///
    /// ```no_run
    /// # fn main() -> Result<(), ironlab::Error> {
    /// # let fig = ironlab::Figure::new();
    /// let report = fig.export_png("pressure.png")?;
    /// for warning in &report.scene {
    ///     eprintln!("{:?}: {}", warning.node, warning.message);
    /// }
    /// # Ok(())
    /// # }
    /// ```
    ///
    /// # Errors
    ///
    /// Returns [`Error::Invalid`] when the figure has validation errors (and writes no
    /// file), [`Error::Render`] when no graphics adapter is available or the renderer
    /// cannot draw the image, [`Error::Png`] when the image cannot be encoded, and
    /// [`Error::Io`] when the file cannot be written.
    pub fn export_png(&self, path: impl AsRef<Path>) -> Result<ExportReport, Error> {
        self.export_png_with(path, PngExport::default())
    }

    /// Exports the figure as a PNG image at `dpi` dots per inch.
    ///
    /// The image is `round(width_pt · dpi / 72)` by `round(height_pt · dpi / 72)` pixels,
    /// where `width_pt` and `height_pt` are the size of the figure in points, so that the
    /// PNG and the PDF agree on the physical size of the figure to within half a pixel.
    ///
    /// ```no_run
    /// # fn main() -> Result<(), ironlab::Error> {
    /// # let fig = ironlab::Figure::new();
    /// // A figure for a printed poster, at 300 dots per inch.
    /// fig.export_png_with(
    ///     "pressure.png",
    ///     ironlab::PngExport {
    ///         dpi: 300.0,
    ///         ..ironlab::PngExport::default()
    ///     },
    /// )?;
    /// # Ok(())
    /// # }
    /// ```
    ///
    /// # Errors
    ///
    /// As for [`export_png`](Figure::export_png). An image that is empty or larger than the
    /// adapter can draw, because `dpi` is too small or too large for the figure, is
    /// [`Error::Render`].
    pub fn export_png_with(
        &self,
        path: impl AsRef<Path>,
        export: PngExport,
    ) -> Result<ExportReport, Error> {
        let validation = self.check_valid()?;
        let text = text_engine();
        let options = ironlab_scene::CompileOptions {
            embolden: export.embolden,
        };
        let scene = ironlab_scene::compile_with(&self.ir, text, &options);
        let image =
            ironlab_canvas::render_display_list_offscreen(&scene.display_list, text, export.dpi)?;
        std::fs::write(path, image.to_png()?)?;
        Ok(ExportReport {
            validation: validation.warnings,
            scene: scene.warnings,
            export: Vec::new(),
        })
    }

    /// Opens the figure in the interactive viewer and blocks until the window is
    /// closed.
    ///
    /// The viewer supports panning, zooming, rotating three-dimensional axes, toggling
    /// series from the legend and exporting to PDF.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Invalid`] when the figure has validation errors (and opens no
    /// window), and [`Error::Viewer`] when the viewer cannot be started.
    pub fn show(self) -> Result<(), Error> {
        self.check_valid()?;
        let name = self
            .ir
            .title
            .as_ref()
            .map_or_else(|| "Figure".to_owned(), |title| title.text.content.clone());
        ironlab_viewer::run(vec![(name, self.ir)])?;
        Ok(())
    }

    /// Returns the validation report of the figure when it has no errors, and
    /// [`Error::Invalid`] with the report when it has.
    fn check_valid(&self) -> Result<ValidationReport, Error> {
        let report = self.validate();
        if report.is_valid() {
            Ok(report)
        } else {
            Err(Error::Invalid(report))
        }
    }

    /// Adds a two-dimensional axes occupying a cell and returns its identifier.
    fn add_axes(&mut self, cell: Cell) -> NodeId {
        let id = self.ir.alloc_node_id();
        self.ir.axes.push(Axes {
            id,
            cell,
            projection: Projection::TwoD,
            ..Axes::default()
        });
        id
    }

    /// Returns the index of the panel whose top-left tile is at a row and column.
    fn panel_at(&self, row: u32, col: u32) -> Option<usize> {
        self.ir
            .panels
            .iter()
            .position(|panel| (panel.cell.row, panel.cell.col) == (row, col))
    }

    /// Adds a panel at a cell that centres a legend with the default properties, and
    /// returns its identifier.
    fn add_panel(&mut self, cell: Cell) -> NodeId {
        let id = self.ir.alloc_node_id();
        self.ir.panels.push(Panel {
            id,
            cell,
            visible: true,
            location: PanelLocation::default(),
            title: None,
            content: PanelContent::Legend(PanelLegend::default()),
        });
        id
    }
}

/// Sets the text of a title and shows it. A title that exists keeps its alignment, and a
/// new one is aligned as `align` says.
pub(crate) fn set_title(title: &mut Option<Title>, text: Text, align: TitleAlign) {
    match title {
        Some(title) => {
            title.text = text;
            title.visible = true;
        }
        None => *title = Some(Title::new(text).with_align(align)),
    }
}

/// Sets the alignment of a title. A node without a title is given a hidden one without
/// text, which holds the alignment until the text is set, so that the two setters may be
/// called in either order.
pub(crate) fn set_title_align(title: &mut Option<Title>, align: TitleAlign) {
    title.get_or_insert_with(|| Title::default().hidden()).align = align;
}

/// Shows or hides a title that exists.
pub(crate) fn set_title_visible(title: &mut Option<Title>, visible: bool) {
    if let Some(title) = title {
        title.visible = visible;
    }
}

impl From<ironlab_ir::Figure> for Figure {
    fn from(ir: ironlab_ir::Figure) -> Self {
        Self::from_ir(ir)
    }
}

impl From<Figure> for ironlab_ir::Figure {
    fn from(figure: Figure) -> Self {
        figure.into_ir()
    }
}

/// A file format of a figure.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Format {
    /// Protocol Buffers, the default format, in a `.fig` file.
    Protobuf,
    /// JSON, the secondary format, in a `.json` or `.fig.json` file.
    Json,
}

impl Format {
    /// Returns the format named by the extension of a path.
    ///
    /// A `.fig.json` file has the extension `json`, so it is JSON.
    fn of(path: &Path) -> Result<Self, Error> {
        let extension = path.extension().and_then(|extension| extension.to_str());
        match extension {
            Some(ext) if ext.eq_ignore_ascii_case("fig") => Ok(Self::Protobuf),
            Some(ext) if ext.eq_ignore_ascii_case("json") => Ok(Self::Json),
            _ => Err(Error::UnsupportedFormat(path.to_path_buf())),
        }
    }
}

/// Returns the text engine shared by every export in this process.
///
/// Creating an engine parses the bundled fonts, and its layout memo is only useful when
/// reused, so one engine is created on first use and kept for the life of the process.
/// Sets the size of the row or column at `index` to fitted, giving every row or column
/// before it that has no size a weight of one.
fn fit(sizes: &mut Vec<TrackSize>, index: u32) {
    let index = index as usize;
    if sizes.len() <= index {
        sizes.resize(index + 1, TrackSize::default());
    }
    sizes[index] = TrackSize::Fit;
}

fn text_engine() -> &'static TextEngine {
    static ENGINE: OnceLock<TextEngine> = OnceLock::new();
    ENGINE.get_or_init(TextEngine::new)
}
