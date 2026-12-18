//! What a figure built through the facade draws of each part of an artist, where the setters of one part meet another:
//! a fixed colour over colour data, the isolines of filled contours, the width of marker edges beside a line, and the
//! line and marker of a legend sample.
//!
//! These tests compile the figure and read what is drawn, so they hold however the figure stores that a part is not
//! drawn. What each setter stores belongs to the tests of its artist.

mod common;

use common::{colourbar_span, compile, filled_paths, series, stroke_colours};
use ironlab::prelude::*;
use ironlab_scene::display::{ItemKind, MarkersItem, PathSegment, Rgba, Stroke};
use ironlab_scene::hit::AxesHitKind;
use ironlab_scene::maths::colourmap::VIRIDIS;

const RED: Colour = Colour::rgb(1.0, 0.0, 0.0);
const ORANGE: [u8; 3] = [0xE6, 0x9F, 0x00];

// ---------------------------------------------------------------------------------------------------------------
// Probes
// ---------------------------------------------------------------------------------------------------------------

fn rgb8(c: Rgba) -> [u8; 3] {
    [c.r, c.g, c.b].map(|v| (v * 255.0).round() as u8)
}

/// What a node of the figure draws, apart from text.
#[derive(Debug, Default)]
struct Drawn {
    markers: Vec<MarkersItem>,
    /// Every stroke, with the x of the first point of its path on the page.
    strokes: Vec<(f64, Stroke)>,
}

/// Returns what a node draws once the figure, which must be valid, is compiled.
#[track_caller]
fn drawn(fig: &Figure, id: NodeId) -> Drawn {
    assert!(fig.validate().is_valid(), "{:?}", fig.validate());
    let mut out = Drawn::default();
    compile(fig)
        .display_list
        .visit_leaves(|item, transform, _| {
            if item.source != Some(id) {
                return;
            }
            match &item.kind {
                ItemKind::Markers(markers) => out.markers.push(markers.clone()),
                ItemKind::Path(path) => {
                    if let (Some(stroke), Some(PathSegment::MoveTo(p))) =
                        (&path.stroke, path.segments.first())
                    {
                        out.strokes.push((transform.apply(*p).x, stroke.clone()));
                    }
                }
                _ => {}
            }
        });
    out
}

/// The colours of the face and of the edge of a marker, where `None` is a part that is not drawn.
type FaceAndEdge = (Option<[u8; 3]>, Option<[u8; 3]>);

/// Returns the colours of the faces and of the edges of the markers of a node, in the order of their points.
#[track_caller]
fn marker_colours(fig: &Figure, id: NodeId) -> Vec<FaceAndEdge> {
    drawn(fig, id)
        .markers
        .iter()
        .flat_map(|m| &m.instances)
        .map(|m| (m.face.map(rgb8), m.edge.map(rgb8)))
        .collect()
}

/// Returns the data x of each isoline of a contour of a field of x alone, in increasing order.
#[track_caller]
fn isolines(fig: &Figure, id: NodeId) -> Vec<f64> {
    let scene = compile(fig);
    let AxesHitKind::TwoD { x, .. } = scene.hit_map.axes[0].kind else {
        panic!("the axes is two-dimensional");
    };
    let mut levels: Vec<f64> = drawn(fig, id)
        .strokes
        .iter()
        .map(|(at, _)| x.to_data(*at))
        .collect();
    levels.sort_by(f64::total_cmp);
    levels
}

#[track_caller]
fn assert_levels(actual: &[f64], expected: &[f64]) {
    assert!(
        actual.len() == expected.len()
            && actual
                .iter()
                .zip(expected)
                .all(|(a, e)| (a - e).abs() < 1e-6),
        "isolines at {actual:?}, expected {expected:?}"
    );
}

// ---------------------------------------------------------------------------------------------------------------
// A fixed colour over colour data
// ---------------------------------------------------------------------------------------------------------------

