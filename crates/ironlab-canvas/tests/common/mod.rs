//! Shared fixtures for the canvas integration tests.
//!
//! Hit maps are built by hand rather than by compiling the figure, so that the interaction tests exercise only the
//! interaction logic and state their geometry explicitly.

#![allow(dead_code)]

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, LazyLock};

use image::{Rgb, RgbImage};
use ironlab_canvas::{FigureState, RenderError, RenderedImage};
use ironlab_ir::{
    Axes, Axis, AxisLink, Dimension, Edit, Figure, Label, Limits, NodeId, Projection, PropertyPath,
    Title, Transaction, Value, View3d, command,
};
use ironlab_scene::display::{
    GlyphsItem, ImageItem, Item, ItemKind, PlacedGlyph, Point, Rect, Rgba, Transform,
};
use ironlab_scene::hit::{AxesHit, AxesHitKind, AxisMap};
use ironlab_text::{TextEngine, TextItem};

/// The node identifier of data array `k` of a fixture: `100 + k`, apart from the identifiers below 100 that the
/// fixtures give the figure, its axes, its artists and its panels, with which a data array shares one space of node
/// identifiers.
pub const fn array_id(k: u64) -> NodeId {
    NodeId(100 + k)
}

/// An unnamed data array of a fixture.
pub fn data_array(id: NodeId, array: ironlab_ir::NdArray) -> ironlab_ir::DataArray {
    ironlab_ir::DataArray {
        id,
        name: None,
        array,
    }
}

/// The unnamed data arrays of a fixture, in the order given.
pub fn data_arrays<const N: usize>(
    arrays: [(NodeId, ironlab_ir::NdArray); N],
) -> Vec<ironlab_ir::DataArray> {
    arrays
        .into_iter()
        .map(|(id, array)| data_array(id, array))
        .collect()
}

/// One text engine for the whole test binary; building it parses the bundled fonts.
pub static TEXT: LazyLock<Arc<TextEngine>> = LazyLock::new(|| Arc::new(TextEngine::new()));

/// Reports whether a missing graphics adapter fails a test rather than skipping it, which the environment variable
/// `IRONLAB_REQUIRE_GPU` asks for, as CI does.
pub fn gpu_required() -> bool {
    std::env::var_os("IRONLAB_REQUIRE_GPU").is_some()
}

/// Unwraps what an offscreen render produces or needs (an image, a renderer, a device): `None` (skipping the test)
/// when no adapter is available and a GPU is not required, and a panic on any other error.
pub fn gpu_or_skip<T>(result: Result<T, RenderError>) -> Option<T> {
    match result {
        Ok(value) => Some(value),
        Err(RenderError::NoAdapter(message)) if !gpu_required() => {
            eprintln!(
                "skipping: no graphics adapter ({message}); set IRONLAB_REQUIRE_GPU to make this a failure"
            );
            None
        }
        Err(error) => panic!("offscreen rendering failed: {error}"),
    }
}

/// Unwraps an offscreen render, or returns `None` (skipping the test) when no adapter is available and a GPU is not
/// required.
pub fn rendered_or_skip(result: Result<RenderedImage, RenderError>) -> Option<RenderedImage> {
    gpu_or_skip(result)
}

/// A run of the one glyph "H" of `size` points in `colour` with its pen origin at `origin`, laid out by the text
/// engine so that the glyph id and font are real.
pub fn glyph_h(origin: Point, size: f64, colour: Rgba) -> Item {
    let layout = TEXT.layout("H", false, size);
    let run = layout
        .items
        .iter()
        .find_map(|item| match item {
            TextItem::Glyphs(run) => Some(run),
            TextItem::Rule { .. } => None,
        })
        .expect("\"H\" lays out as a glyph run");
    Item {
        source: None,
        kind: ItemKind::Glyphs(GlyphsItem {
            stroke_em: 0.0,
            font: run.font,
            size_pt: run.size_pt,
            colour,
            text: "H".to_owned(),
            glyphs: vec![PlacedGlyph {
                id: run.glyphs[0].id,
                x: origin.x,
                y: origin.y,
                text_range: 0..1,
            }],
        }),
    }
}

