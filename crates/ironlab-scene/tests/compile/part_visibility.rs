//! What follows from drawing, or not drawing, each part of an artist: its line, its markers, their faces and edges,
//! and its fill.
//!
//! A part that is not drawn still leaves questions that the rest of the figure depends on: whether the artist takes a
//! colour of the colour order, whether its numbers reach the automatic limits of its colour scale, and whether a
//! `best` legend avoids it. These tests pin the answers, and the colours that each kind of colour scale gives to each
//! part that maps data. They pin these rules:
//!
//! - **Colour order.** A series takes its place from the colour of its line, whether or not the line is drawn. An
//!   automatic face, edge or fill takes a colour only when it is drawn.
//! - **Automatic limits.** A contour contributes its field when its bands are filled or its drawn isolines are
//!   colour-mapped, and a surface when a drawn face or edge is colour-mapped.
//! - **Contour levels.** A contour without levels of its own takes those of its scale, whatever colour its isolines
//!   have and whether or not it contributes to the limits of the scale.
//!
//! How a figure says that a part is not drawn is confined to the helpers of the first section, in which `None` stands
//! for a part that is not drawn.

use std::collections::BTreeMap;

use ironlab_ir::{
    Bar, Colour, ColourScaleKind, ColourScaleLevels, ColourSpec, Colourmap, ContinuousColourScale,
    Contour, DiscreteColourScale, Figure, FillStyle, InsideLegend, Legend, LegendLocation, Levels,
    Limits, LineStyle, MarkerShape, NodeId, OutOfRange, Series, Stairs, Surface,
};
use ironlab_scene::Scene;
use ironlab_scene::display::Rgba;
use ironlab_scene::maths::colourmap::VIRIDIS;

use crate::colour_scales::{categorical, entry, image_item, indexed, isoline_levels};
use crate::common::{COLOUR_ORDER, Fx, compile_figure, linspace, rgb8, rgb8_close, text, xy};
use crate::probe::{
    axes_hit, axes_legend_entries, axis_maps, bbox_of, centre, from_source, leaves,
    marker_instances, pixel,
};

const RED: Colour = Colour::rgb(1.0, 0.0, 0.0);
const GREEN: Colour = Colour::rgb(0.0, 1.0, 0.0);
const BLUE: Colour = Colour::rgb(0.0, 0.0, 1.0);

const AUTO: Option<ColourSpec> = Some(ColourSpec::Auto);
const MAPPED: Option<ColourSpec> = Some(ColourSpec::Colourmapped);
const BLACK: Option<ColourSpec> = Some(ColourSpec::Rgba {
    colour: Colour::BLACK,
});

// ---------------------------------------------------------------------------------------------------------------
// Parts that are drawn in a colour, or not drawn
// ---------------------------------------------------------------------------------------------------------------

/// The colour of a part, where `None` is a part that is not drawn.
fn part(colour: Option<ColourSpec>) -> ColourSpec {
    colour.unwrap_or(ColourSpec::None)
}

/// Draws a fill in a colour, or leaves it undrawn, keeping its colour.
fn paint_fill(fill: &mut FillStyle, colour: Option<ColourSpec>) {
    fill.visible = colour.is_some();
    fill.colour = colour.unwrap_or(fill.colour);
}

/// Draws a line in a colour, or leaves it undrawn, keeping its colour.
fn paint_line(line: &mut LineStyle, colour: Option<ColourSpec>) {
    line.visible = colour.is_some();
    line.colour = colour.unwrap_or(line.colour);
}

/// Leaves the line of a series undrawn, keeping its colour.
fn hide_series_line(s: &mut Series) {
    s.line.visible = false;
}

/// Draws circles at the points of a series.
fn mark(s: &mut Series, face: Option<ColourSpec>, edge: Option<ColourSpec>) {
    s.marker.shape = MarkerShape::Circle;
    s.marker.face = part(face);
    s.marker.edge = part(edge);
}

/// Leaves the markers of a series undrawn, keeping the colours of their faces and edges.
fn hide_markers(s: &mut Series) {
    s.marker.shape = MarkerShape::None;
}

/// Fills a series down to `base`.
fn fill_series(s: &mut Series, base: f64, fill: Option<ColourSpec>) {
    s.base = Some(base);
    paint_fill(&mut s.fill, fill);
}

fn paint_stairs(s: &mut Stairs, line: Option<ColourSpec>, fill: Option<ColourSpec>) {
    paint_line(&mut s.line, line);
    paint_fill(&mut s.fill, fill);
}

fn paint_bars(b: &mut Bar, face: Option<ColourSpec>, edge: Option<ColourSpec>) {
    paint_fill(&mut b.face, face);
    paint_line(&mut b.edge, edge);
}

