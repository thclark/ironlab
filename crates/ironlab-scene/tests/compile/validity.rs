//! The validity guarantees of the display list, checked on a figure that exercises every artist.

use ironlab_ir::{
    ColourSpec, DashStyle, ImagePlane, Label, Legend, Levels, Limits, MarkerShape, PolarView,
    Projection, Scale, Title, View3d,
};
use ironlab_scene::display::Item;
use ironlab_scene::display::{ImageGeometry, ItemKind, PathSegment, Point, Rect, Rgba, Transform};

use crate::common::{Fx, cell, compile_figure, linspace, placement, range, text, xy};

/// A 2×3 figure resembling the gallery: every artist type, log axes, legends, LaTeX text, NaN
/// data, dashes, markers, a 3D surface, and the three image kinds, one of them on a wall of the
/// 3D axes and one on log-log axes, drawn through a mesh.
fn gallery_like() -> ironlab_ir::Figure {
    let mut fx = Fx::new();
    fx.fig.layout.rows = 2;
    fx.fig.layout.cols = 3;
    fx.fig.title = text("Gallery $\\alpha$").map(Title::new);

    let lines = fx.axes2d(0, 0);
    let x = linspace(0.0, 6.0, 25);
    let mut y: Vec<f64> = x.iter().map(|v| v.sin()).collect();
    y[7] = f64::NAN;
    fx.line(lines, &x, &y, None, |l| {
        l.label = text("$\\sin x$").map(Label::new);
        l.line.dash = DashStyle::DashDot;
        l.marker = ironlab_ir::MarkerStyle {
            visible: true,
            shape: MarkerShape::Diamond,
            ..l.marker
        };
    });
    fx.scatter(lines, &x, &x, None, |s, fx| {
        s.label = text("Scatter").map(Label::new);
        s.colour = Some(fx.vector(&linspace(-1.0, 1.0, 25)));
        s.line.colour = ColourSpec::Colourmapped;
        s.marker.face = ironlab_ir::FillStyle {
            visible: true,
            colour: ColourSpec::Auto,
            ..s.marker.face
        };
    });
    let ax = fx.ax(lines);
    ax.legend = Some(Legend::default());
    ax.x.label = text("$x$ (m)").map(Label::new);
    ax.y.label = text("$y$").map(Label::new);
    ax.x.grid.visible = true;

    let g = linspace(-1.5, 1.5, 15);
    let field = |a: f64, b: f64| (a * a - b * b).sin();
    let filled = fx.axes2d(0, 1);
    fx.contour(filled, &g, &g, field, |c| {
        c.fill.visible = true;
        c.line.visible = false;
        c.levels = Some(Levels::Auto { count: 8 });
    });
    fx.contour(filled, &g, &g, field, |_| {});
    // A mapped image with a missing value left transparent, an indexed image of bytes, and a
    // true-colour image with an alpha channel and a pixel with a non-finite component.
    let values: Vec<f64> = (0..12)
        .map(|v| if v == 5 { f64::NAN } else { v as f64 })
        .collect();
    fx.imagesc(
        filled,
        vec![3, 4],
        values,
        xy(range(-1.4, -0.6), range(0.6, 1.4)),
        |_| {},
    );
    fx.indexed_image(
        filled,
        vec![2, 2],
        vec![0u8, 85, 170, 255],
        xy(range(0.6, 1.4), range(-1.4, -0.6)),
        |_| {},
    );
    fx.image(
        filled,
        vec![2, 2, 4],
        vec![
            1.0,
            0.0,
            0.0,
            0.5,
            0.0,
            1.0,
            0.0,
            1.0,
            0.0,
            0.0,
            1.0,
            0.25,
            f64::NAN,
            1.0,
            1.0,
            1.0,
        ],
        xy(range(0.6, 1.4), range(0.6, 1.4)),
        |_| {},
    );

    let arrows = fx.axes2d(0, 2);
    let q = linspace(0.0, 1.0, 4);
    let (mut qx, mut qy) = (Vec::new(), Vec::new());
    for b in &q {
        for a in &q {
            qx.push(*a);
            qy.push(*b);
        }
    }
    let u: Vec<f64> = qy.iter().map(|v| -v).collect();
    fx.quiver(arrows, &qx, &qy, None, &u, &qx, None);

    let log = fx.axes2d(1, 0);
    let lx = [0.01, 0.1, 1.0, 10.0, 100.0];
    fx.line(log, &lx, &lx, None, |l| {
        l.marker = ironlab_ir::MarkerStyle {
            visible: true,
            shape: MarkerShape::Plus,
            ..l.marker
        }
    });
    // An image on the log-log axes, drawn through a mesh of its pixel edges (1 to 9 along both axes).
    fx.imagesc(
        log,
        vec![4, 4],
        (0..16).map(|v| v as f64).collect::<Vec<_>>(),
        xy(range(2.0, 8.0), range(2.0, 8.0)),
        |_| {},
    );
    fx.ax(log).x.scale = Scale::Log;
    fx.ax(log).y.scale = Scale::Log;

    let surf = fx.axes3d(1, 1, View3d::default());
    fx.surface(surf, &g, &g, field, |_| {});
    fx.imagesc(
        surf,
        vec![3, 3],
        (0..9).map(|v| v as f64).collect::<Vec<_>>(),
        placement(
            ImagePlane::Xz { y: None },
            range(-1.0, 1.0),
            range(-0.5, 0.5),
        ),
        |_| {},
    );
    fx.ax(surf).z.label = text("$z$").map(Label::new);

    let mesh = fx.axes3d(
        1,
        2,
        View3d {
            azimuth_deg: 120.0,
            elevation_deg: -20.0,
            ..View3d::default()
        },
    );
    fx.surface(mesh, &g, &g, field, |s| {
        s.face.colour = ColourSpec::Rgba {
            colour: ironlab_ir::Colour::WHITE,
        };
        s.edge.colour = ColourSpec::Colourmapped;
    });
    fx.scatter(mesh, &q, &q, Some(&q), |_, _| {});
    fx.build()
}