/// A scaling by `sx` and `sy` followed by a translation to `(x, y)`.
pub fn scale_then_translate(sx: f64, sy: f64, x: f64, y: f64) -> Transform {
    Transform {
        a: sx,
        b: 0.0,
        c: 0.0,
        d: sy,
        e: x,
        f: y,
    }
}

pub const EPS: f64 = 1e-9;

pub fn manual(min: f64, max: f64) -> Limits {
    Limits::Manual { min, max }
}

/// A 2D axes with manual limits x ∈ [0, 10] and y ∈ [0, 5] and linear scales.
pub fn axes_2d(id: u64) -> Axes {
    Axes {
        id: NodeId(id),
        x: Axis {
            limits: manual(0.0, 10.0),
            ..Axis::default()
        },
        y: Axis {
            limits: manual(0.0, 5.0),
            ..Axis::default()
        },
        ..Axes::default()
    }
}

/// A 3D axes with the default view and manual limits on every axis.
pub fn axes_3d(id: u64) -> Axes {
    Axes {
        id: NodeId(id),
        projection: Projection::ThreeD {
            view3d: View3d::default(),
        },
        x: Axis {
            limits: manual(-1.0, 1.0),
            ..Axis::default()
        },
        y: Axis {
            limits: manual(-2.0, 2.0),
            ..Axis::default()
        },
        z: Axis {
            limits: manual(0.0, 3.0),
            ..Axis::default()
        },
        ..Axes::default()
    }
}

/// A figure of two axes and three artists, for the tests of the object tree and the
/// inspector.
///
/// The first axes (node 2) is two-dimensional, occupies the cell in row 0 and column 0,
/// is titled "Speed" and holds a line (node 4) named "Measured" and a hidden series of circles without a line
/// (node 5) with no name. The second axes (node 3) is three-dimensional, occupies row 0
/// and column 1, has no title, and holds a surface (node 6) over a rectilinear grid, whose
/// colourmapped faces are mapped through the figure's one colour scale (node 7), continuous
/// and untitled. Every artist refers to data of the shapes the IR requires, so the figure is
/// valid.
pub fn figure_with_artists() -> Figure {
    use ironlab_ir::{Artist, Cell, Grid, NdArray, Series, Surface, Text, TileLayout};

    let (x, y) = (array_id(0), array_id(1));
    let (gx, gy, field) = (array_id(2), array_id(3), array_id(4));
    let data = data_arrays([
        (x, NdArray::vector(vec![1.0, 2.0, 3.0])),
        (y, NdArray::vector(vec![1.0, 4.0, 9.0])),
        (gx, NdArray::vector(vec![0.0, 1.0, 2.0])),
        (gy, NdArray::vector(vec![0.0, 1.0])),
        (
            field,
            NdArray::from_shape(vec![2, 3], vec![0.0, 1.0, 2.0, 3.0, 4.0, 5.0])
                .expect("the shape matches the values"),
        ),
    ]);
    let flat = Axes {
        id: NodeId(2),
        title: Some(Title::new(Text::plain("Speed"))),
        artists: vec![
            Artist::Series(Series {
                id: NodeId(4),
                label: Some(Label::new(Text::plain("Measured"))),
                x,
                y,
                ..Series::default()
            }),
            Artist::Series(Series {
                id: NodeId(5),
                visible: false,
                x,
                y,
                line: ironlab_ir::LineStyle {
                    visible: false,
                    ..ironlab_ir::LineStyle::default()
                },
                marker: ironlab_ir::MarkerStyle {
                    visible: true,
                    shape: ironlab_ir::MarkerShape::Circle,
                    ..ironlab_ir::MarkerStyle::default()
                },
                ..Series::default()
            }),
        ],
        ..Axes::default()
    };
    let solid = Axes {
        cell: Cell {
            col: 1,
            ..Cell::default()
        },
        artists: vec![Artist::Surface(Surface {
            id: NodeId(6),
            grid: Grid::Rectilinear { x: gx, y: gy },
            z: field,
            colour_scale: Some(NodeId(7)),
            ..Surface::default()
        })],
        ..axes_3d(3)
    };
    Figure {
        id: NodeId(1),
        layout: TileLayout::new(1, 2),
        data,
        colour_scales: vec![ironlab_ir::ColourScale {
            id: NodeId(7),
            ..ironlab_ir::ColourScale::default()
        }],
        axes: vec![flat, solid],
        ..Figure::new()
    }
}