fn paint_contour(c: &mut Contour, filled: bool, line: Option<ColourSpec>) {
    c.fill.visible = filled;
    paint_line(&mut c.line, line);
}

fn paint_surface(s: &mut Surface, face: Option<ColourSpec>, edge: Option<ColourSpec>) {
    paint_fill(&mut s.face, face);
    paint_line(&mut s.edge, edge);
}

// ---------------------------------------------------------------------------------------------------------------
// Probes
// ---------------------------------------------------------------------------------------------------------------

/// A fixed colour.
fn fixed(colour: Colour) -> Option<ColourSpec> {
    Some(ColourSpec::Rgba { colour })
}

fn rgb8_of(colour: Colour) -> [u8; 3] {
    [colour.r, colour.g, colour.b].map(|c| (c * 255.0).round() as u8)
}

/// Compiles a figure that validation accepts and the compiler draws in full.
#[track_caller]
fn compile_valid(fig: &Figure) -> Scene {
    assert_eq!(fig.validate().errors, vec![]);
    let scene = compile_figure(fig);
    assert!(scene.warnings.is_empty(), "{:?}", scene.warnings);
    scene
}

/// Whether a colour is that of a path's fill or of its stroke.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Paint {
    Fill,
    Stroke,
}

/// Returns the colour of every shape that an artist filled or stroked in a 2D axes, with the data x of the centre of
/// the shape.
fn painted(scene: &Scene, ax: NodeId, id: NodeId, paint: Paint) -> Vec<(f64, [u8; 3])> {
    let (xmap, _) = axis_maps(scene, ax);
    let mut out = Vec::new();
    for leaf in from_source(&leaves(scene), id) {
        let colour: Option<Rgba> = leaf.path().and_then(|p| match paint {
            Paint::Fill => p.fill.map(|f| f.colour),
            Paint::Stroke => p.stroke.as_ref().map(|s| s.colour),
        });
        let Some(colour) = colour else { continue };
        for shape in leaf.subpaths() {
            let box_ = bbox_of(shape).expect("a shape has points");
            out.push((xmap.to_data(centre(box_).x), rgb8(colour)));
        }
    }
    out
}

/// Asserts that an artist filled or stroked shapes centred at each of `expected`, and nowhere else, in their colours.
#[track_caller]
fn assert_painted(actual: &[(f64, [u8; 3])], expected: &[(f64, Colour)], what: &str) {
    for (x, colour) in expected {
        let here: Vec<_> = actual.iter().filter(|(c, _)| (c - x).abs() < 0.1).collect();
        assert!(!here.is_empty(), "{what}: nothing at {x} in {actual:?}");
        for (_, c) in here {
            assert!(
                rgb8_close(*c, rgb8_of(*colour)),
                "{what}: {c:?} at {x}, expected {:?}",
                rgb8_of(*colour)
            );
        }
    }
    for (c, _) in actual {
        assert!(
            expected.iter().any(|(x, _)| (c - x).abs() < 0.1),
            "{what}: something else is painted at {c}: {actual:?}"
        );
    }
}

/// Returns the place in the colour order of the one colour an artist filled or stroked with.
#[track_caller]
fn place_in_order(scene: &Scene, ax: NodeId, id: NodeId, paint: Paint) -> usize {
    let colours = painted(scene, ax, id, paint);
    let (_, first) = colours.first().expect("the artist is painted");
    assert!(colours.iter().all(|(_, c)| c == first), "{colours:?}");
    COLOUR_ORDER
        .iter()
        .position(|c| rgb8_close(*c, *first))
        .unwrap_or_else(|| panic!("{first:?} is not a colour of the order"))
}

/// Adds an automatic line after the artists under test, whose colour tells how many colours they took.
fn following_line(fx: &mut Fx, ax: NodeId) -> NodeId {
    fx.line(ax, &[0.0, 1.0], &[0.0, 1.0], None, |_| {})
}

// ---------------------------------------------------------------------------------------------------------------
// The colour order
// ---------------------------------------------------------------------------------------------------------------

