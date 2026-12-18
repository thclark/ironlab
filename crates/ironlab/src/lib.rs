//! MATLAB-flavoured Rust API for building, viewing and exporting scientific figures.
//!
//! A [`Figure`] is built by placing axes in a grid of tiles and adding plots to them
//! with functions named after their MATLAB equivalents: [`plot`](AxesMut::plot),
//! [`scatter`](AxesMut::scatter), [`contour`](AxesMut::contour),
//! [`quiver`](AxesMut::quiver), [`surf`](AxesMut::surf), [`image`](AxesMut::image)
//! and their relatives (MATLAB's `imagesc` is [`scalar_image`](AxesMut::scalar_image),
//! and MATLAB's `pcolor` is [`surface`](AxesMut::surface) in a two-dimensional axes).
//! Colour-mapped plots map their numbers to colours through colour scales, which are
//! nodes of the figure that plots name: see [`Figure::colour_scale`] and
//! [`AxesMut::colour_scale`].
//! Each plotting function returns a handle whose chained setters change the properties
//! of the new plot, in the way that MATLAB name–value arguments do. The figure can then
//! be shown in the interactive viewer, saved as a `.fig` file (or as JSON) or exported
//! to PDF or PNG.
//!
//! Every call writes directly to the retained figure IR of the [`ir`] crate, which is
//! the single source of truth for what is drawn. Builder calls never panic because of
//! inconsistent input (such as arrays of different lengths or a tile outside the
//! layout); such problems are reported by [`Figure::validate`], and are checked again
//! before the figure is exported or shown.
//!
//! # Example
//!
//! ```
//! use ironlab::prelude::*;
//!
//! let x = linspace(0.0, 2.0 * std::f64::consts::PI, 200);
//! let sin: Vec<f64> = x.iter().map(|x| x.sin()).collect();
//! let cos: Vec<f64> = x.iter().map(|x| x.cos()).collect();
//!
//! let mut fig = Figure::new().size_mm(120.0, 80.0).title("Trigonometric functions");
//! let mut ax = fig.axes(0, 0);
//! ax.plot(&x, &sin).label("$\\sin x$");
//! ax.plot(&x, &cos).label("$\\cos x$").dash(Dash::Dashed);
//! ax.xlabel("$x$").ylabel("$f(x)$").legend(LegendLocation::NorthEast);
//!
//! assert!(fig.validate().is_valid());
//! ```
//!
//! Showing and exporting a figure:
//!
//! ```no_run
//! use ironlab::prelude::*;
//!
//! # fn main() -> Result<(), ironlab::Error> {
//! let x = linspace(-1.5, 1.5, 61);
//! let y = linspace(-1.5, 1.5, 61);
//! let z = Matrix::from_fn(y.len(), x.len(), |row, col| x[col].powi(2) - y[row].powi(2));
//!
//! let mut fig = Figure::new().title("A saddle");
//! fig.axes(0, 0).surf(&x, &y, &z);
//! fig.export_pdf("saddle.pdf")?;
//! fig.show()?;
//! # Ok(())
//! # }
//! ```

mod artists;
mod axes;
pub mod binning;
mod colour;
mod colour_scale;
mod colourbar;
mod data;
mod error;
mod figure;
mod hist;
mod legend;
mod matrix;
mod pixels;
mod polar;

pub use ironlab_ir as ir;

pub use artists::{
    BarMut, BarsMut, CellsMut, ContourMut, ImageMut, QuiverMut, ScalarImageMut, SeriesMut,
    StairsMut, SurfaceMut,
};
pub use axes::{AxesMut, CategoryRows};
pub use binning::{BinRule, Bins, HistNorm, HistStyle, HistogramSummary};
pub use colour::IntoColourSpec;
pub use colour_scale::{ColourScaleMut, ColourmapSample};
pub use colourbar::{InsideColourbarMut, PanelColourbarMut};
pub use data::{DataArrayMut, DataSource};
pub use error::Error;
pub use figure::Figure;
pub use hist::{DensityContourMut, Hist2dMut, HistMut, HistsMut};
pub use legend::{LegendItemRef, PanelLegendMut, PanelMut};
pub use matrix::{Matrix, linspace, logspace, meshgrid};
pub use pixels::{ByteMatrix, ImageValues, Pixels};
pub use polar::ThetaZero;

