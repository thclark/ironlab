//! PDF export of IronLAB figures.
//!
//! The exporter draws a compiled [`DisplayList`] onto a single PDF page with krilla. The page's MediaBox (and
//! CropBox) equals the figure size in points with no margins, so that a document preparation system such as LaTeX
//! includes the figure unscaled at its physical size. Glyph runs are written as real text: fonts are embedded and
//! subset, and each run carries its source text so that the text in the PDF can be searched, selected and copied.
//!
//! Display-list coordinates have their origin at the top-left corner of the figure with y increasing downwards;
//! krilla uses the same convention for page content, so no flip is applied by this crate.
//!
//! # Dense content
//!
//! Content that the scene compiler marked as dense, such as a surface with tens of thousands of faces, is drawn as a
//! deflated image XObject instead of one vector path per face when it reaches the threshold of
//! [`RasterOptions::policy`]. Everything else — axes, ticks, tick labels, axis labels, titles, legends and every
//! other artist — stays vector, and text stays selectable. This crate rasterises nothing itself: the image is
//! rendered by the [`Rasteriser`] the caller supplies to [`render_display_list`], or, when the caller cannot render
//! inside the export's walk, in the two-phase form of [`twophase`], in which [`raster_requests`] records the
//! renders the export needs, the caller performs them, and [`render_with_rasters`] replays the images into the same
//! export. The viewer takes the two-phase form with its own headless GPU renderer, so the exported pixels are the
//! ones the user saw on screen. See [`raster`] for the placement rules and for what happens when no rasteriser is
//! given.
//!
//! # Three-dimensional axes and warnings
//!
//! The artists of a three-dimensional axes come in an [`ItemKind::Depth`] group, which the viewer draws with a depth
//! buffer; [`RasterOptions::depth`] decides whether the exporter proves the painter's order equivalent through two
//! renders and writes vectors, or embeds the depth-tested render (see [`raster`]). Whenever the exporter replaces
//! vector geometry with pixels, for depth, for size or because the options ask, and whenever it draws a
//! three-dimensional axes without being able to verify it, the page comes with an [`ExportWarning`] naming the node
//! and the reason, so that nothing about the page changes silently.
//!
//! # Invalid items
//!
//! The scene compiler guarantees that the items it emits are valid (see the `Validity` section of
//! [`ironlab_scene::display`]), but display lists can be built by hand, so every item is checked before it reaches
//! krilla, and items that cannot be represented are dealt with as follows.
//!
//! - A path with a non-finite coordinate, a path that does not start with a move, and a path whose stroke has a
//!   non-finite or non-positive width, or an invalid dash array or phase, is skipped entirely.
//! - A glyph run with a non-finite or non-positive size, or a non-finite glyph position, is skipped entirely. Glyphs
//!   whose identifier the font does not contain are dropped from their run. A run with any text range that is
//!   reversed, extends beyond its text or splits a character is drawn as glyph outlines, so that it keeps its
//!   appearance and loses only its copyable text.
//! - A group with a non-finite clip, or a non-finite or singular transform, is skipped with all of its items; a
//!   singular transform collapses its content to a line or a point, so nothing visible is lost.
//! - An image whose rectangle is not finite and positive, whose mesh is not valid, whose grid of samples is empty,
//!   whose channel count is neither three nor four, or whose samples are not exactly `width · height · channels`
//!   bytes, is skipped.
//!
//! An image drawn through a mesh, as the scene compiler draws an image on a logarithmic axis, is written as one filled
//! path per pixel, since PDF has no warped image; it comes inside a dense group counting its pixels, so a large one is
//! drawn as a raster under the raster policy and reported with [`ExportWarningKind::RasterisedForWarp`].
//! - A dense group that encloses no finite geometry within its clips, or that lies beneath a transform whose inverse
//!   would not be finite, is drawn as vector geometry, because there is nowhere to place an image for it.
//! - Colour channels are clamped to `[0, 1]`, with NaN treated as 0.

pub mod raster;
pub mod twophase;

use std::collections::HashMap;
use std::path::Path;

use ironlab_ir::Figure;
use ironlab_scene::display::{self, DisplayList, Item, ItemKind, PathSegment, Rgba};
use ironlab_text::{FontId, TextEngine};

pub use ironlab_scene::SceneWarning;
use krilla::Document;
use krilla::color::rgb;
use krilla::geom::{
    Path as KrillaPath, PathBuilder, Point as KrillaPoint, Size as KrillaSize,
    Transform as KrillaTransform,
};
use krilla::image::Image;
use krilla::metadata::Metadata;
use krilla::num::NormalizedF32;
use krilla::page::PageSettings;
use krilla::paint::{Fill, FillRule, LineCap, LineJoin, Stroke, StrokeDash};
use krilla::surface::Surface;
use krilla::text::{Font, GlyphId, KrillaGlyph};

pub use raster::{
    DEFAULT_RASTER_CELLS, DEFAULT_RASTER_DPI, DepthPolicy, Need, RasterImage, RasterOptions,
    RasterPolicy, Rasteriser, SAME_PICTURE_PATCH_PT, SAME_PICTURE_TOLERANCE, same_picture,
};
pub use twophase::{RasterRequest, raster_requests, render_with_rasters};

/// Why a three-dimensional axes was drawn back to front without being verified.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UnverifiedCause {
    /// No rasteriser was supplied to the exporter.
    NoRasteriser,
    /// No graphics adapter was available to render with.
    NoAdapter,
    /// The export options asked for vector output ([`DepthPolicy::Vector`]).
    PolicyVector,
}

/// What the exporter did that the page does not show by itself.
#[derive(Clone, Debug, PartialEq)]
pub enum ExportWarningKind {
    /// A three-dimensional axes was drawn as an image, because its artists overlap in an order that no
    /// back-to-front painting can draw.
    RasterisedForDepth,
    /// A dense artist was drawn as an image, because it drew `cells` data cells, at or beyond the threshold of the
    /// raster policy.
    RasterisedForSize { cells: u64 },
    /// An image warped through its axes (drawn through a mesh, which is written as one path per pixel) was drawn as
    /// a raster, because its `pixels` pixels reach the threshold of the raster policy.
    RasterisedForWarp { pixels: u64 },
    /// Content was drawn as an image because the export options asked for it ([`RasterPolicy::Always`] or
    /// [`DepthPolicy::Raster`]).
    RasterisedByRequest,
    /// A three-dimensional axes was drawn back to front without a depth test, which may differ from the viewer
    /// where its artists intersect, and the exporter could not verify that it does not.
    Unverified { cause: UnverifiedCause },
}

/// A warning of the exporter: what it did, to which node, and why, in words a reader can act on.
#[derive(Clone, Debug, PartialEq)]
pub struct ExportWarning {
    pub node: Option<ironlab_ir::NodeId>,
    pub kind: ExportWarningKind,
    pub message: String,
}