// WHY: the order hands out colours so that automatic artists differ. Stairs whose line is fixed and whose fill is not
// drawn show no automatic colour, so taking one would skip a colour for the artist after them; with an automatic fill
// they do show one, and the artist after them must not repeat it.
#[test]
fn stairs_with_a_fixed_line_take_a_colour_only_for_an_automatic_fill_that_is_drawn() {
    for (what, fill, place) in [
        ("no fill", None, 0),
        ("a fixed fill", fixed(GREEN), 0),
        ("an automatic fill", AUTO, 1),
    ] {
        let mut fx = Fx::new();
        let ax = fx.axes2d(0, 0);
        let stairs = fx.stairs(ax, &[0.0, 1.0, 2.0], &[1.0, 2.0], |s| {
            s.base = Some(0.0);
            paint_stairs(s, fixed(RED), fill);
        });
        let next = following_line(&mut fx, ax);
        let scene = compile_valid(&fx.build());
        assert!(
            painted(&scene, ax, stairs, Paint::Stroke)
                .iter()
                .all(|(_, c)| *c == [255, 0, 0]),
            "{what}: the line stays red"
        );
        match fill {
            None => assert_eq!(painted(&scene, ax, stairs, Paint::Fill), vec![], "{what}"),
            AUTO => assert_eq!(place_in_order(&scene, ax, stairs, Paint::Fill), 0, "{what}"),
            Some(_) => assert!(
                painted(&scene, ax, stairs, Paint::Fill)
                    .iter()
                    .all(|(_, c)| *c == [0, 255, 0]),
                "{what}"
            ),
        }
        assert_eq!(
            place_in_order(&scene, ax, next, Paint::Stroke),
            place,
            "the line after stairs with {what}"
        );
    }
}

// WHY: bars take one colour when their face or their edge shows the colour of the series, and none when neither does,
// so that bars in fixed colours, hollow or without an outline, leave the order to the artists after them.
#[test]
fn bars_take_a_colour_only_for_an_automatic_face_or_edge_that_is_drawn() {
    for (what, face, edge, place) in [
        ("a fixed face and no edge", fixed(RED), None, 0),
        ("no face and a fixed edge", None, BLACK, 0),
        ("a fixed face and edge", fixed(RED), BLACK, 0),
        ("an automatic face and no edge", AUTO, None, 1),
        ("no face and an automatic edge", None, AUTO, 1),
        ("an automatic face and edge", AUTO, AUTO, 1),
    ] {
        let mut fx = Fx::new();
        let ax = fx.axes2d(0, 0);
        let bar = fx.bar(ax, &[0.0, 1.0], &[1.0, 2.0], |b, _| {
            paint_bars(b, face, edge)
        });
        let next = following_line(&mut fx, ax);
        let scene = compile_valid(&fx.build());
        for (paint, colour) in [(Paint::Fill, face), (Paint::Stroke, edge)] {
            let drawn = painted(&scene, ax, bar, paint);
            assert_eq!(drawn.is_empty(), colour.is_none(), "{what}: {paint:?}");
            if colour == AUTO {
                assert_eq!(
                    place_in_order(&scene, ax, bar, paint),
                    0,
                    "{what}: {paint:?}"
                );
            }
        }
        assert_eq!(
            place_in_order(&scene, ax, next, Paint::Stroke),
            place,
            "the line after bars with {what}"
        );
    }
}

// WHY: the colour of a series is that of its line, even where no line is drawn, so giving the markers of a scatter
// fixed colours must not recolour the artists after it. The scatter with automatic markers is covered by
// `automatic_series_take_the_colour_order_and_a_series_coloured_by_data_takes_none` in `series.rs`.
#[test]
fn a_scatter_in_fixed_marker_colours_keeps_its_place_in_the_colour_order() {
    let mut fx = Fx::new();
    let ax = fx.axes2d(0, 0);
    let scatter = fx.series(ax, &[0.0, 1.0], &[0.5, 0.5], None, |s, _| {
        hide_series_line(s);
        mark(s, fixed(RED), BLACK);
    });
    let next = following_line(&mut fx, ax);
    let scene = compile_valid(&fx.build());
    assert_eq!(painted(&scene, ax, scatter, Paint::Stroke), vec![]);
    assert_eq!(place_in_order(&scene, ax, next, Paint::Stroke), 1);
}

