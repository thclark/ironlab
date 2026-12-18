//! Figure export: compiling a figure IR and writing it as a PDF.
//!
//! Tests that call `export_pdf` or `write_pdf` depend on the scene compiler and pass once `ironlab_scene::compile` is
//! implemented; tests of `PdfOptions::for_figure` do not.

use ironlab_ir::{
    Artist, Axes, Axis, Colour, ColourScale, ColourSpec, DataArray, Figure, FigureSize, FillStyle,
    Grid, Image, ImagePlacement, Label, Limits, LineStyle, NdArray, NodeId, PixelRange, Provenance,
    Scale, Series, Surface, Title,
};
use ironlab_pdf::{PdfError, PdfOptions, export_pdf, write_pdf};

use crate::common::*;
use crate::require_tools;

/// A single-column journal figure: 85 mm by 60 mm, deliberately not the default size.
const WIDTH_MM: f64 = 85.0;
const HEIGHT_MM: f64 = 60.0;

/// A figure with a title, one 2D axes with an x label, and one damped-oscillation line.
fn damped_oscillation() -> Figure {
    let mut figure = Figure::new();
    figure.size = FigureSize {
        width_mm: WIDTH_MM,
        height_mm: HEIGHT_MM,
    };
    figure.title = Some(Title::new("Damped oscillation"));
    let t: Vec<f64> = (0..200).map(|i| f64::from(i) * 0.05).collect();
    let y: Vec<f64> = t
        .iter()
        .map(|t| (-0.3 * t).exp() * (2.0 * t).cos())
        .collect();
    let x_id = figure.add_data(NdArray::vector(t));
    let y_id = figure.add_data(NdArray::vector(y));
    let axes_id = figure.alloc_node_id();
    let line_id = figure.alloc_node_id();
    figure.axes.push(Axes {
        id: axes_id,
        x: Axis {
            label: Some(Label::new("Time (s)")),
            ..Axis::default()
        },
        artists: vec![Artist::Series(Series {
            id: line_id,
            x: x_id,
            y: y_id,
            ..Series::default()
        })],
        ..Axes::default()
    });
    figure
}

/// The edges of a surface that draws its faces alone.
fn hidden_edge() -> LineStyle {
    LineStyle {
        visible: false,
        ..Surface::default().edge
    }
}

#[test]
fn exported_figure_is_one_page_at_the_figure_size_with_its_text() {
    // WHY: this is the end-to-end publication contract: the figure's physical size becomes the page size, and its
    // title and labels are real text in embedded fonts.
    require_tools!("pdfinfo", "pdftotext", "pdffonts");
    let ws = Workspace::new("export");
    let text = engine();
    let exported = export_pdf(&damped_oscillation(), &text, None).expect("export figure");
    assert!(exported.bytes.starts_with(b"%PDF-"));
    assert!(
        exported.warnings.is_empty(),
        "nothing was left off the page: {:?}",
        exported.warnings
    );
    let pdf = ws.write_pdf("figure", &exported.bytes);

    let info = pdfinfo(&pdf, false);
    assert_eq!(
        info.get("Pages").map(String::as_str),
        Some("1"),
        "pdfinfo: {info:?}"
    );
    let (width, height) = parse_page_size(&info["Page size"]);
    let (expected_width, expected_height) = (WIDTH_MM / 25.4 * 72.0, HEIGHT_MM / 25.4 * 72.0);
    assert!(
        (width - expected_width).abs() < 0.006,
        "page width {width}, expected {expected_width}"
    );
    assert!(
        (height - expected_height).abs() < 0.006,
        "page height {height}, expected {expected_height}"
    );

    let extracted = pdftotext(&pdf);
    assert!(
        extracted.contains("Damped oscillation"),
        "title missing from {extracted:?}"
    );
    assert!(
        extracted.contains("Time (s)"),
        "x label missing from {extracted:?}"
    );

    let fonts = pdffonts(&pdf);
    assert!(
        !fonts.is_empty(),
        "the figure has text but the PDF has no fonts"
    );
    assert!(
        fonts.iter().all(|f| f.embedded && f.subset),
        "fonts not embedded and subset: {fonts:?}"
    );
}