impl ExportWarning {
    /// A warning that a three-dimensional axes was drawn back to front without being verified, for `cause`, with
    /// `because` completing the sentence "…, because …".
    #[must_use]
    pub fn unverified(
        node: Option<ironlab_ir::NodeId>,
        cause: UnverifiedCause,
        because: &str,
    ) -> Self {
        Self {
            node,
            kind: ExportWarningKind::Unverified { cause },
            message: format!(
                "The three-dimensional axes is drawn back to front without a depth test, which may differ from \
                 the viewer where its artists intersect, because {because}."
            ),
        }
    }
}

/// A page rendered from a display list: the bytes of the document and the exporter's warnings, in the order they
/// arose.
#[derive(Clone, Debug, PartialEq)]
pub struct Rendered {
    pub bytes: Vec<u8>,
    pub warnings: Vec<ExportWarning>,
}

/// The miter limit fixed by the display list contract; krilla's default is 10.
const MITER_LIMIT: f32 = 4.0;

/// Options controlling the document-level properties of an exported PDF and its raster fallback.
#[derive(Clone, Debug, PartialEq)]
pub struct PdfOptions {
    /// The document title written to the PDF metadata, or `None` to omit it.
    pub title: Option<String>,
    /// The name of the application that created the document, written to the PDF metadata.
    pub creator: String,
    /// The document subject written to the PDF metadata, or `None` to omit it. Figure exports use it to record
    /// provenance.
    pub subject: Option<String>,
    /// How dense content is drawn, and at what resolution it is rasterised.
    pub raster: RasterOptions,
    /// The step of emboldening to draw the figure at, in place of the figure's own; `None` draws it at its own.
    /// It applies when a figure is exported, not when a display list already compiled is rendered.
    pub embolden: Option<ironlab_ir::Embolden>,
}

impl Default for PdfOptions {
    fn default() -> Self {
        Self {
            title: None,
            creator: format!("IronLAB {}", env!("CARGO_PKG_VERSION")),
            subject: None,
            raster: RasterOptions::default(),
            embolden: None,
        }
    }
}

impl PdfOptions {
    /// Returns the options with which [`export_pdf`] writes a figure.
    ///
    /// The title is the source string of the figure title (LaTeX markup included, since PDF metadata cannot hold
    /// typeset mathematics), or `None` when the figure has no title. The creator is `IronLAB <version>`, naming the
    /// version of this crate that exported the file. The subject records the figure's provenance in the form
    /// `written by IronLAB <version>; typesetter: <typesetter> <version>; fonts: <font>, <font>, …`, where the version is the
    /// one recorded in the figure (the version that wrote the figure IR, which may differ from the exporting version).
    pub fn for_figure(figure: &Figure) -> Self {
        let provenance = &figure.provenance;
        Self {
            title: figure
                .title
                .as_ref()
                .map(|title| title.text.content.clone()),
            subject: Some(format!(
                "written by IronLAB {}; typesetter: {} {}; fonts: {}",
                provenance.ironlab_version,
                provenance.typesetter,
                provenance.typesetter_version,
                provenance.fonts.join(", ")
            )),
            ..Self::default()
        }
    }
}