// WHY: a fixed colour given to a scatter after its colour data colours the series, so the markers that follow the
// series take it, whereas the data and the scale stay for a marker part that asks for them. The data still set the
// limits of the scale, so that the part that shows them, and any colourbar, span them.
#[test]
fn a_fixed_colour_over_the_colour_data_of_a_scatter_paints_the_markers_that_follow_the_series() {
    let x = [0.0, 1.0, 2.0];
    let values = [10.0, 20.0, 30.0];
    let red = Some([255, 0, 0]);
    let mapped = [0, 128, 255].map(|k| Some(VIRIDIS[k]));

    let build = |edit: fn(&mut SeriesMut<'_>)| {
        let mut fig = Figure::new();
        let mut ax = fig.axes(0, 0);
        let id = {
            let mut s = ax.scatter(x, x);
            s.colour_data(values).colour(RED);
            edit(&mut s);
            s.id()
        };
        let next = ax.plot(x, x).id();
        let scale = ax.colour_scale().id();
        ax.colourbar(scale, InsideColourbarSide::East);
        (fig, id, next, scale)
    };

    let (fig, id, next, scale) = build(|_| {});
    let s = series(&fig, id);
    assert!(s.colour.is_some(), "the colour data is kept");
    assert_eq!(s.colour_scale, Some(scale), "the scale is kept");
    assert_eq!(colourbar_span(&fig, scale), (10.0, 30.0));
    assert!(
        drawn(&fig, id).strokes.is_empty(),
        "a colour does not give a scatter a line"
    );
    assert_eq!(
        marker_colours(&fig, id),
        vec![(None, red); 3],
        "open markers take the fixed colour on their edges"
    );
    assert_eq!(
        stroke_colours(&fig, next).into_iter().collect::<Vec<_>>(),
        vec![[ORANGE[0], ORANGE[1], ORANGE[2], 255]],
        "a series of a fixed colour takes none from the order"
    );

    let (fig, id, ..) = build(|s| {
        s.filled();
    });
    assert_eq!(marker_colours(&fig, id), vec![(red, red); 3], "filled");

    let (fig, id, ..) = build(|s| {
        s.marker_face(ColourSpec::Colourmapped);
    });
    assert_eq!(
        marker_colours(&fig, id),
        mapped.map(|face| (face, red)).to_vec(),
        "a colourmapped face shows the data inside a fixed edge"
    );

    let (fig, id, ..) = build(|s| {
        s.marker_edge(ColourSpec::Colourmapped);
    });
    assert_eq!(
        marker_colours(&fig, id),
        mapped.map(|edge| (None, edge)).to_vec(),
        "a colourmapped edge shows the data"
    );
}

// ---------------------------------------------------------------------------------------------------------------
// Filled contours
// ---------------------------------------------------------------------------------------------------------------