/// The coordinate dimension of an axes, used to link axes and set limits.
pub use ironlab_ir::Dimension as Dim;

/// The shape of the markers drawn at data points.
pub use ironlab_ir::MarkerShape as Marker;

/// The dash pattern of a line.
pub use ironlab_ir::DashStyle as Dash;

/// The name of a bundled colourmap, which a colour scale interpolates; it converts into
/// an [`ir::Colourmap`] that is not reversed.
pub use ironlab_ir::ColourmapName as Colourmap;

/// Whether a continuous or discrete colour scale places values in linear or logarithmic
/// space. See [`ColourScaleMut::norm`].
pub use ironlab_ir::ColourScaleNorm;

/// How much heavier than designed a figure is drawn. See [`Figure::embolden`].
pub use ironlab_ir::Embolden;

/// The plane of an axes in which an image lies, with its offset along the third axis.
pub use ironlab_ir::ImagePlane;

/// The out-of-range categories of a colour scale whose keys a colourbar may show. See
/// [`ColourScaleMut::show_key`].
pub use ironlab_ir::ColourScaleKey;

/// What a colour scale draws for a value it cannot place: one below or above its range,
/// one that names none of its entries, or one that is not finite. See
/// [`ColourScaleMut::below`].
pub use ironlab_ir::OutOfRange;

pub use ironlab_ir::{AngleUnits, PolarAngle, PolarView, SphericalView};

/// The side of the plot on which an axis draws its line, tick marks, tick labels and label.
/// See [`AxesMut::xaxis_side`].
pub use ironlab_ir::AxisSide;

pub use ironlab_ir::{
    Aspect, AspectAdjust, Colour, ColourSpec, ColourbarOrientation, ColourbarTitlePlacement,
    Coords, FillStyle, Frame, InsideColourbarSide, InsideLegend, Interpreter, IssueKind, Label,
    Legend, LegendEntries, LegendEntryColumns, LegendEntryLayout, LegendEntryOrder, LegendItem,
    LegendItemContent, LegendLocation, LegendSample, LineStyle, MarkerStyle, NodeId, Orientation,
    PanelLegend, PanelLocation, Parameter, Scale, StepAt, Text, TickLabelText, TickLabels, Ticks,
    Title, TitleAlign, TrackSize, ValidationIssue, ValidationReport,
};

/// How a dense artist and a three-dimensional axes are drawn when the figure is exported,
/// and at what resolution they are rasterised. See [`Figure::export_pdf_with`].
pub use ironlab_pdf::{DepthPolicy, RasterOptions, RasterPolicy};

/// What the exporter did that the page does not show by itself: content drawn as pixels
/// rather than vectors, or a three-dimensional axes drawn without being verified, each
/// naming the node and the reason. See [`ExportReport`].
pub use ironlab_pdf::{ExportWarning, ExportWarningKind, UnverifiedCause};

/// Why a figure could not be rendered as an image, carried by [`Error::Render`], and why a
/// rendered image could not be encoded, carried by [`Error::Png`]. See
/// [`Figure::export_png`].
pub use ironlab_canvas::{PngError, RenderError};

/// The resolution, in dots per inch, at which [`Figure::export_png`] writes a figure.
///
/// At 150 dots per inch a figure the width of a text column (about 160 mm) is about 950
/// pixels wide, which is sharp on a slide and on a web page shown at its physical size, and
/// is the resolution of the figure images in the documentation gallery.
pub const DEFAULT_PNG_DPI: f64 = 150.0;

/// How [`Figure::export_pdf_with`] writes a PDF.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct PdfExport {
    /// How dense artists and three-dimensional axes are drawn, and at what resolution they
    /// are rasterised.
    pub raster: RasterOptions,
    /// The step of emboldening to draw the figure at, in place of the figure's own, or
    /// `None` to draw it at its own. The figure itself is not changed.
    pub embolden: Option<Embolden>,
}