/// An error that prevented a PDF from being produced.
#[derive(Debug, thiserror::Error)]
pub enum PdfError {
    /// krilla refused to create or serialise the document, for example because the page size is not positive.
    #[error("PDF generation failed: {0}")]
    Krilla(String),
    /// The bytes of a bundled font could not be loaded by krilla.
    #[error("failed to load font {0:?}")]
    Font(FontId),
    /// The rasteriser could not render content the options rasterise; the message names the option that avoids
    /// the rasteriser.
    #[error("failed to rasterise content: {0}")]
    Raster(String),
    /// The PDF could not be written to its destination.
    #[error("failed to write PDF: {0}")]
    Io(#[from] std::io::Error),
}

/// Draws a display list into a single-page PDF whose MediaBox equals the display list size in points.
///
/// The page is first filled with the display list's background colour, and the items are then drawn in order.
/// Items that cannot be represented, such as paths or glyphs with non-finite coordinates, are skipped so that the
/// resulting PDF is always valid.
///
/// Dense content is drawn as an image when `raster` is `Some` and [`RasterOptions::policy`] says so, and as vector
/// geometry otherwise; a three-dimensional axes is verified or drawn as an image as [`RasterOptions::depth`] says
/// when `raster` is `Some`, and drawn back to front with a warning otherwise. Passing `None` therefore guarantees a
/// wholly vector page whatever the policies, which is what a caller without access to a renderer wants. The
/// exporter's warnings come back with the bytes.
///
/// # Errors
///
/// Returns [`PdfError::Krilla`] when the page size is not finite and positive or krilla fails to serialise the
/// document, [`PdfError::Font`] when a bundled font cannot be loaded, and [`PdfError::Raster`] when the rasteriser
/// fails on content it is asked to render.
pub fn render_display_list(
    list: &DisplayList,
    text: &TextEngine,
    options: &PdfOptions,
    raster: Option<&mut dyn Rasteriser>,
) -> Result<Rendered, PdfError> {
    let (width, height) = (list.width_pt as f32, list.height_pt as f32);
    if !(width.is_finite() && height.is_finite() && width > 0.0 && height > 0.0) {
        return Err(PdfError::Krilla(format!(
            "page size {} x {} pt is not finite and positive",
            list.width_pt, list.height_pt
        )));
    }
    let page_box = krilla::geom::Rect::from_xywh(0.0, 0.0, width, height);
    let settings = PageSettings::from_wh(width, height)
        .ok_or_else(|| {
            PdfError::Krilla(format!(
                "krilla rejected the page size {} x {} pt",
                list.width_pt, list.height_pt
            ))
        })?
        .with_media_box(page_box)
        .with_crop_box(page_box);

    let mut document = Document::new();
    let mut metadata = Metadata::new().creator(options.creator.clone());
    if let Some(title) = &options.title {
        metadata = metadata.title(title.clone());
    }
    if let Some(subject) = &options.subject {
        metadata = metadata.description(subject.clone());
    }
    document.set_metadata(metadata);

    let warnings = {
        let mut page = document.start_page_with(settings);
        let mut surface = page.surface();
        let mut painter = Painter {
            text,
            fonts: HashMap::new(),
            raster,
            options: options.raster,
            page: display::Rect::new(0.0, 0.0, list.width_pt, list.height_pt),
            to_figure: display::Transform::IDENTITY,
            clip: None,
            warnings: Vec::new(),
        };
        let result = painter.draw_page(&mut surface, list, width, height);
        surface.finish();
        page.finish();
        result?;
        painter.warnings
    };

    let bytes = document
        .finish()
        .map_err(|error| PdfError::Krilla(error.to_string()))?;
    Ok(Rendered { bytes, warnings })
}

/// A figure exported as a PDF: the bytes of the document, the warnings the scene compiler raised while drawing the
/// figure, each naming the node it concerns, so that a caller learns what was left off the page, and the warnings of
/// the exporter, which say what reached the page as pixels rather than vectors, or unverified, and why.
#[derive(Clone, Debug, PartialEq)]
pub struct Exported {
    /// The PDF document.
    pub bytes: Vec<u8>,
    /// The warnings of the compiled scene, in the order the compiler raised them.
    pub warnings: Vec<SceneWarning>,
    /// The warnings of the exporter, in the order they arose.
    pub export: Vec<ExportWarning>,
}

/// Compiles and exports a figure, with the document metadata given by [`PdfOptions::for_figure`].
///
/// `raster` renders the dense parts of the figure; pass `None` to draw the whole figure as vector geometry. The
/// viewer's headless renderer implements [`Rasteriser`], and `ironlab_viewer::export_pdf` wires it in. The
/// warnings the scene compiler raised while drawing the figure are returned with the bytes, because an artist the
/// compiler left out is missing from the page and the caller must be able to learn why.
///
/// # Errors
///
/// Returns an error under the same conditions as [`render_display_list`].
pub fn export_pdf(
    figure: &Figure,
    text: &TextEngine,
    raster: Option<&mut dyn Rasteriser>,
) -> Result<Exported, PdfError> {
    let options = PdfOptions::for_figure(figure);
    let scene = ironlab_scene::compile_with(
        figure,
        text,
        &ironlab_scene::CompileOptions {
            embolden: options.embolden,
        },
    );
    let rendered = render_display_list(&scene.display_list, text, &options, raster)?;
    Ok(Exported {
        bytes: rendered.bytes,
        warnings: scene.warnings,
        export: rendered.warnings,
    })
}

/// Compiles and exports a figure, writing the PDF to `path`, and returns the warnings the scene compiler raised
/// while drawing the figure, as [`export_pdf`] does.
///
/// # Errors
///
/// Returns [`PdfError::Io`] when the file cannot be written, and otherwise the errors of [`export_pdf`].
pub fn write_pdf(
    figure: &Figure,
    text: &TextEngine,
    raster: Option<&mut dyn Rasteriser>,
    path: impl AsRef<Path>,
) -> Result<Vec<SceneWarning>, PdfError> {
    let exported = export_pdf(figure, text, raster)?;
    std::fs::write(path.as_ref(), exported.bytes)?;
    Ok(exported.warnings)
}

/// A font loaded into krilla, with the number of glyphs it contains.
#[derive(Clone)]
struct LoadedFont {
    font: Font,
    glyph_count: u16,
}

/// Draws display items onto a krilla surface, loading each font at most once per document.
///
/// The painter mirrors krilla's own transform and clip stack in `to_figure` and `clip`, because krilla exposes
/// neither the accumulated clip nor an inverse of its transform, and both are needed to place a raster image: the
/// image's rectangle is computed in figure space, and the image is drawn beneath the inverse of the current
/// transform so that it lands there whatever groups enclose it.
/// What a warning of the exporter is about, which chooses its wording and the option it names.
#[derive(Clone, Copy)]
enum Subject {
    /// A dense artist, rasterised under [`RasterPolicy`].
    Artist,
    /// A three-dimensional axes, rasterised or left unverified under [`DepthPolicy`].
    Axes,
}

struct Painter<'t, 'r> {
    text: &'t TextEngine,
    fonts: HashMap<FontId, LoadedFont>,
    /// The renderer of dense content, or `None` when dense content is drawn as vector geometry.
    raster: Option<&'r mut dyn Rasteriser>,
    options: RasterOptions,
    /// The page, in figure space, which bounds every raster.
    page: display::Rect,
    /// The transform from the current item space to figure space.
    to_figure: display::Transform,
    /// The intersection of the clips enclosing the current items, in figure space.
    clip: Option<display::Rect>,
    /// What the exporter did that the page does not show, in order.
    warnings: Vec<ExportWarning>,
}

impl Painter<'_, '_> {
    fn draw_page(
        &mut self,
        surface: &mut Surface<'_>,
        list: &DisplayList,
        width: f32,
        height: f32,
    ) -> Result<(), PdfError> {
        let background = clamp_colour(list.background);
        if background.a > 0.0
            && let Some(path) = rect_path(0.0, 0.0, width, height)
        {
            surface.set_fill(Some(fill(background, FillRule::NonZero)));
            surface.set_stroke(None);
            surface.draw_path(&path);
        }
        self.draw_items(surface, &list.items)
    }

    fn draw_items(&mut self, surface: &mut Surface<'_>, items: &[Item]) -> Result<(), PdfError> {
        for item in items {
            match &item.kind {
                ItemKind::Path(path) => draw_path(surface, path),
                ItemKind::Markers(markers) => draw_markers(surface, markers),
                ItemKind::Glyphs(glyphs) => self.draw_glyphs(surface, glyphs)?,
                ItemKind::Image(image) => draw_image(surface, image),
                ItemKind::Group {
                    clip,
                    transform,
                    items,
                } => self.draw_group(surface, *clip, *transform, items)?,
                ItemKind::Dense { cells, items } => {
                    self.draw_dense(surface, item.source, *cells, items)?;
                }
                ItemKind::Depth { items } => self.draw_depth(surface, item.source, items)?,
                ItemKind::SectorClip { sector, items } => {
                    self.draw_sector_clip(surface, *sector, items)?;
                }
            }
        }
        Ok(())
    }

    fn draw_group(
        &mut self,
        surface: &mut Surface<'_>,
        clip: Option<display::Rect>,
        transform: Option<display::Transform>,
        items: &[Item],
    ) -> Result<(), PdfError> {
        let clip = match clip {
            Some(rect) => match clip_path(surface, rect) {
                Some(path) => Some((rect, path)),
                None => return Ok(()),
            },
            None => None,
        };
        let transform = match transform {
            Some(t) => match convert_transform(t) {
                Some(converted) => Some((t, converted)),
                None => return Ok(()),
            },
            None => None,
        };

        // The clip is expressed in the parent space, so it is pushed before the group's transform.
        if let Some((_, path)) = &clip {
            surface.push_clip_path(path, &FillRule::NonZero);
        }
        if let Some((_, t)) = &transform {
            surface.push_transform(t);
        }
        let (outer_clip, outer_transform) = (self.clip, self.to_figure);
        if let Some((rect, _)) = &clip {
            self.clip = Some(match self.clip {
                Some(outer) => raster::intersect(outer, map_rect(self.to_figure, *rect)),
                None => map_rect(self.to_figure, *rect),
            });
        }
        if let Some((t, _)) = &transform {
            self.to_figure = t.then(self.to_figure);
        }

        let result = self.draw_items(surface, items);

        self.clip = outer_clip;
        self.to_figure = outer_transform;
        if transform.is_some() {
            surface.pop();
        }
        if clip.is_some() {
            surface.pop();
        }
        result
    }