#[test]
fn exported_figure_rasterises_identically_in_both_engines() {
    // WHY: a complete figure exercises clipping, many strokes and mixed fonts together, which is where invalid content
    // streams that one engine tolerates are most likely.
    require_tools!(RASTER_TOOLS[0], RASTER_TOOLS[1]);
    let ws = Workspace::new("export-engines");
    let text = engine();
    let pdf = ws.write_pdf(
        "figure",
        &export_pdf(&damped_oscillation(), &text, None)
            .expect("export figure")
            .bytes,
    );
    let poppler = rasterise(&pdf, Engine::Poppler);
    let ghostscript = rasterise(&pdf, Engine::Ghostscript);
    assert_engines_agree(&poppler, &ghostscript);
}

#[test]
fn write_pdf_writes_the_exported_bytes() {
    // WHY: `write_pdf` is the viewer's "Export PDF…" path and must not diverge from `export_pdf`, which is what the
    // rest of this suite checks.
    let ws = Workspace::new("write");
    let text = engine();
    let figure = damped_oscillation();
    let path = ws.dir.join("written.pdf");
    let warnings = write_pdf(&figure, &text, None, &path).expect("write figure");
    let written = std::fs::read(&path).expect("read written PDF");
    let exported = export_pdf(&figure, &text, None).expect("export figure");
    assert!(
        written == exported.bytes,
        "written file differs from exported bytes"
    );
    assert_eq!(
        warnings, exported.warnings,
        "writing reports the same warnings as exporting"
    );
}

#[test]
fn write_pdf_to_an_unwritable_path_is_an_io_error() {
    // WHY: the viewer reports I/O failures (a missing directory, a read-only volume) to the user, which requires them to
    // be distinguishable from export failures.
    let ws = Workspace::new("write-error");
    let text = engine();
    let path = ws.dir.join("missing-directory").join("figure.pdf");
    let result = write_pdf(&damped_oscillation(), &text, None, &path);
    assert!(
        matches!(result, Err(PdfError::Io(_))),
        "writing to {} gave {result:?}",
        path.display()
    );
}

/// A provenance that differs from the default in every field, so that tests can tell values taken from the figure from
/// hard-coded defaults.
fn distinctive_provenance() -> Provenance {
    Provenance {
        ironlab_version: "0.0.0-test".to_owned(),
        typesetter: "latex-test".to_owned(),
        typesetter_version: "9.9.9-test".to_owned(),
        fonts: vec!["Test Serif".to_owned(), "Test Math".to_owned()],
    }
}

#[test]
fn figure_options_take_the_title_source_and_record_provenance() {
    // WHY: the PDF title is what document managers show for the file, so it must be the figure's own title; LaTeX
    // markup is kept as written because metadata cannot hold typeset mathematics and the source is what the author
    // wrote. The subject records which version of IronLAB wrote the figure and which typesetter and fonts produced the
    // text, so that a figure whose rendering changes between releases can be traced; values must come from the figure,
    // not from defaults compiled into the exporter.
    let mut figure = Figure::new();
    figure.title = Some(Title::new("Decay of $\\alpha$ particles"));
    figure.provenance = distinctive_provenance();

    let options = PdfOptions::for_figure(&figure);
    assert_eq!(
        options.title.as_deref(),
        Some("Decay of $\\alpha$ particles")
    );
    assert_eq!(
        options.creator,
        format!("IronLAB {}", env!("CARGO_PKG_VERSION")),
        "the creator names the exporting version of IronLAB"
    );
    let subject = options.subject.expect("the subject records provenance");
    for expected in [
        "written by IronLAB 0.0.0-test",
        "typesetter: latex-test 9.9.9-test",
        "fonts: Test Serif, Test Math",
    ] {
        assert!(
            subject.contains(expected),
            "subject {subject:?} does not contain {expected:?}"
        );
    }
}