/// How [`Figure::export_png_with`] writes a PNG image.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PngExport {
    /// The resolution in dots per inch.
    pub dpi: f64,
    /// The step of emboldening to draw the figure at, in place of the figure's own, or
    /// `None` to draw it at its own. The figure itself is not changed.
    pub embolden: Option<Embolden>,
}

impl Default for PngExport {
    fn default() -> Self {
        Self {
            dpi: DEFAULT_PNG_DPI,
            embolden: None,
        }
    }
}

/// A problem the scene compiler found while drawing a figure that did not prevent the
/// figure from being drawn, naming the node it concerns. See [`ExportReport`].
pub use ironlab_scene::{SceneWarning, SceneWarningKind};

/// What an export left off the page, and what reached it other than as vectors, returned
/// by [`Figure::export_pdf`], [`Figure::export_pdf_with`], [`Figure::export_png`] and
/// [`Figure::export_png_with`].
///
/// A warning never refuses a figure, so the page is written whatever the report holds;
/// the report tells a program what the page does not show. All three lists are empty for
/// a figure from which nothing was left out and whose every artist is on the page as
/// vectors. The first two overlap where the compiler leaves out an artist that validation
/// warned of, such as a surface whose field has a single row, and differ where the
/// compiler finds a reason that validation cannot see, such as a piece of LaTeX the
/// typesetter does not support. A program that wants one reason per artist reads
/// `validation`; one that wants every reason reads both. The third says what the exporter
/// drew as an image, and why, and which three-dimensional axes it could not verify.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ExportReport {
    /// The warnings of the figure's validation, as [`Figure::validate`] returns them: an
    /// artist with nothing to draw, or data that a logarithmic axis cannot show. Each
    /// names the node it concerns.
    pub validation: Vec<ValidationIssue>,
    /// The warnings the scene compiler raised while drawing the figure, each naming the
    /// node it concerns.
    pub scene: Vec<SceneWarning>,
    /// The warnings of the exporter: content drawn as an image because of the depth of
    /// its artists, its size or the options, and three-dimensional axes drawn back to
    /// front without being verified. Each names the node it concerns and the reason. A
    /// PNG export leaves this list empty, because the whole image is the render and
    /// nothing in it is rasterised selectively.
    pub export: Vec<ExportWarning>,
}

/// The types and functions needed to build figures, for glob import.
///
/// ```
/// use ironlab::prelude::*;
/// ```
pub mod prelude {
    pub use crate::AxesMut;
    pub use crate::AxisSide;
    pub use crate::{AngleUnits, PolarAngle, PolarView, SphericalView, ThetaZero};
    pub use crate::{
        Aspect, AspectAdjust, BarMut, BarsMut, ByteMatrix, CategoryRows, CellsMut, Colour,
        ColourScaleKey, ColourScaleMut, ColourScaleNorm, ColourSpec, ColourbarOrientation,
        ColourbarTitlePlacement, Colourmap, ColourmapSample, ContourMut, Coords, Dash,
        DataArrayMut, DataSource, Dim, Embolden, Error, Figure, ImageMut, ImagePlane, ImageValues,
        InsideColourbarMut, InsideColourbarSide, IntoColourSpec, LegendEntries, LegendEntryColumns,
        LegendEntryOrder, LegendItem, LegendLocation, LegendSample, Marker, Matrix, NodeId,
        Orientation, OutOfRange, PanelColourbarMut, PanelLegendMut, PanelLocation, PanelMut,
        Parameter, PdfExport, Pixels, PngExport, QuiverMut, RasterOptions, RasterPolicy,
        ScalarImageMut, Scale, SeriesMut, StairsMut, StepAt, SurfaceMut, Text, TitleAlign,
        TrackSize, linspace, logspace, meshgrid,
    };
    pub use crate::{
        BinRule, Bins, DensityContourMut, Hist2dMut, HistMut, HistNorm, HistStyle,
        HistogramSummary, HistsMut,
    };
}