    /// Draws items beneath a clip path of `sector`, in addition to the enclosing clips, or draws nothing when the
    /// sector is invalid or cannot be placed under the current transform, as a group with such a clip draws nothing.
    ///
    /// The clip is pushed onto krilla's stack, so a raster that dense content inside is replaced by is drawn beneath
    /// it as the vector geometry would be. The mirrored clip narrows to the sector's bounds, which only shrinks the
    /// rasters planned inside to the region the sector can show.
    fn draw_sector_clip(
        &mut self,
        surface: &mut Surface<'_>,
        sector: display::Sector,
        items: &[Item],
    ) -> Result<(), PdfError> {
        if !sector.is_valid() {
            return Ok(());
        }
        let Some(path) = sector_path(surface, sector) else {
            return Ok(());
        };
        surface.push_clip_path(&path, &FillRule::NonZero);
        let outer_clip = self.clip;
        let bounds = map_rect(self.to_figure, sector.bounds());
        self.clip = Some(match self.clip {
            Some(outer) => raster::intersect(outer, bounds),
            None => bounds,
        });

        let result = self.draw_items(surface, items);

        self.clip = outer_clip;
        surface.pop();
        result
    }

    /// Records a warning of the exporter about `node`, the `subject` of the warning.
    fn warn(
        &mut self,
        node: Option<ironlab_ir::NodeId>,
        kind: ExportWarningKind,
        subject: Subject,
    ) {
        let dpi = self.options.dpi;
        let (subject, request) = match subject {
            Subject::Artist => ("artist", "`RasterPolicy::Always`"),
            Subject::Axes => ("three-dimensional axes", "`DepthPolicy::Raster`"),
        };
        let message = match &kind {
            ExportWarningKind::RasterisedForDepth => format!(
                "The {subject} is drawn as an image at {dpi} dots per inch, because its artists overlap in an \
                 order that no back-to-front painting can draw; `DepthPolicy::Vector` writes it back to front as \
                 vectors instead."
            ),
            ExportWarningKind::RasterisedForSize { cells } => {
                let threshold = match self.options.policy {
                    RasterPolicy::Auto { cells } => cells,
                    RasterPolicy::Never | RasterPolicy::Always => *cells,
                };
                format!(
                    "The {subject} is drawn as an image at {dpi} dots per inch, because it drew {cells} data \
                     cells, at or beyond the threshold of {threshold}; `RasterPolicy::Never` keeps it vector."
                )
            }
            ExportWarningKind::RasterisedForWarp { pixels } => {
                let threshold = match self.options.policy {
                    RasterPolicy::Auto { cells } => cells,
                    RasterPolicy::Never | RasterPolicy::Always => *pixels,
                };
                format!(
                    "The {subject} is drawn as a raster image at {dpi} dots per inch, because it is an image warped \
                     through its axes, which is otherwise written as one path per pixel, and it has {pixels} pixels, \
                     at or beyond the threshold of {threshold}; `RasterPolicy::Never` writes the pixels as paths."
                )
            }
            ExportWarningKind::RasterisedByRequest => format!(
                "The {subject} is drawn as an image at {dpi} dots per inch, because the export options ask for a \
                 raster ({request})."
            ),
            ExportWarningKind::Unverified { cause } => {
                let because = match cause {
                    UnverifiedCause::NoRasteriser => "no rasteriser was supplied to verify it",
                    UnverifiedCause::NoAdapter => "no graphics adapter is available to verify it",
                    UnverifiedCause::PolicyVector => {
                        "the export options ask for vector output (`DepthPolicy::Vector`)"
                    }
                };
                return self
                    .warnings
                    .push(ExportWarning::unverified(node, *cause, because));
            }
        };
        self.warnings.push(ExportWarning {
            node,
            kind,
            message,
        });
    }

    /// Draws content the scene compiler marked as dense, either as a raster image or as vector geometry.
    ///
    /// The items are drawn as vector geometry whenever there is no rasteriser, the policy keeps them vector, the
    /// content has no finite extent within its clips, or the current transform cannot be inverted (which would leave
    /// nowhere to put the image). Only a rasteriser that is asked to render and fails is an error, because at that
    /// point the caller has asked for something that cannot be delivered silently. An image is reported with a
    /// warning naming the artist and the reason.
    fn draw_dense(
        &mut self,
        surface: &mut Surface<'_>,
        source: Option<ironlab_ir::NodeId>,
        cells: u64,
        items: &[Item],
    ) -> Result<(), PdfError> {
        if self.raster.is_none() || !self.options.policy.rasterises(cells) {
            return self.draw_items(surface, items);
        }
        let Some(inverse) = invert(self.to_figure) else {
            return self.draw_items(surface, items);
        };
        let Some(plan) = raster::plan(
            items,
            self.to_figure,
            self.clip,
            self.page,
            &self.options,
            false,
        ) else {
            return self.draw_items(surface, items);
        };
        let rasteriser = self
            .raster
            .as_mut()
            .expect("the rasteriser was just checked to be present");
        let rendered = rasteriser
            .rasterise(&plan.list, self.options.dpi)
            .map_err(|message| {
                PdfError::Raster(format!(
                    "{message}; set the export's raster policy to `RasterPolicy::Never` to draw the content \
                     as vector geometry instead"
                ))
            })?;
        let Some(image) = plan.image(&rendered) else {
            return self.draw_items(surface, items);
        };
        let kind = match self.options.policy {
            RasterPolicy::Always => ExportWarningKind::RasterisedByRequest,
            RasterPolicy::Auto { .. } | RasterPolicy::Never if holds_mesh_image(items) => {
                ExportWarningKind::RasterisedForWarp { pixels: cells }
            }
            RasterPolicy::Auto { .. } | RasterPolicy::Never => {
                ExportWarningKind::RasterisedForSize { cells }
            }
        };
        self.warn(source, kind, Subject::Artist);

        // The image rectangle is in figure space, so the enclosing transforms are undone before it is drawn. The
        // enclosing clips stay in force, which re-clips the raster to the plot box exactly as the vector geometry is.
        surface.push_transform(&inverse);
        draw_image(surface, &image);
        surface.pop();
        Ok(())
    }