pub fn figure_with(axes: Vec<Axes>, links: Vec<AxisLink>) -> Figure {
    Figure {
        id: NodeId(1),
        axes,
        links,
        ..Figure::new()
    }
}

pub fn link(dimension: Dimension, ids: &[u64]) -> AxisLink {
    AxisLink {
        dimension,
        axes: ids.iter().copied().map(NodeId).collect(),
    }
}

/// A horizontal axis map from `[min, max]` onto the horizontal extent of `rect`.
pub fn x_map(rect: Rect, min: f64, max: f64, log: bool) -> AxisMap {
    AxisMap {
        min,
        max,
        log,
        start: rect.x,
        end: rect.right(),
    }
}

/// A vertical axis map from `[min, max]` onto the vertical extent of `rect`, with `min` at the bottom.
pub fn y_map(rect: Rect, min: f64, max: f64, log: bool) -> AxisMap {
    AxisMap {
        min,
        max,
        log,
        start: rect.bottom(),
        end: rect.y,
    }
}

/// Hit geometry of a linear 2D axes whose data limits are x ∈ [0, 10] and y ∈ [0, 5], as for [`axes_2d`].
pub fn hit_2d(id: u64, rect: Rect) -> AxesHit {
    AxesHit {
        id: NodeId(id),
        plot_rect: rect,
        kind: AxesHitKind::TwoD {
            x: x_map(rect, 0.0, 10.0, false),
            y: y_map(rect, 0.0, 5.0, false),
        },
    }
}

pub fn hit_3d(id: u64, rect: Rect) -> AxesHit {
    AxesHit {
        id: NodeId(id),
        plot_rect: rect,
        kind: AxesHitKind::ThreeD,
    }
}

pub fn limits_of(figure: &Figure, id: u64, dimension: Dimension) -> Limits {
    let axes = figure.axes(NodeId(id)).expect("axes exists");
    match dimension {
        Dimension::X => axes.x.limits,
        Dimension::Y => axes.y.limits,
        Dimension::Z => axes.z.limits,
    }
}

pub fn manual_of(figure: &Figure, id: u64, dimension: Dimension) -> (f64, f64) {
    match limits_of(figure, id, dimension) {
        Limits::Manual { min, max } => (min, max),
        Limits::Auto => panic!("expected manual limits on axes {id} {dimension:?}"),
    }
}

pub fn view_of(figure: &Figure, id: u64) -> View3d {
    match figure.axes(NodeId(id)).expect("axes exists").projection {
        Projection::ThreeD { view3d }
        | Projection::Cylindrical { view3d, .. }
        | Projection::Spherical { view3d, .. } => view3d,
        other => panic!("axes {id} is not 3D: {other:?}"),
    }
}

/// A property path, panicking with the text when it is not one.
pub fn path(text: &str) -> PropertyPath {
    text.parse().expect("a property path")
}

/// A transaction of one set of a property of a node.
pub fn set(node: u64, at: &str, value: Value) -> Transaction {
    Transaction {
        edits: vec![Edit::Set {
            node: NodeId(node),
            path: path(at),
            value,
        }],
    }
}

/// Records limits for an axes, and for the axes linked with it, as a gesture does.
///
/// Returns whether the displayed figure changed.
pub fn record_limits(
    state: &mut FigureState,
    id: u64,
    dimension: Dimension,
    limits: Limits,
) -> bool {
    let transaction = command::set_limits(state.figure(), NodeId(id), dimension, limits)
        .expect("the axes accepts the limits");
    state.record(&transaction)
}

pub fn assert_close(actual: f64, expected: f64, tolerance: f64, what: &str) {
    assert!(
        (actual - expected).abs() <= tolerance,
        "{what}: expected {expected}, got {actual} (tolerance {tolerance})"
    );
}

/// The node identifier of the continuous colour scale of the image fixtures.
pub const CONTINUOUS_SCALE: NodeId = NodeId(90);

/// The node identifier of the indexed colour scale of the image fixtures.
pub const PALETTE_SCALE: NodeId = NodeId(91);