/// Adds filled contours of the field x from 0 to 10 and returns their identifier.
fn bands(fig: &mut Figure, edit: impl FnOnce(&mut ContourMut<'_>)) -> NodeId {
    let x = linspace(0.0, 10.0, 8);
    let z = Matrix::from_fn(2, x.len(), |_, col| x[col]);
    let mut ax = fig.axes(0, 0);
    let mut contour = ax.contourf(&x, [0.0, 1.0], &z);
    edit(&mut contour);
    contour.id()
}

/// Returns the colours of the bands of a filled contour, from the lowest to the highest.
fn band_colours(fig: &Figure, id: NodeId) -> Vec<[u8; 3]> {
    filled_paths(fig, id)
        .iter()
        .map(|([r, g, b, _], _)| [*r, *g, *b])
        .collect()
}

// WHY: filled contours show their levels by where the colour changes, so `contourf` draws no isolines of its own, and
// a width alone, which says nothing of a colour, does not ask for any.
#[test]
fn filled_contours_draw_no_isolines_until_they_are_given_a_colour() {
    for edit in [
        (|_| {}) as fn(&mut ContourMut<'_>),
        |c| {
            c.line_width(2.0);
        },
        |c| {
            c.colour(None::<Colour>);
        },
    ] {
        let mut fig = Figure::new();
        let id = bands(&mut fig, edit);
        assert_eq!(isolines(&fig, id), Vec::<f64>::new());
        assert_eq!(
            band_colours(&fig, id).len(),
            10,
            "ten bands between and beyond the nine whole numbers inside the field"
        );
    }
}

// WHY: isolines of a fixed colour over the bands mark the levels at which the bands change, so they lie at the same
// levels, whether the contour states them or leaves them automatic, and leave the colours of the bands alone.
#[test]
fn filled_contours_given_a_fixed_colour_draw_isolines_at_the_levels_of_their_bands() {
    let black = std::collections::BTreeSet::from([[0, 0, 0, 255]]);

    let mut fig = Figure::new();
    let id = bands(&mut fig, |c| {
        c.colour(Colour::BLACK).line_width(1.25);
    });
    let whole: Vec<f64> = (1..10).map(f64::from).collect();
    assert_levels(&isolines(&fig, id), &whole);
    assert_eq!(stroke_colours(&fig, id), black);
    assert!(
        drawn(&fig, id)
            .strokes
            .iter()
            .all(|(_, stroke)| stroke.width == 1.25)
    );

    // Between limits of 0 and 10, the bands 0 to 2, 2 to 5, 5 to 7 and 7 to 10 have the middles 1, 3.5, 6 and 8.5,
    // whose places in the 256 entries of viridis are 25, 89, 153 and 217.
    let expected = [25, 89, 153, 217].map(|k| VIRIDIS[k]);
    for line in [None, Some(Colour::BLACK)] {
        let mut fig = Figure::new();
        let id = bands(&mut fig, |c| {
            c.level_values([2.0, 5.0, 7.0]).colour(line);
        });
        assert_eq!(band_colours(&fig, id), expected, "{line:?}");
        if line.is_some() {
            assert_levels(&isolines(&fig, id), &[2.0, 5.0, 7.0]);
            assert_eq!(stroke_colours(&fig, id), black);
        } else {
            assert_levels(&isolines(&fig, id), &[]);
        }
    }
}

// ---------------------------------------------------------------------------------------------------------------
// The width of marker edges
// ---------------------------------------------------------------------------------------------------------------

/// Returns the width of the marker edges of a series in the plot and in the legend.
#[track_caller]
fn edge_widths(edit: impl FnOnce(&mut AxesMut<'_>) -> NodeId) -> (f64, f64) {
    let mut fig = Figure::new();
    let (id, axes) = {
        let mut ax = fig.axes(0, 0);
        ax.legend(LegendLocation::NorthEast);
        (edit(&mut ax), ax.id())
    };
    // The legend inside the axes is drawn by the axes, and draws the only markers that the axes draws.
    let [plot, legend] = [id, axes].map(|node| {
        let markers = drawn(&fig, node).markers;
        assert_eq!(markers.len(), 1, "{node}: {markers:?}");
        assert!(
            markers[0].instances.iter().all(|m| m.edge.is_some()),
            "{node}: the edges are drawn"
        );
        markers[0].edge_width
    });
    (plot, legend)
}

// WHY: the outline of a marker should look as heavy as the line it sits on, without vanishing on a hairline or
// filling the marker on a thick line, so it is as wide as the line, held between 0.5 and 1.5 points; beside no line it
// is 0.5 points. The key must show the marker as the plot does. The rule depends on the line that is drawn in the end
// and not on the order in which the author set its parts.
#[test]
fn marker_edges_are_as_wide_as_a_drawn_line_from_half_a_point_to_one_and_a_half() {
    const X: [f64; 2] = [0.0, 1.0];
    for (width_pt, expected) in [(0.25, 0.5), (1.0, 1.0), (3.0, 1.5)] {
        let last = edge_widths(|ax| {
            ax.plot(X, X)
                .label("m")
                .marker(Marker::Circle)
                .line_width(width_pt)
                .id()
        });
        assert_eq!(last, (expected, expected), "width {width_pt} set last");
        let first = edge_widths(|ax| {
            ax.plot(X, X)
                .label("m")
                .line_width(width_pt)
                .marker(Marker::Circle)
                .id()
        });
        assert_eq!(first, (expected, expected), "width {width_pt} set first");

        let scatter = edge_widths(|ax| ax.scatter(X, X).label("m").line_width(width_pt).id());
        assert_eq!(scatter, (0.5, 0.5), "a scatter of unused width {width_pt}");
        let joined = edge_widths(|ax| {
            ax.scatter(X, X)
                .label("m")
                .line_width(width_pt)
                .dash(Dash::Solid)
                .id()
        });
        assert_eq!(
            joined,
            (expected, expected),
            "a scatter of width {width_pt} joined by a line"
        );
        let unjoined = edge_widths(|ax| {
            ax.plot(X, X)
                .label("m")
                .marker(Marker::Circle)
                .line_width(width_pt)
                .dash(None::<Dash>)
                .id()
        });
        assert_eq!(
            unjoined,
            (0.5, 0.5),
            "a plot of width {width_pt} whose line is removed"
        );
    }

    // Neither family is given a width: the default line of a plot is 0.75 points wide.
    let plot = edge_widths(|ax| ax.plot(X, X).label("m").marker(Marker::Circle).id());
    assert_eq!(plot, (0.75, 0.75));
    let scatter = edge_widths(|ax| ax.scatter(X, X).label("m").id());
    assert_eq!(scatter, (0.5, 0.5));
    // Colouring by data leaves the widths alone.
    let mapped = edge_widths(|ax| {
        ax.plot(X, X)
            .label("m")
            .line_width(3.0)
            .marker(Marker::Circle)
            .colour_data(X)
            .id()
    });
    assert_eq!(mapped, (1.5, 1.5));
}

// ---------------------------------------------------------------------------------------------------------------
// Legend samples that stand for no artist
// ---------------------------------------------------------------------------------------------------------------

/// Returns what an unboxed legend panel draws of the sample of its one custom item.
#[track_caller]
fn sample(sample: LegendSample) -> Drawn {
    let mut fig = Figure::new();
    let panel = fig
        .panel(0, 0)
        .legend()
        .boxed(false)
        .custom_item(sample, "Meaning")
        .id();
    drawn(&fig, panel)
}

// WHY: a custom sample explains an encoding by a line or by a marker. A marker on the sample of a line, or a line
// through the sample of a marker, would explain something that the figure does not draw.
#[test]
fn a_custom_line_sample_has_no_marker_and_a_custom_marker_sample_has_no_line() {
    let line = sample(LegendSample::line(RED));
    assert_eq!(line.markers.len(), 0, "{line:?}");
    assert_eq!(line.strokes.len(), 1, "{line:?}");
    assert_eq!(rgb8(line.strokes[0].1.colour), [255, 0, 0]);

    for shape in [Marker::Square, Marker::VLine] {
        let marker = sample(LegendSample::marker(shape, RED));
        assert_eq!(marker.strokes.len(), 0, "{shape:?}: {marker:?}");
        assert_eq!(marker.markers.len(), 1, "{shape:?}: {marker:?}");
        let instances = &marker.markers[0].instances;
        assert_eq!(instances.len(), 1, "{shape:?}");
        assert_eq!(instances[0].edge.map(rgb8), Some([255, 0, 0]), "{shape:?}");
        // A tick is an open shape, which has no interior to fill.
        let face = (shape == Marker::Square).then_some([255, 0, 0]);
        assert_eq!(instances[0].face.map(rgb8), face, "{shape:?}");
    }
}

// WHY: a line sample gains a marker when its author gives it one, and then draws both.
#[test]
fn a_custom_line_sample_given_a_marker_draws_both() {
    let (LegendSample::Line { line, .. }, LegendSample::Line { marker, .. }) = (
        LegendSample::line(RED),
        LegendSample::marker(Marker::Circle, RED),
    ) else {
        panic!("both helpers make line samples");
    };
    let both = sample(LegendSample::Line { line, marker });
    assert_eq!(both.strokes.len(), 1, "{both:?}");
    assert_eq!(both.markers.len(), 1, "{both:?}");
}