    /// Draws the artists of a three-dimensional axes, as vector paths in painter's order or as the depth-tested
    /// render of the rasteriser, as [`RasterOptions::depth`] says.
    ///
    /// Without a rasteriser, or under [`DepthPolicy::Vector`], the items are drawn in order with a warning that they
    /// were not verified. Under [`DepthPolicy::Auto`] the rasteriser renders the group with and without the depth
    /// test; renders that show the same picture ([`raster::same_picture`]) prove that the order shows it at the
    /// export resolution, and the items are drawn in order without a warning, while renders that differ embed the
    /// depth-tested one with a warning.
    /// [`DepthPolicy::Raster`] embeds it without comparing. A group that shows nothing, because it is empty or
    /// because nothing of it lies within its clips and the page, is drawn in order without a warning under every
    /// policy, since there is nothing to verify; one beneath a transform that cannot be inverted, which the scene
    /// compiler never emits, is drawn in order too, as dense content is, because there is nowhere to put an image.
    fn draw_depth(
        &mut self,
        surface: &mut Surface<'_>,
        source: Option<ironlab_ir::NodeId>,
        items: &[Item],
    ) -> Result<(), PdfError> {
        if raster::extent(items, self.to_figure, self.clip, self.page).is_none() {
            return self.draw_items(surface, items);
        }
        let policy = self.options.depth;
        if self.raster.is_none() || policy == DepthPolicy::Vector {
            // The options come first: a caller who asked for vectors is told so whether or not it could verify.
            let cause = if policy == DepthPolicy::Vector {
                UnverifiedCause::PolicyVector
            } else {
                UnverifiedCause::NoRasteriser
            };
            self.warn(
                source,
                ExportWarningKind::Unverified { cause },
                Subject::Axes,
            );
            return self.draw_items(surface, items);
        }
        let Some(inverse) = invert(self.to_figure) else {
            return self.draw_items(surface, items);
        };
        let (Some(tested), Some(painted)) = (
            raster::plan(
                items,
                self.to_figure,
                self.clip,
                self.page,
                &self.options,
                true,
            ),
            raster::plan(
                items,
                self.to_figure,
                self.clip,
                self.page,
                &self.options,
                false,
            ),
        ) else {
            return self.draw_items(surface, items);
        };
        let dpi = self.options.dpi;
        let failure = |message: String| {
            PdfError::Raster(format!(
                "{message}; set the export's depth policy to `DepthPolicy::Vector` to draw the axes back to \
                 front instead"
            ))
        };
        let (rendered, identical) = {
            let rasteriser = self
                .raster
                .as_mut()
                .expect("the rasteriser was just checked to be present");
            let rendered = rasteriser.rasterise(&tested.list, dpi).map_err(failure)?;
            let identical = match policy {
                DepthPolicy::Auto => {
                    let painted = rasteriser.rasterise(&painted.list, dpi).map_err(failure)?;
                    raster::same_picture(&rendered, &painted, dpi)
                }
                DepthPolicy::Raster | DepthPolicy::Vector => false,
            };
            (rendered, identical)
        };
        if identical {
            return self.draw_items(surface, items);
        }
        let Some(image) = tested.image(&rendered) else {
            return self.draw_items(surface, items);
        };
        let kind = match policy {
            DepthPolicy::Raster => ExportWarningKind::RasterisedByRequest,
            DepthPolicy::Auto | DepthPolicy::Vector => ExportWarningKind::RasterisedForDepth,
        };
        self.warn(source, kind, Subject::Axes);

        surface.push_transform(&inverse);
        draw_image(surface, &image);
        surface.pop();
        Ok(())
    }

    fn draw_glyphs(
        &mut self,
        surface: &mut Surface<'_>,
        run: &display::GlyphsItem,
    ) -> Result<(), PdfError> {
        let size = run.size_pt as f32;
        if !(size.is_finite() && size > 0.0) {
            return Ok(());
        }
        let positions_finite = run.glyphs.iter().all(|g| {
            let (x, y) = (g.x as f32, g.y as f32);
            x.is_finite() && y.is_finite()
        });
        if !positions_finite {
            return Ok(());
        }
        let colour = clamp_colour(run.colour);
        if colour.a <= 0.0 {
            return Ok(());
        }

        let loaded = self.font(run.font)?;
        let kept: Vec<&display::PlacedGlyph> = run
            .glyphs
            .iter()
            .filter(|g| g.id < loaded.glyph_count)
            .collect();
        let Some(first) = kept.first() else {
            return Ok(());
        };

        // krilla advances a pen by each glyph's x advance and raises each glyph by its y offset, both in em units
        // relative to the start point. Positions are absolute, so each advance is the distance to the next glyph and
        // each offset is the glyph's height above the first glyph's baseline. The last glyph advances by zero, which
        // only affects the (unused) pen position after the run.
        let (x0, y0) = (first.x, first.y);
        let em = f64::from(size);
        let glyphs: Vec<KrillaGlyph> = kept
            .iter()
            .enumerate()
            .map(|(i, g)| {
                let advance = kept.get(i + 1).map_or(0.0, |next| (next.x - g.x) / em);
                KrillaGlyph::new(
                    GlyphId::new(u32::from(g.id)),
                    advance as f32,
                    0.0,
                    ((y0 - g.y) / em) as f32,
                    0.0,
                    g.text_range.clone(),
                    None,
                )
            })
            .collect();
        if !glyphs
            .iter()
            .all(|g| g.x_advance.is_finite() && g.y_offset.is_finite())
        {
            return Ok(());
        }

        // A run whose text ranges cannot slice its text keeps its appearance but not its copyable text.
        let ranges_valid = kept
            .iter()
            .all(|g| text_range_is_valid(&run.text, &g.text_range));

        let stroke_width = (run.stroke_em * em) as f32;
        let stroked = stroke_width.is_finite() && stroke_width > 0.0;
        // A stroked run is filled and stroked in one text object, so that it stays selectable. A translucent one is
        // drawn opaque inside a group of the colour's opacity, so that the run composites as one shape and is not
        // darker where the stroke overlaps the fill.
        let grouped = stroked && colour.a < 1.0;
        let paint_colour = if grouped {
            Rgba { a: 1.0, ..colour }
        } else {
            colour
        };
        if grouped {
            surface.push_opacity(opacity(colour.a));
        }
        surface.set_fill(Some(fill(paint_colour, FillRule::NonZero)));
        surface.set_stroke(stroked.then(|| Stroke {
            paint: rgb_colour(paint_colour).into(),
            width: stroke_width,
            miter_limit: MITER_LIMIT,
            line_cap: LineCap::Round,
            line_join: LineJoin::Round,
            opacity: opacity(paint_colour.a),
            dash: None,
        }));
        surface.draw_glyphs(
            KrillaPoint::from_xy(x0 as f32, y0 as f32),
            &glyphs,
            loaded.font,
            if ranges_valid { &run.text } else { "" },
            size,
            !ranges_valid,
        );
        surface.set_stroke(None);
        if grouped {
            surface.pop();
        }
        Ok(())
    }