fn finite_point(p: Point) -> bool {
    p.x.is_finite() && p.y.is_finite()
}

fn finite_segment(seg: &PathSegment) -> bool {
    match *seg {
        PathSegment::MoveTo(p) | PathSegment::LineTo(p) => finite_point(p),
        PathSegment::CubicTo(a, b, c) => finite_point(a) && finite_point(b) && finite_point(c),
        PathSegment::Close => true,
    }
}

fn valid_colour(c: Rgba) -> bool {
    [c.r, c.g, c.b, c.a].iter().all(|v| (0.0..=1.0).contains(v))
}

fn finite_transform(t: &Transform) -> bool {
    [t.a, t.b, t.c, t.d, t.e, t.f].iter().all(|v| v.is_finite())
}

fn finite_rect(r: &Rect) -> bool {
    [r.x, r.y, r.width, r.height].iter().all(|v| v.is_finite()) && r.width >= 0.0 && r.height >= 0.0
}

/// Checks every item recursively; `rotated` is whether an enclosing group rotates or skews, and `in_depth` whether
/// a depth group encloses the items.
fn check(items: &[Item], rotated: bool, in_depth: bool, problems: &mut Vec<String>) {
    for item in items {
        let at = format!("item from {:?}", item.source);
        match &item.kind {
            ItemKind::Path(path) => {
                if !matches!(path.segments.first(), Some(PathSegment::MoveTo(_))) {
                    problems.push(format!("{at}: path does not start with MoveTo"));
                }
                for seg in &path.segments {
                    if !finite_segment(seg) {
                        problems.push(format!("{at}: non-finite segment {seg:?}"));
                    }
                }
                if let Some(fill) = &path.fill
                    && !valid_colour(fill.colour)
                {
                    problems.push(format!("{at}: fill colour {:?}", fill.colour));
                }
                if let Some(stroke) = &path.stroke {
                    if !valid_colour(stroke.colour) {
                        problems.push(format!("{at}: stroke colour {:?}", stroke.colour));
                    }
                    if !(stroke.width.is_finite() && stroke.width >= 0.0) {
                        problems.push(format!("{at}: stroke width {}", stroke.width));
                    }
                    if !stroke.dash_offset.is_finite() {
                        problems.push(format!("{at}: dash offset {}", stroke.dash_offset));
                    }
                    let dash_ok = stroke.dash.is_empty()
                        || (stroke.dash.iter().all(|d| d.is_finite() && *d >= 0.0)
                            && stroke.dash.iter().sum::<f64>() > 0.0);
                    if !dash_ok {
                        problems.push(format!("{at}: dash array {:?}", stroke.dash));
                    }
                }
                if !path.is_valid_depth() {
                    problems.push(format!(
                        "{at}: depth {:?} does not fit the path",
                        path.depth
                    ));
                }
                if in_depth && path.depth.is_none() {
                    problems.push(format!("{at}: path without a depth inside a depth group"));
                }
            }
            ItemKind::Glyphs(run) => {
                if in_depth {
                    problems.push(format!("{at}: glyph run inside a depth group"));
                }
                if !valid_colour(run.colour) {
                    problems.push(format!("{at}: glyph colour {:?}", run.colour));
                }
                if !(run.size_pt.is_finite() && run.size_pt > 0.0) {
                    problems.push(format!("{at}: glyph size {}", run.size_pt));
                }
                for g in &run.glyphs {
                    if !finite_point(Point::new(g.x, g.y)) {
                        problems.push(format!("{at}: glyph {} at ({}, {})", g.id, g.x, g.y));
                    }
                    let r = &g.text_range;
                    let in_text = r.start <= r.end
                        && r.end <= run.text.len()
                        && run.text.is_char_boundary(r.start)
                        && run.text.is_char_boundary(r.end);
                    if !in_text {
                        problems.push(format!("{at}: text range {r:?} in {:?}", run.text));
                    }
                }
            }
            ItemKind::Group {
                clip,
                transform,
                items,
            } => {
                if let Some(c) = clip {
                    if !finite_rect(c) {
                        problems.push(format!("{at}: clip {c:?}"));
                    }
                    if rotated {
                        problems.push(format!("{at}: clipped group beneath a rotation"));
                    }
                }
                let mut rotates = rotated;
                if let Some(t) = transform {
                    if !finite_transform(t) {
                        problems.push(format!("{at}: transform {t:?}"));
                    }
                    rotates |= t.b != 0.0 || t.c != 0.0;
                }
                check(items, rotates, in_depth, problems);
            }
            ItemKind::SectorClip { sector, items } => {
                if !sector.is_valid() {
                    problems.push(format!("{at}: invalid sector {sector:?}"));
                }
                if rotated {
                    problems.push(format!("{at}: sector clip beneath a rotation"));
                }
                if in_depth {
                    problems.push(format!("{at}: sector clip inside a depth group"));
                }
                check(items, rotated, in_depth, problems);
            }
            ItemKind::Dense { cells, items } => {
                if *cells == 0 {
                    problems.push(format!("{at}: dense group with no cells"));
                }
                if items.is_empty() {
                    problems.push(format!("{at}: dense group with no items"));
                }
                check(items, rotated, in_depth, problems);
            }
            ItemKind::Depth { items } => {
                if in_depth {
                    problems.push(format!("{at}: depth group inside a depth group"));
                }
                if items.is_empty() {
                    problems.push(format!("{at}: depth group with no items"));
                }
                check(items, rotated, true, problems);
            }
            ItemKind::Image(image) => {
                if !image.is_valid() {
                    problems.push(format!("{at}: invalid image {image:?}"));
                }
                let mesh_depths = match &image.geometry {
                    ImageGeometry::Mesh(mesh) => mesh.depths.is_some(),
                    ImageGeometry::Rect(_) => false,
                };
                if in_depth && image.depth.is_none() && !mesh_depths {
                    problems.push(format!("{at}: image without a depth inside a depth group"));
                }
                if !in_depth && (image.depth.is_some() || mesh_depths) {
                    problems.push(format!("{at}: image with a depth outside a depth group"));
                }
            }
            ItemKind::Markers(markers) => {
                if !markers.is_valid() {
                    problems.push(format!("{at}: invalid markers item"));
                }
                if !matches!(markers.outline.first(), Some(PathSegment::MoveTo(_))) {
                    problems.push(format!("{at}: marker outline does not start with MoveTo"));
                }
                for seg in markers.outline.iter() {
                    if !finite_segment(seg) {
                        problems.push(format!("{at}: non-finite marker outline segment {seg:?}"));
                    }
                }
                if !(markers.edge_width.is_finite() && markers.edge_width >= 0.0) {
                    problems.push(format!("{at}: marker edge width {}", markers.edge_width));
                }
                if markers.instances.is_empty() {
                    problems.push(format!("{at}: markers item with no instances"));
                }
                for instance in &markers.instances {
                    let index = instance.source_index;
                    if !finite_point(instance.position) {
                        problems.push(format!("{at}: marker {index} at {:?}", instance.position));
                    }
                    if !(instance.size_pt.is_finite() && instance.size_pt > 0.0) {
                        problems.push(format!("{at}: marker {index} of size {}", instance.size_pt));
                    }
                    if in_depth && !instance.depth.is_finite() {
                        problems.push(format!(
                            "{at}: marker {index} inside a depth group at depth {}",
                            instance.depth
                        ));
                    }
                    for (part, colour) in [("face", instance.face), ("edge", instance.edge)] {
                        if let Some(c) = colour
                            && !valid_colour(c)
                        {
                            problems.push(format!("{at}: marker {index} {part} colour {c:?}"));
                        }
                    }
                    if instance.face.is_none() && instance.edge.is_none() {
                        problems.push(format!(
                            "{at}: marker {index} with neither a face nor an edge"
                        ));
                    }
                }
            }
        }
    }
}