#[test]
fn figure_options_omit_the_title_of_an_untitled_figure() {
    // WHY: an untitled figure must not be given a placeholder title, which viewers would show in place of the file name.
    let figure = Figure::new();
    assert_eq!(PdfOptions::for_figure(&figure).title, None);
}

#[test]
fn exported_figure_metadata_names_its_title_creator_and_provenance() {
    // WHY: `export_pdf` must actually apply the figure's options, as read back by a real consumer of the file.
    require_tools!("pdfinfo");
    let ws = Workspace::new("export-metadata");
    let text = engine();
    let mut figure = damped_oscillation();
    figure.provenance = distinctive_provenance();
    let pdf = ws.write_pdf(
        "figure",
        &export_pdf(&figure, &text, None)
            .expect("export figure")
            .bytes,
    );

    let info = pdfinfo(&pdf, false);
    assert_eq!(
        info.get("Title").map(String::as_str),
        Some("Damped oscillation"),
        "pdfinfo: {info:?}"
    );
    assert_eq!(
        info.get("Creator").cloned(),
        Some(format!("IronLAB {}", env!("CARGO_PKG_VERSION"))),
        "pdfinfo: {info:?}"
    );
    let subject = info.get("Subject").cloned().unwrap_or_default();
    assert!(
        subject.contains("latex-test 9.9.9-test") && subject.contains("Test Serif"),
        "subject {subject:?} does not record the figure's provenance; pdfinfo: {info:?}"
    );
}

/// A figure holding one line of `n` points, far more than a page of this size can resolve.
fn dense_line(n: usize) -> Figure {
    let mut figure = Figure::new();
    figure.size = FigureSize {
        width_mm: WIDTH_MM,
        height_mm: HEIGHT_MM,
    };
    let x: Vec<f64> = (0..n).map(|i| i as f64).collect();
    let y: Vec<f64> = (0..n).map(|i| (i as f64 / 250.0).sin()).collect();
    let x_id = figure.add_data(NdArray::vector(x));
    let y_id = figure.add_data(NdArray::vector(y));
    let axes_id = figure.alloc_node_id();
    let line_id = figure.alloc_node_id();
    figure.axes.push(Axes {
        id: axes_id,
        artists: vec![Artist::Series(Series {
            id: line_id,
            x: x_id,
            y: y_id,
            ..Series::default()
        })],
        ..Axes::default()
    });
    figure
}

/// Counts the path segments of every leaf of a display list.
fn segment_count(list: &ironlab_scene::display::DisplayList) -> usize {
    let mut total = 0;
    list.visit_leaves(|item, _, _| {
        if let ironlab_scene::display::ItemKind::Path(path) = &item.kind {
            total += path.segments.len();
        }
    });
    total
}

#[test]
fn a_dense_figure_exports_exactly_the_geometry_that_the_screen_draws() {
    // WHY: decimation must not be a property of the canvas. The exporter draws the display list of the compiled
    // scene, which is the very list the viewer tessellates, so a series thinned for the current view is thinned
    // identically in the vector file. Were the two to diverge, a user would export a figure they had never seen.
    let text = engine();
    let points = 200_000;
    let figure = dense_line(points);
    let scene = ironlab_scene::compile(&figure, &text);

    let segments = segment_count(&scene.display_list);
    assert!(
        segments < points / 20,
        "the compiled scene the exporter draws holds {segments} path segments for {points} data points"
    );

    // A line is never marked dense, so neither call needs a rasteriser and both draw pure vector geometry.
    let exported = export_pdf(&figure, &text, None)
        .expect("export figure")
        .bytes;
    let from_the_compiled_scene = ironlab_pdf::render_display_list(
        &scene.display_list,
        &text,
        &PdfOptions::for_figure(&figure),
        None,
    )
    .expect("render the compiled display list")
    .bytes;
    assert_eq!(
        exported, from_the_compiled_scene,
        "exporting a figure draws the compiled scene and nothing else"
    );
    assert!(
        exported.len() < 200_000,
        "the exported file is {} bytes, so the decimated geometry reached the vector output",
        exported.len()
    );
}