/// The colour scales of the image fixtures: a continuous scale of viridis between automatic limits
/// ([`CONTINUOUS_SCALE`]), and an indexed scale of the 256 entries of viridis ([`PALETTE_SCALE`]), each drawing
/// nothing for a value it cannot place, as the colour-mapped and colour-indexed images that preceded scalar images
/// did by default.
pub fn image_scales() -> Vec<ironlab_ir::ColourScale> {
    use ironlab_ir::{
        Colour, ColourScale, ColourScaleKind, ColourScaleOutOfRange, ContinuousColourScale,
        IndexedColourScale, OutOfRange,
    };
    use ironlab_scene::maths::colourmap::VIRIDIS;

    let transparent = || ColourScaleOutOfRange::new(OutOfRange::Transparent);
    vec![
        ColourScale {
            id: CONTINUOUS_SCALE,
            kind: ColourScaleKind::Continuous(ContinuousColourScale {
                below: transparent(),
                above: transparent(),
                ..ContinuousColourScale::default()
            }),
            ..ColourScale::default()
        },
        ColourScale {
            id: PALETTE_SCALE,
            kind: ColourScaleKind::Indexed(IndexedColourScale {
                colours: VIRIDIS
                    .iter()
                    .map(|rgb| {
                        Colour::rgb(
                            f32::from(rgb[0]) / 255.0,
                            f32::from(rgb[1]) / 255.0,
                            f32::from(rgb[2]) / 255.0,
                        )
                    })
                    .collect(),
                outside: transparent(),
                ..IndexedColourScale::default()
            }),
            ..ColourScale::default()
        },
    ]
}

/// A continuous colour scale of viridis between automatic limits with the given node identifier, the scale that a
/// fixture's colourmapped surfaces in one axes share, as they once shared the colourmap and colour limits of their
/// axes.
pub fn continuous_scale(id: u64) -> ironlab_ir::ColourScale {
    ironlab_ir::ColourScale {
        id: NodeId(id),
        ..ironlab_ir::ColourScale::default()
    }
}

/// The limits of the continuous colour scale of an image fixture, for a test that changes them.
pub fn continuous_scale_mut(figure: &mut Figure) -> &mut ironlab_ir::ContinuousColourScale {
    match figure
        .colour_scale_mut(CONTINUOUS_SCALE)
        .map(|scale| &mut scale.kind)
    {
        Some(ironlab_ir::ColourScaleKind::Continuous(scale)) => scale,
        other => panic!("the fixture holds its continuous scale, not {other:?}"),
    }
}

/// A figure of one two-dimensional axes (node 2) holding a scalar image (node 3) of `ny` rows
/// and `nx` columns whose values are 0, 1, …, ny · nx − 1 in row order, mapped through the
/// continuous colour scale of [`image_scales`] and placed by default, so that the image fills the
/// axes and neighbouring pixels differ in colour along both axes: by one step of the colourmap
/// along a row and by `nx` steps down a column.
pub fn figure_with_scalar_image(ny: usize, nx: usize) -> Figure {
    use ironlab_ir::{Artist, NdArray, ScalarImage};

    let values: Vec<f64> = (0..ny * nx).map(|k| k as f64).collect();
    let data = data_arrays([(
        array_id(0),
        NdArray::from_shape(vec![ny, nx], values).expect("the shape matches the values"),
    )]);
    Figure {
        id: NodeId(1),
        data,
        axes: vec![Axes {
            id: NodeId(2),
            artists: vec![Artist::ScalarImage(ScalarImage {
                id: NodeId(3),
                values: array_id(0),
                colour_scale: Some(CONTINUOUS_SCALE),
                ..ScalarImage::default()
            })],
            ..Axes::default()
        }],
        colour_scales: image_scales(),
        ..Figure::new()
    }
}

/// The scalar image of [`figure_with_scalar_image`], `ny` × `nx`, named "Temperature", so that a callout
/// over it names the image, and so that any position inside the plot rectangle lies over a pixel with no drawn
/// point anywhere near it.
pub fn figure_with_named_image(ny: usize, nx: usize) -> Figure {
    use ironlab_ir::{Artist, Text};

    let mut figure = figure_with_scalar_image(ny, nx);
    match figure.artist_mut(NodeId(3)) {
        Some(Artist::ScalarImage(image)) => {
            image.label = Some(Label::new(Text::plain("Temperature")));
        }
        other => panic!("node 3 is the scalar image, not {other:?}"),
    }
    figure
}