// Why: backends trust the compiler's validity guarantees (finite geometry, paths and marker outlines
// starting with MoveTo, sane dashes, edge widths and colours, marker instances with a finite position,
// a positive size, something to draw and, inside a depth group, a finite depth, text ranges inside
// their text, no clip beneath a rotation), so a figure exercising every artist must satisfy all of
// them.
#[test]
fn compiled_display_list_satisfies_the_validity_contract() {
    let scene = compile_figure(&gallery_like());
    let dl = &scene.display_list;
    assert!(dl.width_pt.is_finite() && dl.width_pt > 0.0);
    assert!(dl.height_pt.is_finite() && dl.height_pt > 0.0);
    assert!(valid_colour(dl.background));
    assert!(!dl.items.is_empty());
    let mut problems = Vec::new();
    check(&dl.items, false, false, &mut problems);
    assert!(
        problems.is_empty(),
        "{} problems:\n{}",
        problems.len(),
        problems.join("\n")
    );
}

/// A 1×3 figure of polar axes holding every artist a polar axes draws: a full turn with a series, a scatter, bars and
/// stairs; a clockwise partial sector from north with a hole, holding a filled contour, a surface and cells; and a full
/// turn with a logarithmic radius holding a scalar image.
fn polar_like() -> ironlab_ir::Figure {
    let mut fx = Fx::new();
    fx.fig.layout.cols = 3;
    let polar = |zero_deg: f64, hole: f64| Projection::Polar {
        polar: PolarView {
            zero_deg,
            hole,
            ..PolarView::default()
        },
    };

    let lines = fx.axes_in(cell(0, 0, 1, 1), polar(0.0, 0.0));
    let theta = linspace(0.0, 360.0, 37);
    let r: Vec<f64> = theta.iter().map(|t| 1.0 + t.to_radians().cos()).collect();
    fx.line(lines, &theta, &r, None, |s| {
        s.marker = ironlab_ir::MarkerStyle {
            visible: true,
            shape: MarkerShape::Circle,
            ..s.marker
        }
    });
    fx.scatter(
        lines,
        &[10.0, 100.0, 250.0],
        &[0.5, 1.5, 3.0],
        None,
        |_, _| {},
    );
    fx.bar(
        lines,
        &[45.0, 135.0, 225.0, 315.0],
        &[1.0, 2.0, 0.5, 1.5],
        |_, _| {},
    );
    fx.stairs(
        lines,
        &[0.0, 90.0, 180.0, 270.0, 360.0],
        &[0.8, 1.2, 0.4, 1.0],
        |_| {},
    );
    let ax = fx.ax(lines);
    ax.x.grid.visible = true;
    ax.y.grid.visible = true;
    ax.title = text("Full turn").map(Title::new);

    let fields = fx.axes_in(cell(0, 1, 1, 1), polar(90.0, 0.25));
    let a = linspace(-60.0, 60.0, 13);
    let rr = linspace(1.0, 5.0, 9);
    let field = |t: f64, r: f64| (t.to_radians() * 3.0).sin() * r;
    fx.contour(fields, &a, &rr, field, |c| {
        c.fill.visible = true;
        c.line.visible = false;
        c.levels = Some(Levels::Auto { count: 6 });
    });
    fx.surface(fields, &a, &rr, field, |_| {});
    let scale = fx.axes_scale(fields);
    fx.cells(
        fields,
        vec![2, 3],
        (0..6).map(f64::from).collect::<Vec<_>>(),
        Some(scale),
        |_, _| {},
    );
    let ax = fx.ax(fields);
    ax.x.reverse = true;
    ax.x.limits = Limits::Manual {
        min: -60.0,
        max: 60.0,
    };

    let image = fx.axes_in(cell(0, 2, 1, 1), polar(0.0, 0.0));
    fx.imagesc(
        image,
        vec![4, 6],
        (0..24).map(f64::from).collect::<Vec<_>>(),
        xy(range(30.0, 330.0), range(40.0, 100.0)),
        |_| {},
    );
    let ax = fx.ax(image);
    ax.y.scale = Scale::Log;
    ax.y.limits = Limits::Manual {
        min: 0.5,
        max: 200.0,
    };
    fx.build()
}

// Why: polar axes add the sector clip to the display list and draw every artist through new geometry (wedges, arcs,
// annular sectors and warped pixels); backends trust the same validity contract there as in Cartesian axes, and a
// sector clip must describe a region and never lie beneath a rotation or inside a depth group.
#[test]
fn a_polar_display_list_satisfies_the_validity_contract() {
    let scene = compile_figure(&polar_like());
    let mut problems = Vec::new();
    check(&scene.display_list.items, false, false, &mut problems);
    assert!(
        problems.is_empty(),
        "{} problems:\n{}",
        problems.len(),
        problems.join("\n")
    );
    let report = polar_like().validate();
    assert!(
        report.is_valid(),
        "the fixture is a valid figure: {:?}",
        report.errors
    );
}