// WHY: a line coloured per segment takes a colour of the order only to draw its automatic marker colours in, so an
// automatic colour that is stored but not drawn, on a hidden marker or a hidden marker face, must take none. The case
// in which it is drawn is covered by
// `automatic_markers_of_a_series_coloured_per_segment_take_its_colour_from_the_colour_order` in `series.rs`.
#[test]
fn a_series_coloured_per_segment_takes_no_colour_for_automatic_marker_colours_it_does_not_draw() {
    type Case = (&'static str, usize, fn(&mut Series));
    let cases: [Case; 3] = [
        ("hidden markers of automatic face and edge", 0, |s| {
            mark(s, AUTO, AUTO);
            hide_markers(s);
        }),
        ("markers of no face and a fixed edge", 3, |s| {
            mark(s, None, BLACK)
        }),
        ("markers of a fixed face and no edge", 3, |s| {
            mark(s, BLACK, None)
        }),
    ];
    for (what, markers, edit) in cases {
        let mut fx = Fx::new();
        let ax = fx.axes2d(0, 0);
        let scale = fx.axes_scale(ax);
        let series = fx.series(ax, &[0.0, 1.0, 2.0], &[0.5; 3], None, |s, fx| {
            s.colour = Some(fx.vector(&[0.0, 1.0]));
            s.colour_scale = Some(scale);
            s.line.colour = ColourSpec::Colourmapped;
            edit(s);
        });
        let next = following_line(&mut fx, ax);
        let scene = compile_valid(&fx.build());
        assert_eq!(
            marker_instances(&leaves(&scene), series).len(),
            markers,
            "{what}"
        );
        assert_eq!(
            place_in_order(&scene, ax, next, Paint::Stroke),
            0,
            "the line after a series with {what}"
        );
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Automatic limits and contour levels
// ---------------------------------------------------------------------------------------------------------------

/// A figure of a scalar image of the two values `image` and of a contour without levels of its own, whose field is x
/// from `field.0` to `field.1`, through one scale of the given kind. Returns the figure, its axes, the image and the
/// contour.
fn image_and_contour(
    kind: ColourScaleKind,
    image: [f64; 2],
    field: (f64, f64),
    filled: bool,
    line: Option<ColourSpec>,
) -> (Figure, NodeId, NodeId, NodeId) {
    let mut fx = Fx::new();
    let ax = fx.axes2d(0, 0);
    let scale = fx.colour_scale(kind);
    let image = fx.scalar_image(
        ax,
        vec![1, 2],
        image.to_vec(),
        Some(scale),
        xy(None, None),
        |_| {},
    );
    let contour = fx.contour(
        ax,
        &linspace(field.0, field.1, 8),
        &[0.0, 1.0],
        |x, _| x,
        |c| {
            c.levels = None;
            c.colour_scale = Some(scale);
            paint_contour(c, filled, line);
        },
    );
    (fx.build(), ax, image, contour)
}

/// Asserts that the pixels of the two values of an image take the given entries of viridis.
#[track_caller]
fn assert_image_entries(scene: &Scene, image: NodeId, entries: [usize; 2], what: &str) {
    let item = image_item(scene, image);
    for (i, k) in entries.into_iter().enumerate() {
        let p = pixel(&item, 0, i);
        assert!(
            rgb8_close([p[0], p[1], p[2]], VIRIDIS[k]),
            "{what}: pixel {i} is {p:?}, expected entry {k}, {:?}",
            VIRIDIS[k]
        );
    }
}

/// Asserts that a contour strokes isolines at exactly `expected`, all black.
#[track_caller]
fn assert_black_isolines(scene: &Scene, ax: NodeId, contour: NodeId, expected: &[f64], what: &str) {
    let levels = isoline_levels(scene, ax, contour);
    assert!(
        levels.len() == expected.len()
            && levels
                .iter()
                .zip(expected)
                .all(|(a, e)| (a - e).abs() < 1e-6),
        "{what}: isolines at {levels:?}, expected {expected:?}"
    );
    for (x, colour) in painted(scene, ax, contour, Paint::Stroke) {
        assert_eq!(colour, [0, 0, 0], "{what}: the isoline at {x}");
    }
}

// WHY: black isolines of one field are drawn over a map of another. They show no colour of the scale, so their field
// must not stretch its limits and wash out the map, whereas filled bands do show its colours and must fit within
// them. Through a continuous scale, which offers no levels, the isolines take ten automatic levels of their own field.
#[test]
fn black_isolines_stay_out_of_the_limits_of_a_continuous_scale_unless_their_bands_are_filled() {
    let kind = || ColourScaleKind::Continuous(ContinuousColourScale::default());
    let tens: Vec<f64> = (1..10).map(|k| 10.0 * f64::from(k)).collect();
    // The image spans 0 to 10 and the field 0 to 100, so 10 is the top of the image alone and a tenth of both.
    for (what, filled, top) in [
        ("isolines alone", false, 255),
        ("filled bands", true, entry(0.1)),
    ] {
        let (fig, ax, image, contour) =
            image_and_contour(kind(), [0.0, 10.0], (0.0, 100.0), filled, BLACK);
        let scene = compile_valid(&fig);
        assert_image_entries(&scene, image, [0, top], what);
        assert_black_isolines(&scene, ax, contour, &tens, what);
        assert_eq!(
            painted(&scene, ax, contour, Paint::Fill).is_empty(),
            !filled,
            "{what}"
        );
    }

    // A contour that draws neither part maps nothing, and colour-mapped isolines map their field.
    for (what, line, top) in [
        ("no isolines", None, 255),
        ("mapped isolines", MAPPED, entry(0.1)),
        ("automatic isolines", AUTO, entry(0.1)),
    ] {
        let (fig, ax, image, contour) =
            image_and_contour(kind(), [0.0, 10.0], (0.0, 100.0), false, line);
        let scene = compile_valid(&fig);
        assert_image_entries(&scene, image, [0, top], what);
        assert_eq!(
            isoline_levels(&scene, ax, contour).is_empty(),
            line.is_none(),
            "{what}"
        );
    }
}

// WHY: the isolines of a contour without levels of its own lie at the band edges of its discrete scale, so that lines
// and bands can be read together. That holds for black isolines too, although their field takes no part in choosing
// the edges: with automatic edges, the lines lie where the other artist of the scale puts them.
#[test]
fn black_isolines_lie_at_the_automatic_band_edges_that_the_other_artists_of_a_discrete_scale_set() {
    let kind = || {
        ColourScaleKind::Discrete(DiscreteColourScale {
            levels: ColourScaleLevels::Auto {
                count: 5,
                limits: Limits::Auto,
            },
            ..DiscreteColourScale::default()
        })
    };
    // Five bands of the image's 0 to 10 have edges every 2.
    let (fig, ax, image, contour) =
        image_and_contour(kind(), [0.0, 10.0], (-50.0, 50.0), false, BLACK);
    let scene = compile_valid(&fig);
    assert_image_entries(&scene, image, [0, 255], "isolines alone");
    let edges = [0.0, 2.0, 4.0, 6.0, 8.0, 10.0];
    assert_black_isolines(&scene, ax, contour, &edges, "isolines alone");

    // With its bands filled the field counts, so the edges run from -50 to 50 with a nice step of 20 between, and
    // both values of the image lie in the fourth of the six bands, from 0 to 20.
    let (fig, ax, image, contour) =
        image_and_contour(kind(), [0.0, 10.0], (-50.0, 50.0), true, BLACK);
    let scene = compile_valid(&fig);
    assert_image_entries(&scene, image, [entry(0.6); 2], "filled bands");
    let inner: Vec<f64> = isoline_levels(&scene, ax, contour)
        .into_iter()
        .filter(|level| level.abs() < 49.0)
        .collect();
    assert_eq!(inner.len(), 5, "{inner:?}");
    for (level, expected) in inner.iter().zip([-40.0, -20.0, 0.0, 20.0, 40.0]) {
        assert!((level - expected).abs() < 1e-6, "{inner:?}");
    }
}

// WHY: through an indexed or categorical scale the isolines separate the entries, whatever their colour. Black ones
// look no value up, so a field that is not made of whole numbers is no mistake for them, even under a strict policy;
// filled bands do look their field up, so the same field is refused.
#[test]
fn black_isolines_separate_the_entries_of_an_index_mapped_scale_without_looking_their_field_up() {
    for kind in [
        indexed(vec![RED, GREEN, BLUE], OutOfRange::Strict),
        categorical(vec![RED, GREEN, BLUE], OutOfRange::Strict),
    ] {
        let (fig, ax, image, contour) =
            image_and_contour(kind.clone(), [0.0, 2.0], (-50.0, 50.0), false, BLACK);
        let scene = compile_valid(&fig);
        assert_black_isolines(&scene, ax, contour, &[0.5, 1.5], &format!("{kind:?}"));
        let item = image_item(&scene, image);
        assert_eq!(pixel(&item, 0, 0), [255, 0, 0, 255], "{kind:?}");
        assert_eq!(pixel(&item, 0, 1), [0, 0, 255, 255], "{kind:?}");

        let (fig, _, _, contour) =
            image_and_contour(kind.clone(), [0.0, 2.0], (-50.0, 50.0), true, BLACK);
        assert!(!fig.validate().errors.is_empty(), "{kind:?}");
        let scene = compile_figure(&fig);
        assert!(
            from_source(&leaves(&scene), contour).is_empty(),
            "{kind:?}: a filled contour of values that name no entry is left out"
        );
    }
}

// WHY: a surface maps its field exactly when a part that shows colours of the scale is drawn. A surface in fixed
// colours must not stretch the limits of the artists beside it, and a wire mesh with no faces, whose edges are mapped,
// must lie within them.
#[test]
fn a_surface_contributes_to_automatic_limits_exactly_when_a_drawn_face_or_edge_is_mapped() {
    for (what, face, edge, contributes) in [
        ("a fixed face and no edge", fixed(RED), None, false),
        ("a fixed face and edge", fixed(RED), BLACK, false),
        ("no face and a fixed edge", None, BLACK, false),
        ("neither face nor edge", None, None, false),
        ("no face and a mapped edge", None, MAPPED, true),
        ("no face and an automatic edge", None, AUTO, true),
        ("a fixed face and a mapped edge", fixed(RED), MAPPED, true),
        ("a mapped face and no edge", MAPPED, None, true),
        ("an automatic face and no edge", AUTO, None, true),
    ] {
        let mut fx = Fx::new();
        let ax = fx.axes2d(0, 0);
        let scale = fx.axes_scale(ax);
        let image = fx.scalar_image(
            ax,
            vec![1, 2],
            vec![0.0, 10.0],
            Some(scale),
            xy(None, None),
            |_| {},
        );
        let surface = fx.surface(
            ax,
            &[0.0, 1.0],
            &[0.0, 1.0],
            |x, _| 100.0 * x,
            |s| paint_surface(s, face, edge),
        );
        let scene = compile_figure(&fx.build());
        let top = if contributes { entry(0.1) } else { 255 };
        assert_image_entries(&scene, image, [0, top], what);
        for (paint, colour) in [(Paint::Fill, face), (Paint::Stroke, edge)] {
            assert_eq!(
                painted(&scene, ax, surface, paint).is_empty(),
                colour.is_none(),
                "{what}: {paint:?}"
            );
        }
    }
}

// ---------------------------------------------------------------------------------------------------------------
// The best legend location
// ---------------------------------------------------------------------------------------------------------------

/// Compiles an axes from 0 to 10 along x and y with a one-entry legend placed at `best` over the artists that `add`
/// adds, and returns the corner in which it lands.
fn best_corner(add: impl FnOnce(&mut Fx, NodeId)) -> &'static str {
    let mut fx = Fx::new();
    let ax = fx.axes2d(0, 0);
    // The line that is keyed crosses the middle of the plot, clear of every corner.
    fx.line(ax, &[4.0, 6.0], &[5.0, 5.0], None, |s| {
        s.label = text("Keyed")
    });
    add(&mut fx, ax);
    let axes = fx.ax(ax);
    for axis in [&mut axes.x, &mut axes.y] {
        axis.limits = Limits::Manual {
            min: 0.0,
            max: 10.0,
        };
    }
    axes.legend = Some(Legend::Inside(InsideLegend {
        location: LegendLocation::Best,
        ..InsideLegend::default()
    }));
    let scene = compile_valid(&fx.build());
    let entries = axes_legend_entries(&scene, ax);
    assert_eq!(entries.len(), 1);
    let (at, plot) = (centre(entries[0].rect), axes_hit(&scene, ax).plot_rect);
    let middle = centre(plot);
    match (at.y < middle.y, at.x > middle.x) {
        (true, true) => "north-east",
        (true, false) => "north-west",
        (false, true) => "south-east",
        (false, false) => "south-west",
    }
}

/// How an artist of one part is drawn near a corner.
#[derive(Clone, Copy, Debug)]
enum Only {
    Line,
    Markers,
    Fill,
}

/// Adds a series of two points from `x` to `x + 0.5` at the height `y`, drawn by one part alone. A fill runs down to
/// 0.3 below the points.
fn near(fx: &mut Fx, ax: NodeId, x: f64, y: f64, only: Only) {
    fx.series(ax, &[x, x + 0.5], &[y, y], None, |s, _| match only {
        Only::Line => {}
        Only::Markers => {
            hide_series_line(s);
            mark(s, AUTO, None);
        }
        Only::Fill => {
            hide_series_line(s);
            fill_series(s, y - 0.3, AUTO);
        }
    });
}

// WHY: `best` keeps the legend off whatever is drawn, so an artist drawn by one part alone must be avoided as much as
// one drawn by them all, whichever part it is. The corners are tried in the order north-east, north-west, south-east,
// south-west, and the first that covers the least is taken.
#[test]
fn a_best_legend_avoids_an_artist_drawn_by_its_line_its_markers_or_its_fill_alone() {
    assert_eq!(best_corner(|_, _| {}), "north-east", "every corner is free");
    for only in [Only::Line, Only::Markers, Only::Fill] {
        assert_eq!(
            best_corner(|fx, ax| near(fx, ax, 9.0, 9.5, only)),
            "north-west",
            "{only:?} in the north-east"
        );
    }
    assert_eq!(
        best_corner(|fx, ax| {
            near(fx, ax, 9.0, 9.5, Only::Line);
            near(fx, ax, 0.6, 9.5, Only::Markers);
        }),
        "south-east"
    );
    assert_eq!(
        best_corner(|fx, ax| {
            near(fx, ax, 9.0, 9.5, Only::Line);
            near(fx, ax, 0.6, 9.5, Only::Markers);
            near(fx, ax, 9.0, 0.7, Only::Fill);
        }),
        "south-west"
    );
}

// WHY: a part that is not drawn covers nothing, so the legend may lie where it would have been: the fill of a line at
// the top reaches the bottom of the plot only when it is drawn.
#[test]
fn a_best_legend_ignores_a_fill_that_is_not_drawn() {
    let corner = |fill| {
        best_corner(|fx, ax| {
            fx.series(ax, &[9.0, 9.5], &[9.5, 9.5], None, |s, _| {
                fill_series(s, 0.5, fill);
            });
            near(fx, ax, 0.6, 9.5, Only::Markers);
        })
    };
    assert_eq!(corner(None), "south-east");
    assert_eq!(corner(AUTO), "south-west");
}

// ---------------------------------------------------------------------------------------------------------------
// Every kind of colour scale on every part that maps data
// ---------------------------------------------------------------------------------------------------------------

/// One colour scale of each kind, each of which maps 0 to red, 1 to green and 2 to blue: a continuous one whose
/// colourmap lists the three between 0 and 2, a discrete one of three bands centred on the three values, and the
/// three entries of an indexed and of a categorical one.
fn kinds() -> BTreeMap<&'static str, ColourScaleKind> {
    let colours = vec![RED, GREEN, BLUE];
    let colourmap = Colourmap::Listed {
        colours: colours.clone(),
    };
    BTreeMap::from([
        (
            "continuous",
            ColourScaleKind::Continuous(ContinuousColourScale {
                colourmap: colourmap.clone(),
                limits: Limits::Manual { min: 0.0, max: 2.0 },
                ..ContinuousColourScale::default()
            }),
        ),
        (
            "discrete",
            ColourScaleKind::Discrete(DiscreteColourScale {
                colourmap,
                levels: ColourScaleLevels::Explicit {
                    values: vec![-0.5, 0.5, 1.5, 2.5],
                },
                ..DiscreteColourScale::default()
            }),
        ),
        ("indexed", indexed(colours.clone(), OutOfRange::Transparent)),
        ("categorical", categorical(colours, OutOfRange::Transparent)),
    ])
}

/// Red, green and blue at the places 0, 1 and 2, each moved by `offset`.
fn at_places(offset: f64) -> [(f64, Colour); 3] {
    [(offset, RED), (1.0 + offset, GREEN), (2.0 + offset, BLUE)]
}

// WHY: a series with one value per point colours its markers by its data even where it draws no line, through a scale
// of any kind: a colourmapped face looks its value up, and an automatic edge follows the mapped line that is not
// drawn.
#[test]
fn every_kind_of_scale_colours_the_markers_of_a_series_per_point() {
    for (name, kind) in kinds() {
        let mut fx = Fx::new();
        let ax = fx.axes2d(0, 0);
        let scale = fx.colour_scale(kind);
        let id = fx.series(ax, &[0.0, 1.0, 2.0], &[0.0; 3], None, |s, fx| {
            s.colour = Some(fx.vector(&[0.0, 1.0, 2.0]));
            s.colour_scale = Some(scale);
            s.line.colour = ColourSpec::Colourmapped;
            hide_series_line(s);
            mark(s, MAPPED, AUTO);
        });
        let scene = compile_valid(&fx.build());
        assert_eq!(painted(&scene, ax, id, Paint::Stroke), vec![], "{name}");
        let markers = marker_instances(&leaves(&scene), id);
        assert_eq!(markers.len(), 3, "{name}");
        for m in markers {
            let expected = rgb8_of([RED, GREEN, BLUE][m.source_index]);
            for colour in [m.face, m.edge] {
                assert_eq!(
                    colour.map(rgb8),
                    Some(expected),
                    "{name}: marker {}",
                    m.source_index
                );
            }
        }
    }
}

// WHY: a series with one value per segment strokes each segment in the one colour its scale gives the value.
#[test]
fn every_kind_of_scale_colours_the_segments_of_a_series() {
    for (name, kind) in kinds() {
        let mut fx = Fx::new();
        let ax = fx.axes2d(0, 0);
        let scale = fx.colour_scale(kind);
        let id = fx.series(ax, &[0.0, 1.0, 2.0, 3.0], &[0.0; 4], None, |s, fx| {
            s.colour = Some(fx.vector(&[0.0, 1.0, 2.0]));
            s.colour_scale = Some(scale);
            s.line.colour = ColourSpec::Colourmapped;
        });
        let scene = compile_valid(&fx.build());
        assert_painted(
            &painted(&scene, ax, id, Paint::Stroke),
            &at_places(0.5),
            name,
        );
    }
}

// WHY: the faces and the outlines of bars take the colours of their data through a scale of any kind, alone or
// together.
#[test]
fn every_kind_of_scale_colours_the_faces_and_edges_of_bars() {
    for (name, kind) in kinds() {
        for (face, edge) in [(MAPPED, None), (None, MAPPED), (MAPPED, MAPPED)] {
            let mut fx = Fx::new();
            let ax = fx.axes2d(0, 0);
            let scale = fx.colour_scale(kind.clone());
            let id = fx.bar(ax, &[0.0, 1.0, 2.0], &[1.0; 3], |b, fx| {
                b.colour = Some(fx.vector(&[0.0, 1.0, 2.0]));
                b.colour_scale = Some(scale);
                paint_bars(b, face, edge);
            });
            let scene = compile_valid(&fx.build());
            for (paint, colour) in [(Paint::Fill, face), (Paint::Stroke, edge)] {
                let drawn = painted(&scene, ax, id, paint);
                match colour {
                    Some(_) => assert_painted(&drawn, &at_places(0.0), name),
                    None => assert_eq!(drawn, vec![], "{name}: {paint:?}"),
                }
            }
        }
    }
}

// WHY: with levels of its own, a contour paints each band in the colour of the middle of the band and each isoline in
// the colour of its level, through a scale of any kind.
#[test]
fn every_kind_of_scale_colours_the_bands_and_the_isolines_of_a_contour_with_levels_of_its_own() {
    for (name, kind) in kinds() {
        // The bands of a field from -0.5 to 2.5 between levels at 0.5 and 1.5 have the middles 0, 1 and 2.
        for (filled, levels, paint) in [
            (true, vec![0.5, 1.5], Paint::Fill),
            (false, vec![0.0, 1.0, 2.0], Paint::Stroke),
        ] {
            let mut fx = Fx::new();
            let ax = fx.axes2d(0, 0);
            let scale = fx.colour_scale(kind.clone());
            let id = fx.contour(
                ax,
                &[-0.5, 2.5],
                &[0.0, 1.0],
                |x, _| x,
                |c| {
                    c.levels = Some(Levels::Explicit { values: levels });
                    c.colour_scale = Some(scale);
                    paint_contour(c, filled, if filled { None } else { MAPPED });
                },
            );
            let scene = compile_valid(&fx.build());
            assert_painted(
                &painted(&scene, ax, id, paint),
                &at_places(0.0),
                &format!("{name}, {paint:?}"),
            );
        }
    }
}

// WHY: the faces and the edges of a surface look the same value up in the same scale, so a wire mesh without faces
// shows the colours that the faces would have had.
#[test]
fn every_kind_of_scale_colours_the_faces_and_the_edges_of_a_surface() {
    for (name, kind) in kinds() {
        for (face, edge, paint) in [(MAPPED, None, Paint::Fill), (None, MAPPED, Paint::Stroke)] {
            let mut fx = Fx::new();
            let ax = fx.axes2d(0, 0);
            let scale = fx.colour_scale(kind.clone());
            // One face each, of one value at all four corners, so that the mean and the first corner agree.
            let surfaces = [0.0, 1.0, 2.0].map(|v| {
                fx.surface(
                    ax,
                    &[v - 0.4, v + 0.4],
                    &[0.0, 1.0],
                    |_, _| v,
                    |s| {
                        s.colour_scale = Some(scale);
                        paint_surface(s, face, edge);
                    },
                )
            });
            let scene = compile_valid(&fx.build());
            let drawn: Vec<_> = surfaces
                .iter()
                .flat_map(|id| painted(&scene, ax, *id, paint))
                .collect();
            assert_painted(&drawn, &at_places(0.0), &format!("{name}, {paint:?}"));
        }
    }
}

// WHY: an 8-bit value is the whole number it denotes through a scale of any kind, so an array of bytes draws as the
// same numbers in floating point do. Only scalar images and cells take bytes.
#[test]
fn every_kind_of_scale_colours_the_bytes_of_scalar_images_and_cells() {
    for (name, kind) in kinds() {
        let mut fx = Fx::new();
        let ax = fx.axes2d(0, 0);
        let scale = fx.colour_scale(kind);
        let image = fx.scalar_image(
            ax,
            vec![1, 3],
            vec![0u8, 1, 2],
            Some(scale),
            xy(None, None),
            |_| {},
        );
        let cells = fx.cells(ax, vec![1, 3], vec![0u8, 1, 2], Some(scale), |_, _| {});
        let scene = compile_valid(&fx.build());
        let item = image_item(&scene, image);
        for (i, colour) in [RED, GREEN, BLUE].into_iter().enumerate() {
            let [r, g, b] = rgb8_of(colour);
            assert_eq!(pixel(&item, 0, i), [r, g, b, 255], "{name}: pixel {i}");
        }
        assert_painted(
            &painted(&scene, ax, cells, Paint::Fill),
            &at_places(0.0),
            name,
        );
    }
}