/// A figure of one axes (node 2) holding a series of circles without a line (node 3) of `n` points spread over the whole plot, named
/// "Samples", so that any position inside the plot rectangle is close to a drawn marker and a callout over it
/// names the series.
pub fn figure_with_dense_scatter(n: usize) -> Figure {
    use ironlab_ir::{Artist, NdArray, Series, Text};

    let x: Vec<f64> = (0..n).map(|i| i as f64 / n as f64).collect();
    let y: Vec<f64> = (0..n)
        .map(|i| ((i as u64).wrapping_mul(2_654_435_761) % 10_000) as f64 / 10_000.0)
        .collect();
    let (xi, yi) = (array_id(0), array_id(1));
    Figure {
        id: NodeId(1),
        data: data_arrays([(xi, NdArray::vector(x)), (yi, NdArray::vector(y))]),
        axes: vec![Axes {
            id: NodeId(2),
            artists: vec![Artist::Series(Series {
                id: NodeId(3),
                label: Some(Label::new(Text::plain("Samples"))),
                x: xi,
                y: yi,
                line: ironlab_ir::LineStyle {
                    visible: false,
                    ..ironlab_ir::LineStyle::default()
                },
                marker: ironlab_ir::MarkerStyle {
                    visible: true,
                    shape: ironlab_ir::MarkerShape::Circle,
                    ..ironlab_ir::MarkerStyle::default()
                },
                ..Series::default()
            })],
            ..Axes::default()
        }],
        ..Figure::new()
    }
}

/// The axes of [`axes_2d`] holding a line (node 3) of no points, which the scene compiler leaves out with a warning
/// naming it, as ADR 0012 decides.
pub fn figure_with_empty_line() -> Figure {
    use ironlab_ir::{Artist, NdArray, Series};

    let (x, y) = (array_id(0), array_id(1));
    let mut figure = figure_with(
        vec![Axes {
            artists: vec![Artist::Series(Series {
                id: NodeId(3),
                x,
                y,
                ..Series::default()
            })],
            ..axes_2d(2)
        }],
        vec![],
    );
    figure.data.push(data_array(x, NdArray::vector(vec![])));
    figure.data.push(data_array(y, NdArray::vector(vec![])));
    figure
}

/// The first image item among `items`, at any depth of grouping, in paint order.
pub fn find_image(items: &[Item]) -> Option<&ImageItem> {
    items.iter().find_map(|item| match &item.kind {
        ItemKind::Image(image) => Some(image),
        ItemKind::Group { items, .. }
        | ItemKind::Dense { items, .. }
        | ItemKind::SectorClip { items, .. }
        | ItemKind::Depth { items } => find_image(items),
        ItemKind::Path(_) | ItemKind::Glyphs(_) | ItemKind::Markers(_) => None,
    })
}

/// The colour of the pixel in row `row` and column `column` of an image item, with an alpha
/// of 255 for a three-channel image.
pub fn image_sample(image: &ImageItem, row: u32, column: u32) -> [u8; 4] {
    let channels = usize::from(image.channels);
    let start = (row as usize * image.width as usize + column as usize) * channels;
    let s = &image.samples[start..start + channels];
    [s[0], s[1], s[2], if channels == 4 { s[3] } else { 255 }]
}

/// A depth group holding `items`, as the scene compiler emits the artists of one three-dimensional axes: a backend
/// with a depth buffer clears the buffer at the group and tests every item inside against it.
pub fn depth_group(items: Vec<Item>) -> Item {
    Item {
        source: None,
        kind: ItemKind::Depth { items },
    }
}