    /// Returns the krilla font for `id`, loading it on first use.
    fn font(&mut self, id: FontId) -> Result<LoadedFont, PdfError> {
        if let Some(loaded) = self.fonts.get(&id) {
            return Ok(loaded.clone());
        }
        let bytes = self.text.font_bytes(id);
        let glyph_count = glyph_count(bytes).ok_or(PdfError::Font(id))?;
        let font = Font::new(bytes.into(), 0).ok_or(PdfError::Font(id))?;
        let loaded = LoadedFont { font, glyph_count };
        self.fonts.insert(id, loaded.clone());
        Ok(loaded)
    }
}

/// Draws a path item, or nothing when the item is invalid.
fn draw_path(surface: &mut Surface<'_>, item: &display::PathItem) {
    let Some(path) = convert_path(&item.segments) else {
        return;
    };
    let fill = item
        .fill
        .map(|f| (clamp_colour(f.colour), f.rule))
        .filter(|(colour, _)| colour.a > 0.0)
        .map(|(colour, rule)| {
            fill(
                colour,
                match rule {
                    display::FillRule::NonZero => FillRule::NonZero,
                    display::FillRule::EvenOdd => FillRule::EvenOdd,
                },
            )
        });
    let stroke = match &item.stroke {
        Some(s) => match convert_stroke(s) {
            Some(stroke) => stroke,
            None => return,
        },
        None => None,
    };
    if fill.is_none() && stroke.is_none() {
        return;
    }
    surface.set_fill(fill);
    surface.set_stroke(stroke);
    surface.draw_path(&path);
}

/// Draws a markers item as one path per instance: the outline scaled by the instance's size and moved to its
/// position, filled with its face colour and stroked with its edge colour at the item's edge width, with butt caps
/// and round joins. An invalid item draws nothing.
fn draw_markers(surface: &mut Surface<'_>, item: &display::MarkersItem) {
    if !item.is_valid() {
        return;
    }
    for instance in &item.instances {
        let place = |p: display::Point| {
            display::Point::new(
                instance.position.x + instance.size_pt * p.x,
                instance.position.y + instance.size_pt * p.y,
            )
        };
        let segments: Vec<PathSegment> = item
            .outline
            .iter()
            .map(|segment| match *segment {
                PathSegment::MoveTo(p) => PathSegment::MoveTo(place(p)),
                PathSegment::LineTo(p) => PathSegment::LineTo(place(p)),
                PathSegment::CubicTo(c1, c2, p) => {
                    PathSegment::CubicTo(place(c1), place(c2), place(p))
                }
                PathSegment::Close => PathSegment::Close,
            })
            .collect();
        let path = display::PathItem {
            segments,
            fill: instance.face.map(|colour| display::Fill {
                colour,
                rule: display::FillRule::NonZero,
            }),
            stroke: instance.edge.map(|colour| display::Stroke {
                colour,
                width: item.edge_width,
                dash: Vec::new(),
                dash_offset: 0.0,
                cap: display::LineCap::Butt,
                join: display::LineJoin::Round,
            }),
            depth: None,
        };
        draw_path(surface, &path);
    }
}

/// Converts path segments, returning `None` when the path does not start with a move, has a non-finite coordinate or
/// is empty.
fn convert_path(segments: &[PathSegment]) -> Option<KrillaPath> {
    if !matches!(segments.first(), Some(PathSegment::MoveTo(_))) {
        return None;
    }
    let mut builder = PathBuilder::new();
    for segment in segments {
        match *segment {
            PathSegment::MoveTo(p) => {
                let (x, y) = point(p)?;
                builder.move_to(x, y);
            }
            PathSegment::LineTo(p) => {
                let (x, y) = point(p)?;
                builder.line_to(x, y);
            }
            PathSegment::CubicTo(c1, c2, p) => {
                let (x1, y1) = point(c1)?;
                let (x2, y2) = point(c2)?;
                let (x, y) = point(p)?;
                builder.cubic_to(x1, y1, x2, y2, x, y);
            }
            PathSegment::Close => builder.close(),
        }
    }
    builder.finish()
}

/// Reports whether any of `items`, at any depth of grouping, is an image drawn through a mesh, whose dense count is a
/// count of pixels rather than of data cells.
fn holds_mesh_image(items: &[Item]) -> bool {
    items.iter().any(|item| match &item.kind {
        ItemKind::Image(image) => matches!(image.geometry, display::ImageGeometry::Mesh(_)),
        ItemKind::Group { items, .. }
        | ItemKind::Dense { items, .. }
        | ItemKind::SectorClip { items, .. }
        | ItemKind::Depth { items } => holds_mesh_image(items),
        ItemKind::Path(_) | ItemKind::Glyphs(_) | ItemKind::Markers(_) => false,
    })
}

/// Draws an image item, or nothing when the item is invalid: over a rectangle as a deflated image XObject, and
/// through a mesh as one filled path per pixel.
///
/// krilla deflates the samples and, for an image with alpha, its soft mask, so both streams carry `/FlateDecode`.
/// It writes `/Interpolate` only when interpolation is asked for, and the key defaults to false, so omitting it is
/// exactly `/Interpolate false`: the raster is drawn with hard pixel edges, which is what a figure needs, because
/// smoothing would blur the boundaries between faces that the vector version draws sharply.
///
/// This is the only path by which an image reaches the PDF: the image items that the scene compiler emits for the
/// image artists of [issue #7](https://github.com/thclark/ironlab/issues/7) take it too, beneath the transforms of
/// the groups that place them.
fn draw_image(surface: &mut Surface<'_>, item: &display::ImageItem) {
    if !item.is_valid() {
        return;
    }
    let rect = match &item.geometry {
        display::ImageGeometry::Rect(rect) => *rect,
        display::ImageGeometry::Mesh(mesh) => return draw_mesh_image(surface, item, mesh),
    };
    let (Some(size), Some(origin)) = (
        KrillaSize::from_wh(rect.width as f32, rect.height as f32),
        point(display::Point::new(rect.x, rect.y)),
    ) else {
        return;
    };
    let Ok(image) = Image::from_custom(Samples::new(item), false) else {
        return;
    };
    surface.push_transform(&KrillaTransform::from_translate(origin.0, origin.1));
    surface.draw_image(image, size);
    surface.pop();
}

/// Draws an image through a mesh as one path per pixel, the outline [`display::ImageMesh::pixel_outline`] gives,
/// filled with the pixel's colour and with its alpha as the fill's opacity, without a stroke. A fully transparent
/// pixel draws nothing. PDF has no warped image, and a path per pixel places every pixel exactly where the mesh does.
fn draw_mesh_image(
    surface: &mut Surface<'_>,
    item: &display::ImageItem,
    mesh: &display::ImageMesh,
) {
    let channels = usize::from(item.channels);
    surface.set_stroke(None);
    for (k, sample) in item.samples.chunks_exact(channels).enumerate() {
        let alpha = sample.get(3).copied().unwrap_or(u8::MAX);
        if alpha == 0 {
            continue;
        }
        let (row, column) = (k / item.width as usize, k % item.width as usize);
        let outline = mesh.pixel_outline(column as u32, row as u32);
        let Some((first, rest)) = outline.split_first() else {
            continue;
        };
        let segments: Vec<PathSegment> = std::iter::once(PathSegment::MoveTo(*first))
            .chain(rest.iter().map(|p| PathSegment::LineTo(*p)))
            .chain(std::iter::once(PathSegment::Close))
            .collect();
        let Some(path) = convert_path(&segments) else {
            continue;
        };
        let colour = Rgba::new(
            f32::from(sample[0]) / 255.0,
            f32::from(sample[1]) / 255.0,
            f32::from(sample[2]) / 255.0,
            f32::from(alpha) / 255.0,
        );
        surface.set_fill(Some(fill(colour, FillRule::NonZero)));
        surface.draw_path(&path);
    }
}

/// The samples of an [`display::ImageItem`] presented to krilla as a custom image.
///
/// PDF holds an image's colour and its transparency in separate streams, the second of which is a soft mask, so the
/// interleaved samples of the display list are split here. An opaque image keeps three channels and is written with
/// no soft mask at all, which is both smaller and free of the transparency that strict PDF profiles restrict.
#[derive(Clone, Hash)]
struct Samples {
    width: u32,
    height: u32,
    /// `width · height · 3` bytes of red, green and blue.
    colour: std::sync::Arc<[u8]>,
    /// `width · height` bytes of straight alpha, or `None` when the image is opaque.
    alpha: Option<std::sync::Arc<[u8]>>,
}

impl Samples {
    fn new(item: &display::ImageItem) -> Self {
        let (colour, alpha) = if item.channels == display::ImageItem::RGB {
            (item.samples.clone(), None)
        } else {
            let pixels = item.samples.len() / usize::from(display::ImageItem::RGBA);
            let mut colour = Vec::with_capacity(pixels * usize::from(display::ImageItem::RGB));
            let mut alpha = Vec::with_capacity(pixels);
            for pixel in item.samples.as_chunks::<4>().0 {
                colour.extend_from_slice(&pixel[..3]);
                alpha.push(pixel[3]);
            }
            (colour.into(), Some(alpha.into()))
        };
        Self {
            width: item.width,
            height: item.height,
            colour,
            alpha,
        }
    }
}

impl krilla::image::CustomImage for Samples {
    fn color_channel(&self) -> &[u8] {
        &self.colour
    }