/// A figure of one 2D axes spanning x from 0 to 2 and y from 0 to 1, whose left half is a red surface with a face
/// opacity of one half and no edges, and whose right half is a one-pixel blue true-colour image with an opacity of
/// one half.
fn half_opaque_surface_and_image() -> Figure {
    let array = |id, array| DataArray {
        id: NodeId(id),
        name: None,
        array,
    };
    let data = vec![
        array(10, NdArray::vector(vec![0.0, 1.0])),
        array(
            11,
            NdArray::from_shape(vec![2, 2], vec![0.0; 4]).expect("2 × 2"),
        ),
        array(
            12,
            NdArray::from_shape_u8(vec![1, 1, 3], vec![0, 0, 255]).expect("one pixel"),
        ),
    ];
    let limits = |min, max| Axis {
        limits: Limits::Manual { min, max },
        ..Axis::default()
    };
    Figure {
        size: FigureSize {
            width_mm: 80.0,
            height_mm: 60.0,
        },
        data,
        axes: vec![Axes {
            id: NodeId(2),
            x: limits(0.0, 2.0),
            y: limits(0.0, 1.0),
            artists: vec![
                Artist::Surface(Surface {
                    id: NodeId(3),
                    grid: Grid::Rectilinear {
                        x: NodeId(10),
                        y: NodeId(10),
                    },
                    z: NodeId(11),
                    face: FillStyle {
                        colour: ColourSpec::Rgba {
                            colour: Colour::rgb(1.0, 0.0, 0.0),
                        },
                        opacity: 0.5,
                        ..FillStyle::default()
                    },
                    edge: hidden_edge(),
                    ..Surface::default()
                }),
                Artist::Image(Image {
                    id: NodeId(4),
                    pixels: NodeId(12),
                    placement: ImagePlacement {
                        columns: Some(PixelRange {
                            first: 1.5,
                            last: 1.5,
                        }),
                        rows: Some(PixelRange {
                            first: 0.5,
                            last: 0.5,
                        }),
                        ..ImagePlacement::default()
                    },
                    opacity: 0.5,
                    ..Image::default()
                }),
            ],
            ..Axes::default()
        }],
        ..Figure::default()
    }
}

#[test]
fn the_opacity_of_a_surface_and_of_an_image_reaches_the_page() {
    // WHY: opacity is baked by the compiler into the colours of the faces and the samples of the image, so the PDF
    // must carry it as a fill opacity and as a soft mask; an exporter that took the colour alone, or dropped the
    // alpha of an image that was opaque before its opacity applied, would print the figure opaque.
    require_tools!(RASTER_TOOLS[0], RASTER_TOOLS[1]);
    let ws = Workspace::new("export-opacity");
    let text = engine();
    let figure = half_opaque_surface_and_image();
    let plot = ironlab_scene::compile(&figure, &text).hit_map.axes[0].plot_rect;
    let exported = export_pdf(&figure, &text, None).expect("export figure");
    assert!(exported.warnings.is_empty(), "{:?}", exported.warnings);
    let pdf = ws.write_pdf("figure", &exported.bytes);
    let y = plot.y + plot.height / 2.0;
    for engine in ENGINES {
        let image = rasterise(&pdf, engine);
        assert_pixel(
            engine,
            &image,
            plot.x + plot.width / 4.0,
            y,
            [255, 128, 128],
            12,
            "the half-opaque red surface over the white page",
        );
        assert_pixel(
            engine,
            &image,
            plot.x + 3.0 * plot.width / 4.0,
            y,
            [128, 128, 255],
            12,
            "the half-opaque blue image over the white page",
        );
    }
}