/// A figure of one three-dimensional axes (node 2) holding one surface (node 3) over a 3 × 3 rectilinear grid whose
/// points all lie strictly inside the limits of [`axes_3d`], so that every face is drawn whole. With `visible` false
/// the surface is hidden, which leaves the axes without a depth group; the difference between the two renders is
/// therefore the surface alone. The surface maps its heights through the continuous colour scale of
/// [`image_scales`].
pub fn figure_with_surface(visible: bool) -> Figure {
    use ironlab_ir::{Artist, Grid, NdArray, Surface};

    let (gx, gy, field) = (array_id(0), array_id(1), array_id(2));
    let data = data_arrays([
        (gx, NdArray::vector(vec![-0.5, 0.0, 0.5])),
        (gy, NdArray::vector(vec![-1.0, 0.0, 1.0])),
        (
            field,
            NdArray::from_shape(
                vec![3, 3],
                vec![0.5, 1.0, 1.5, 1.0, 1.5, 2.0, 1.5, 2.0, 2.5],
            )
            .expect("the shape matches the values"),
        ),
    ]);
    Figure {
        id: NodeId(1),
        data,
        axes: vec![Axes {
            artists: vec![Artist::Surface(Surface {
                id: NodeId(3),
                visible,
                grid: Grid::Rectilinear { x: gx, y: gy },
                z: field,
                colour_scale: Some(CONTINUOUS_SCALE),
                ..Surface::default()
            })],
            ..axes_3d(2)
        }],
        colour_scales: image_scales(),
        ..Figure::new()
    }
}

// ---------------------------------------------------------------------------------------------------------------------
// Rasters of exported pages, for the tests that compare a PDF with what the viewer draws. They need poppler's tools
// on `PATH`; a missing tool skips a test unless `IRONLAB_REQUIRE_PDF_TOOLS` is set, as it is in CI.
// ---------------------------------------------------------------------------------------------------------------------

/// Reports whether a missing PDF tool fails a test rather than skipping it, which the environment variable
/// `IRONLAB_REQUIRE_PDF_TOOLS` asks for, as CI does.
pub fn tools_required() -> bool {
    std::env::var_os("IRONLAB_REQUIRE_PDF_TOOLS").is_some()
}

/// Reports whether every tool is on `PATH`, printing a skip message when one is missing and tools are not required.
pub fn tools_available(tools: &[&str]) -> bool {
    let missing: Vec<&str> = tools
        .iter()
        .copied()
        .filter(|tool| {
            std::env::var_os("PATH").is_none_or(|path| {
                !std::env::split_paths(&path).any(|dir| dir.join(tool).is_file())
            })
        })
        .collect();
    if missing.is_empty() {
        return true;
    }
    assert!(
        !tools_required(),
        "required PDF tools are missing from PATH: {missing:?}"
    );
    eprintln!("skipping: PDF tools missing from PATH: {missing:?}");
    false
}

/// A scratch directory for one test, removed unless the test panics, in which case its path is printed so that the
/// files it holds can be inspected.
pub struct Workspace(PathBuf);

impl Workspace {
    pub fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!(
            "ironlab-canvas-{name}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_nanos())
        ));
        std::fs::create_dir_all(&dir).expect("create the test workspace");
        Self(dir)
    }

    /// The path of `file` inside the directory.
    pub fn path(&self, file: &str) -> PathBuf {
        self.0.join(file)
    }

    /// Writes `bytes` as `<name>.pdf` inside the directory and returns the path of the file.
    pub fn write(&self, name: &str, bytes: &[u8]) -> PathBuf {
        let path = self.0.join(format!("{name}.pdf"));
        std::fs::write(&path, bytes).expect("write the PDF");
        path
    }
}