    fn alpha_channel(&self) -> Option<&[u8]> {
        self.alpha.as_deref()
    }

    fn bits_per_component(&self) -> krilla::image::BitsPerComponent {
        krilla::image::BitsPerComponent::Eight
    }

    fn size(&self) -> (u32, u32) {
        (self.width, self.height)
    }

    fn icc_profile(&self) -> Option<&[u8]> {
        None
    }

    fn color_space(&self) -> krilla::image::ImageColorspace {
        krilla::image::ImageColorspace::Rgb
    }
}

/// The inverse of a transform, or `None` when it is not finite or is singular.
fn invert(t: display::Transform) -> Option<KrillaTransform> {
    let det = t.a * t.d - t.b * t.c;
    if !det.is_finite() || det == 0.0 {
        return None;
    }
    let inverse = display::Transform {
        a: t.d / det,
        b: -t.b / det,
        c: -t.c / det,
        d: t.a / det,
        e: (t.c * t.f - t.d * t.e) / det,
        f: (t.b * t.e - t.a * t.f) / det,
    };
    convert_transform(inverse)
}

/// Maps a rectangle through a transform, taking the axis-aligned bound of the result.
///
/// The scene compiler never places a clipped group beneath a rotation, so for the clips this is applied to the
/// bound is the mapped rectangle itself.
fn map_rect(t: display::Transform, rect: display::Rect) -> display::Rect {
    let a = t.apply(display::Point::new(rect.x, rect.y));
    let b = t.apply(display::Point::new(rect.right(), rect.bottom()));
    display::Rect::new(
        a.x.min(b.x),
        a.y.min(b.y),
        (b.x - a.x).abs(),
        (b.y - a.y).abs(),
    )
}

/// Converts a stroke. The outer `None` marks an invalid stroke (which invalidates its item); the inner `None` marks a
/// valid stroke that paints nothing because it is fully transparent.
fn convert_stroke(stroke: &display::Stroke) -> Option<Option<Stroke>> {
    let width = stroke.width as f32;
    if !(width.is_finite() && width > 0.0) {
        return None;
    }
    let dash = if stroke.dash.is_empty() {
        None
    } else {
        let array: Vec<f32> = stroke.dash.iter().map(|&d| d as f32).collect();
        let offset = stroke.dash_offset as f32;
        let sum: f32 = array.iter().sum();
        let valid = offset.is_finite()
            && array.iter().all(|d| d.is_finite() && *d >= 0.0)
            && sum.is_finite()
            && sum > 0.0;
        if !valid {
            return None;
        }
        Some(StrokeDash { array, offset })
    };
    let colour = clamp_colour(stroke.colour);
    if colour.a <= 0.0 {
        return Some(None);
    }
    Some(Some(Stroke {
        paint: rgb_colour(colour).into(),
        width,
        miter_limit: MITER_LIMIT,
        line_cap: match stroke.cap {
            display::LineCap::Butt => LineCap::Butt,
            display::LineCap::Round => LineCap::Round,
            display::LineCap::Square => LineCap::Square,
        },
        line_join: match stroke.join {
            display::LineJoin::Miter => LineJoin::Miter,
            display::LineJoin::Round => LineJoin::Round,
            display::LineJoin::Bevel => LineJoin::Bevel,
        },
        opacity: opacity(colour.a),
        dash,
    }))
}

/// Builds the clip path of a group, or `None` when the clip is not finite or cannot be placed under the current
/// transform.
fn clip_path(surface: &Surface<'_>, rect: display::Rect) -> Option<KrillaPath> {
    let (x, y) = point(display::Point::new(rect.x, rect.y))?;
    let (right, bottom) = point(display::Point::new(rect.right(), rect.bottom()))?;
    // krilla maps the clip path through the current transform and requires the result to be finite.
    let ctm = surface.ctm();
    let maps_finitely = [(x, y), (right, y), (right, bottom), (x, bottom)]
        .iter()
        .all(|&(px, py)| {
            let tx = ctm.sx() * px + ctm.kx() * py + ctm.tx();
            let ty = ctm.ky() * px + ctm.sy() * py + ctm.ty();
            tx.is_finite() && ty.is_finite()
        });
    if !maps_finitely {
        return None;
    }
    rect_path(x.min(right), y.min(bottom), x.max(right), y.max(bottom))
}

/// Builds the clip path of a sector, or `None` when it is not finite or cannot be placed under the current transform.
///
/// The outline runs anticlockwise on the page along the outer arc, then back along the inner arc, or through the
/// centre when there is no hole. A full turn has no radial edges: the outer circle and the inner circle are separate
/// subpaths wound in opposite directions, so that the nonzero rule leaves the hole unfilled.
fn sector_path(surface: &Surface<'_>, sector: display::Sector) -> Option<KrillaPath> {
    let bounds = sector.bounds();
    let ctm = surface.ctm();
    let maps_finitely = [
        (bounds.x, bounds.y),
        (bounds.right(), bounds.y),
        (bounds.right(), bounds.bottom()),
        (bounds.x, bounds.bottom()),
    ]
    .iter()
    .all(|&(px, py)| {
        let (px, py) = (px as f32, py as f32);
        let tx = ctm.sx() * px + ctm.kx() * py + ctm.tx();
        let ty = ctm.ky() * px + ctm.sy() * py + ctm.ty();
        tx.is_finite() && ty.is_finite()
    });
    if !maps_finitely {
        return None;
    }
    convert_path(&sector_outline(sector))
}

/// The outline of a valid sector as path segments, its arcs written as cubic Béziers of at most a quarter turn each.
fn sector_outline(sector: display::Sector) -> Vec<PathSegment> {
    let display::Sector {
        centre,
        inner,
        outer,
        start,
        sweep,
    } = sector;
    let at = |angle: f64, r: f64| {
        display::Point::new(centre.x + r * angle.cos(), centre.y - r * angle.sin())
    };
    // Appends the arc of radius `r` from angle `from` to angle `to` (either direction) to `segments`, assuming the
    // current point is its start.
    let arc = |segments: &mut Vec<PathSegment>, r: f64, from: f64, to: f64| {
        let pieces = ((to - from).abs() / std::f64::consts::FRAC_PI_2)
            .ceil()
            .max(1.0);
        let step = (to - from) / pieces;
        let k = 4.0 / 3.0 * (step / 4.0).tan();
        // The derivative of `at` with respect to the angle, scaled by `k`.
        let tangent = |angle: f64| display::Point::new(-r * angle.sin() * k, -r * angle.cos() * k);
        for i in 0..pieces as usize {
            let a0 = from + step * i as f64;
            let a1 = if i + 1 == pieces as usize {
                to
            } else {
                a0 + step
            };
            let (p0, p1) = (at(a0, r), at(a1, r));
            let (t0, t1) = (tangent(a0), tangent(a1));
            segments.push(PathSegment::CubicTo(
                display::Point::new(p0.x + t0.x, p0.y + t0.y),
                display::Point::new(p1.x - t1.x, p1.y - t1.y),
                p1,
            ));
        }
    };
    let end = start + sweep;
    let mut segments = vec![PathSegment::MoveTo(at(start, outer))];
    if sector.is_full_turn() {
        arc(&mut segments, outer, start, start + std::f64::consts::TAU);
        segments.push(PathSegment::Close);
        if inner > 0.0 {
            segments.push(PathSegment::MoveTo(at(start, inner)));
            arc(&mut segments, inner, start + std::f64::consts::TAU, start);
            segments.push(PathSegment::Close);
        }
    } else {
        arc(&mut segments, outer, start, end);
        if inner > 0.0 {
            segments.push(PathSegment::LineTo(at(end, inner)));
            arc(&mut segments, inner, end, start);
        } else {
            segments.push(PathSegment::LineTo(centre));
        }
        segments.push(PathSegment::Close);
    }
    segments
}

/// Converts a group transform, returning `None` when it is not finite or is singular.
fn convert_transform(t: display::Transform) -> Option<KrillaTransform> {
    let [a, b, c, d, e, f] = [t.a, t.b, t.c, t.d, t.e, t.f].map(|v| v as f32);
    if ![a, b, c, d, e, f].iter().all(|v| v.is_finite()) {
        return None;
    }
    // A singular (or numerically singular) linear part collapses the group's content to a line or a point.
    let det = f64::from(a) * f64::from(d) - f64::from(b) * f64::from(c);
    let scale = [a, b, c, d]
        .iter()
        .map(|v| f64::from(v.abs()))
        .fold(0.0, f64::max);
    if !(det.is_finite() && det.abs() > 1e-9 * scale * scale) {
        return None;
    }
    Some(KrillaTransform::from_row(a, b, c, d, e, f))
}

/// The closed outline of the rectangle from `(left, top)` to `(right, bottom)`.
fn rect_path(left: f32, top: f32, right: f32, bottom: f32) -> Option<KrillaPath> {
    let mut builder = PathBuilder::new();
    builder.move_to(left, top);
    builder.line_to(right, top);
    builder.line_to(right, bottom);
    builder.line_to(left, bottom);
    builder.close();
    builder.finish()
}

/// Converts a point to single precision, returning `None` when either coordinate is not finite in single precision.
fn point(p: display::Point) -> Option<(f32, f32)> {
    let (x, y) = (p.x as f32, p.y as f32);
    (x.is_finite() && y.is_finite()).then_some((x, y))
}

/// Reports whether `range` is a non-reversed byte range within `text` whose ends lie on character boundaries.
fn text_range_is_valid(text: &str, range: &std::ops::Range<usize>) -> bool {
    range.start <= range.end
        && range.end <= text.len()
        && text.is_char_boundary(range.start)
        && text.is_char_boundary(range.end)
}

/// Clamps every channel of a colour to `[0, 1]`, treating NaN as 0.
fn clamp_colour(colour: Rgba) -> Rgba {
    let clamp = |v: f32| if v.is_nan() { 0.0 } else { v.clamp(0.0, 1.0) };
    Rgba::new(
        clamp(colour.r),
        clamp(colour.g),
        clamp(colour.b),
        clamp(colour.a),
    )
}

/// Converts the colour channels of a clamped colour to 8-bit RGB.
fn rgb_colour(colour: Rgba) -> rgb::Color {
    let byte = |v: f32| (v * 255.0).round() as u8;
    rgb::Color::new(byte(colour.r), byte(colour.g), byte(colour.b))
}

/// Converts a clamped alpha to a krilla opacity.
fn opacity(alpha: f32) -> NormalizedF32 {
    NormalizedF32::new(alpha).unwrap_or(NormalizedF32::ONE)
}

/// A fill in a clamped colour, with the colour's alpha as its opacity.
fn fill(colour: Rgba, rule: FillRule) -> Fill {
    Fill {
        paint: rgb_colour(colour).into(),
        opacity: opacity(colour.a),
        rule,
    }
}

/// Reads the number of glyphs of an OpenType font from its `maxp` table.
fn glyph_count(font: &[u8]) -> Option<u16> {
    let be_u16 = |at: usize| -> Option<u16> {
        Some(u16::from_be_bytes(font.get(at..at + 2)?.try_into().ok()?))
    };
    let be_u32 = |at: usize| -> Option<u32> {
        Some(u32::from_be_bytes(font.get(at..at + 4)?.try_into().ok()?))
    };
    let table_count = usize::from(be_u16(4)?);
    (0..table_count).find_map(|i| {
        let record = 12 + 16 * i;
        if font.get(record..record + 4)? != b"maxp" {
            return None;
        }
        let offset = usize::try_from(be_u32(record + 8)?).ok()?;
        be_u16(offset + 4)
    })
}