/// A figure of one 2D axes whose x axis is logarithmic over [1, 100], holding a surface without edges whose nodes lie
/// at x = 1, 10 and 100. The field is 0 at the first two columns of nodes and 1 at the last, so the face over
/// [1, 10] takes the colour of 0 and the face over [10, 100] the colour of 0.5 through a continuous colour scale of
/// viridis between automatic limits, which differ.
fn surface_on_a_logarithmic_axis() -> Figure {
    let mut figure = Figure::new();
    figure.size = FigureSize {
        width_mm: WIDTH_MM,
        height_mm: HEIGHT_MM,
    };
    let x = figure.add_data(NdArray::vector(vec![1.0, 10.0, 100.0]));
    let y = figure.add_data(NdArray::vector(vec![0.0, 1.0]));
    let z = figure.add_data(
        NdArray::from_shape(vec![2, 3], vec![0.0, 0.0, 1.0, 0.0, 0.0, 1.0])
            .expect("the shape matches the values"),
    );
    let axes_id = figure.alloc_node_id();
    let surface_id = figure.alloc_node_id();
    let scale_id = figure.alloc_node_id();
    figure.colour_scales.push(ColourScale {
        id: scale_id,
        ..ColourScale::default()
    });
    figure.axes.push(Axes {
        id: axes_id,
        x: Axis {
            scale: Scale::Log,
            ..Axis::default()
        },
        artists: vec![Artist::Surface(Surface {
            id: surface_id,
            grid: Grid::Rectilinear { x, y },
            z,
            edge: hidden_edge(),
            colour_scale: Some(scale_id),
            ..Surface::default()
        })],
        ..Axes::default()
    });
    figure
}

#[test]
fn a_surface_on_a_logarithmic_axis_exports_with_each_face_where_the_log_map_puts_it() {
    // WHY: a surface is what validation sends values on a logarithmic axis to, in place of an image, so the exported
    // page must show it as the screen does: every face present, nothing reported as left out, and each face placed
    // through the logarithmic map, which puts the node at x = 10 halfway across the plot area. On a linear axis that
    // node would lie a tenth of the way across, so the colour at 45% of the width tells the two maps apart.
    require_tools!(RASTER_TOOLS[0], RASTER_TOOLS[1]);
    let ws = Workspace::new("export-log-surface");
    let text = engine();
    let figure = surface_on_a_logarithmic_axis();
    assert!(figure.validate().is_valid(), "{:?}", figure.validate());
    let exported = export_pdf(&figure, &text, None).expect("export figure");
    assert!(
        exported.warnings.is_empty(),
        "nothing was left off the page: {:?}",
        exported.warnings
    );
    let plot = ironlab_scene::compile(&figure, &text).hit_map.axes[0].plot_rect;
    let pdf = ws.write_pdf("figure", &exported.bytes);
    let middle = plot.y + plot.height / 2.0;
    let at = |fraction: f64| plot.x + plot.width * fraction;
    for engine in ENGINES {
        let image = rasterise(&pdf, engine);
        let (first, still_first, second) = (
            pixel(&image, at(0.25), middle),
            pixel(&image, at(0.45), middle),
            pixel(&image, at(0.75), middle),
        );
        for (what, px) in [("first", first), ("second", second)] {
            assert!(
                !close_to(px, WHITE_PX, 8),
                "{engine:?}: the {what} face is painted, but the pixel is {px:?}"
            );
        }
        assert!(
            close_to(still_first, first, 4),
            "{engine:?}: 45% of the way across lies on the face over [1, 10]: {still_first:?} against {first:?}"
        );
        assert!(
            !close_to(second, first, 16),
            "{engine:?}: the two faces have different colours: {second:?} against {first:?}"
        );
    }
}