impl Drop for Workspace {
    fn drop(&mut self) {
        if std::thread::panicking() {
            eprintln!("test artefacts kept in {}", self.0.display());
        } else {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
}

/// Runs a command to completion, panicking with its standard error when it fails, and returns its standard output.
pub fn run(command: &mut Command) -> String {
    let description = format!("{command:?}");
    let output = command
        .output()
        .unwrap_or_else(|e| panic!("failed to run {description}: {e}"));
    assert!(
        output.status.success(),
        "{description} failed:\n{}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).into_owned()
}

/// Rasterises the single page of a PDF at `dpi` dots per inch.
///
/// Pages are compared at the resolution the figure was exported at, never below it. An embedded image is drawn with
/// `/Interpolate false`, so a PDF rasteriser asked for fewer pixels than the image has point-samples it and drops
/// the thin lines between faces, which would make a correctly placed raster look nothing like the paths it replaces.
pub fn rasterise(pdf: &Path, dpi: f64) -> RgbImage {
    let prefix = pdf.with_extension("");
    run(Command::new("pdftoppm")
        .args(["-r", &dpi.to_string(), "-png", "-singlefile"])
        .arg(pdf)
        .arg(&prefix));
    image::open(prefix.with_extension("png"))
        .expect("decode the rasterised page")
        .to_rgb8()
}

/// How much two rasters of the same page differ, in levels out of 255.
///
/// Block averages are compared rather than single pixels because two rasterisers of one page, the GPU and the PDF
/// rasteriser, do not resolve a boundary identically: an edge that falls inside a pixel is covered by the GPU's
/// multisampling in one and by the PDF rasteriser's own anti-aliasing in the other, and the two disagree by tens of
/// levels on that pixel alone. Averaging over a block conserves the ink, so a shape in the wrong place, at the wrong
/// scale or in the wrong colours still changes the blocks it covers, while a sub-pixel difference along a boundary
/// does not.
///
/// Both measures are needed. The mean over the page detects a shape that is displaced, rescaled or recoloured,
/// because such a shape disagrees with the other raster nearly everywhere. The worst block detects a local defect,
/// such as a corner of a surface left unrendered or a join missing from a stroke, which the rest of the page would
/// dilute out of the mean.
pub fn difference(a: &RgbImage, b: &RgbImage, block: u32) -> (f64, f64) {
    assert_eq!(a.dimensions(), b.dimensions(), "rasters of the same page");
    let (width, height) = a.dimensions();
    let mean = |image: &RgbImage, column: u32, row: u32, channel: usize| -> f64 {
        let total: u32 = (row * block..(row + 1) * block)
            .flat_map(|y| (column * block..(column + 1) * block).map(move |x| (x, y)))
            .map(|(x, y)| u32::from(image.get_pixel(x, y).0[channel]))
            .sum();
        f64::from(total) / f64::from(block * block)
    };
    let blocks: Vec<f64> = (0..height / block)
        .flat_map(|row| (0..width / block).map(move |column| (column, row)))
        .map(|(column, row)| {
            (0..3)
                .map(|channel| {
                    (mean(a, column, row, channel) - mean(b, column, row, channel)).abs()
                })
                .sum::<f64>()
                / 3.0
        })
        .collect();
    (
        blocks.iter().sum::<f64>() / blocks.len() as f64,
        blocks.iter().copied().fold(0.0, f64::max),
    )
}

/// The largest mean difference tolerated across the page, out of 255. A raster displaced by as little as a point, or
/// at a scale wrong by a percent, disagrees with the paths over the whole surface and moves this far beyond it.
pub const MEAN_TOLERANCE: f64 = 3.0;

/// The largest difference tolerated in any one block, out of 255. What remains within it is the disagreement between
/// two anti-aliasers where the projected faces are most foreshortened and several of them fall in one pixel, which no
/// correct implementation can remove.
pub const BLOCK_TOLERANCE: f64 = 16.0;

/// The side of the blocks compared, in points.
pub const BLOCK_PT: f64 = 6.0;

/// Asserts that two rasters of the same page, taken at `dpi`, show the same picture, naming `what` was compared
/// when they do not.
#[track_caller]
pub fn assert_same_picture(a: &RgbImage, b: &RgbImage, dpi: f64, what: &str) {
    let block = (BLOCK_PT * dpi / 72.0).round().max(1.0) as u32;
    let (mean, worst) = difference(a, b, block);
    assert!(
        mean <= MEAN_TOLERANCE && worst <= BLOCK_TOLERANCE,
        "{what}: the two rasters differ by {mean:.2} of 255 on average (tolerance {MEAN_TOLERANCE}) and by \
         {worst:.1} in the worst block of {BLOCK_PT} points square (tolerance {BLOCK_TOLERANCE})"
    );
}

/// The pixels of an offscreen render as an RGB image, which is what a raster of a PDF page is; the page is opaque.
pub fn rgb_of(rendered: &RenderedImage) -> RgbImage {
    RgbImage::from_fn(rendered.width, rendered.height, |x, y| {
        let [r, g, b, _] = rendered.pixel(x, y);
        Rgb([r, g, b])
    })
}
