//! Series in the facade (#19, #44): the MATLAB-flavoured entry points that remain, the
//! defaults each sets on the one `Series` artist, and the one handle that configures it.
//!
//! These tests assume that every point-plotting call (`plot`, `plot3`, `loglog`,
//! `semilogx`, `semilogy`, `scatter`, `scatter3`, `hline` and `vline`) returns one handle,
//! `SeriesMut`, exported in the prelude, and that `LineMut` and `ScatterMut` are gone. The
//! handle keeps the setters of both old handles that still have a meaning (`label`,
//! `colour`, `line_width`, `dash`, `marker`, `marker_size`, `marker_face`, `marker_edge`,
//! `filled`, `x_coords`, `y_coords`, `clip`, and the getters `id`, `x_data`, `y_data` and
//! `z_data`), and adds:
//!
//! - `colour_data(values)`, which stores the values (n per point, or n − 1 per segment),
//!   names the default colour scale of the axes when the series names none, creating it if
//!   the axes has none, and sets the line colour to `Colourmapped`, so that the line, and the
//!   automatic marker colours that follow it, are coloured by the data;
//! - `size_data(values)`, which stores one marker diameter in points per point;
//! - `colour_scale(id)`, which names another scale, as on every other colour-mapped handle.
//!
//! Replacing size or colour data releases the array it replaced when nothing else uses it.
//! `colour` sets the line colour, which is the colour of the series: automatic marker
//! colours follow it, as they followed a line's colour before. Unlike the old scatter's
//! `colour`, it does not release colour data, so that a series can have a fixed line with
//! colour-mapped markers. Granular setters remain; there is no whole-style setter such as
//! `line(LineStyle)`.

mod common;

use common::{data, is_3d, parent, series};
use ironlab::ir::{
    self, ColourSpec, DashStyle, Label, LineStyle, MarkerShape, MarkerStyle, NdArray,
};
use ironlab::prelude::*;
use ironlab::{IssueKind, SeriesMut};

/// The series an entry point would make from its defaults alone, with the data and
/// identifier of `actual`, so that two series can be compared on their style.
fn restyled(actual: &ir::Series, line: LineStyle, marker: MarkerStyle) -> ir::Series {
    ir::Series {
        id: actual.id,
        x: actual.x,
        y: actual.y,
        z: actual.z,
        line,
        marker,
        ..ir::Series::default()
    }
}

/// The style that `plot` sets: a default line, and hidden default markers whose edge is as wide as the line.
fn plot_style() -> (LineStyle, MarkerStyle) {
    let line = LineStyle::default();
    (
        line,
        MarkerStyle {
            edge: LineStyle {
                width_pt: line.width_pt,
                ..MarkerStyle::default().edge
            },
            ..MarkerStyle::default()
        },
    )
}

/// The style that `scatter` sets: circles without a line.
fn scatter_style() -> (LineStyle, MarkerStyle) {
    (
        LineStyle {
            visible: false,
            ..LineStyle::default()
        },
        MarkerStyle {
            visible: true,
            shape: MarkerShape::Circle,
            ..MarkerStyle::default()
        },
    )
}

// PROMISE: every plot-family entry point remains and makes a series with the defaults of `plot` (a solid automatic line without markers, data or scale), so existing code draws what it drew.
#[test]
fn the_plot_family_makes_series_with_the_defaults_of_plot() {
    let mut fig = Figure::new();
    let mut ids = Vec::new();
    {
        let mut ax = fig.axes(0, 0);
        ids.push(("plot", ax.plot([1.0, 2.0], [3.0, 4.0]).id()));
        ids.push(("loglog", ax.loglog([1.0, 2.0], [3.0, 4.0]).id()));
        ids.push(("semilogx", ax.semilogx([1.0, 2.0], [3.0, 4.0]).id()));
        ids.push(("semilogy", ax.semilogy([1.0, 2.0], [3.0, 4.0]).id()));
    }
    let deep = fig
        .axes(0, 0)
        .plot3([1.0, 2.0], [3.0, 4.0], [5.0, 6.0])
        .id();
    ids.push(("plot3", deep));
    for (name, id) in ids {
        let s = series(&fig, id);
        let (line, marker) = plot_style();
        assert_eq!(*s, restyled(s, line, marker), "{name}");
        assert_eq!(data(&fig, s.x), &NdArray::vector(vec![1.0, 2.0]), "{name}");
        assert_eq!(data(&fig, s.y), &NdArray::vector(vec![3.0, 4.0]), "{name}");
    }
    let s = series(&fig, deep);
    assert_eq!(
        data(&fig, s.z.expect("plot3 stores z")),
        &NdArray::vector(vec![5.0, 6.0])
    );
    assert!(is_3d(parent(&fig, deep)));
    assert!(fig.validate().is_valid());
}

// PROMISE: `scatter` and `scatter3` remain and make a series of unfilled automatic circles without a line, which is MATLAB's scatter.
#[test]
fn the_scatter_family_makes_series_of_circles_without_a_line() {
    let mut fig = Figure::new();
    let flat = fig.axes(0, 0).scatter([1.0, 2.0], [3.0, 4.0]).id();
    let deep = fig
        .axes(0, 0)
        .scatter3([1.0, 2.0], [3.0, 4.0], [5.0, 6.0])
        .id();
    let (line, marker) = scatter_style();
    for (name, id) in [("scatter", flat), ("scatter3", deep)] {
        let s = series(&fig, id);
        assert_eq!(*s, restyled(s, line, marker), "{name}");
        assert_eq!(s.marker.face.shown_colour(), None, "{name}: unfilled");
        assert_eq!(
            s.marker.edge.shown_colour(),
            Some(ColourSpec::Auto),
            "{name}: automatic edge"
        );
        assert_eq!(s.line.colour, ColourSpec::Auto, "{name}: automatic colour");
    }
    assert!(is_3d(parent(&fig, deep)));
    assert!(fig.validate().is_valid());
}

// PROMISE: plot and scatter differ only in their defaults, so a scatter joined by a line and a plot given the same markers are the same series, and a user can move continuously between the two.
#[test]
fn a_scatter_joined_by_a_line_is_the_same_series_as_a_plot_with_markers() {
    let mut fig = Figure::new();
    let mut ax = fig.axes(0, 0);
    let joined = ax.scatter([0.0, 1.0], [1.0, 0.0]).dash(Dash::Solid).id();
    let marked = ax.plot([0.0, 1.0], [1.0, 0.0]).marker(Marker::Circle).id();
    let (a, b) = (series(&fig, joined), series(&fig, marked));
    assert_eq!(a.line, b.line);
    assert_eq!(a.marker, b.marker);
    assert_eq!((a.size_pt, a.colour), (b.size_pt, b.colour));
}

// PROMISE: each setter of the one handle writes its own field of the series, so that the merged handle cannot silently write the wrong field (for example the marker face writing the edge).
#[test]
fn the_setters_of_a_series_map_to_its_fields() {
    let red = Colour::rgb(0.8, 0.1, 0.1);
    let blue = Colour::rgb(0.0, 0.2, 0.9);
    let mut fig = Figure::new();
    let (id, x_data, y_data) = {
        let mut ax = fig.axes(0, 0);
        let mut handle: SeriesMut<'_> = ax.plot([0.0, 1.0], [0.0, 1.0]);
        handle
            .label("measured")
            .colour(red)
            .line_width(1.75)
            .dash(Dash::Dashed)
            .marker(Marker::TriangleUp)
            .marker_size(6.5)
            .marker_face(Colour::WHITE)
            .marker_edge(blue)
            .x_coords(Coords::AxesFraction)
            .clip(false);
        assert_eq!(handle.z_data(), None);
        (handle.id(), handle.x_data(), handle.y_data())
    };
    let s = series(&fig, id);
    assert_eq!((s.x, s.y), (x_data, y_data));
    assert_eq!(s.label, Some(Label::new("measured")));
    assert_eq!(s.line.colour, ColourSpec::Rgba { colour: red });
    assert_eq!(s.line.width_pt, 1.75);
    assert_eq!(s.line.dash, DashStyle::Dashed);
    assert_eq!(s.marker.shape, MarkerShape::TriangleUp);
    assert_eq!(s.marker.size_pt, 6.5);
    assert_eq!(
        s.marker.face.shown_colour(),
        Some(ColourSpec::Rgba {
            colour: Colour::WHITE
        })
    );
    assert_eq!(
        s.marker.edge.shown_colour(),
        Some(ColourSpec::Rgba { colour: blue })
    );
    assert_eq!(s.x_coords, Coords::AxesFraction);
    assert_eq!(s.y_coords, Coords::Data);
    assert!(!s.clip);

    let filled = fig.axes(0, 0).scatter([0.0], [0.0]).filled().id();
    assert_eq!(
        series(&fig, filled).marker.face.shown_colour(),
        Some(ColourSpec::Auto)
    );
}

// PROMISE: colour data is the one way to colour a series by a third quantity: it stores the values, names the default scale of the axes, and colours the line and the markers that follow it, giving a valid figure with no further call.
#[test]
fn colour_data_stores_the_values_names_the_default_scale_and_colours_the_series() {
    let mut fig = Figure::new();
    let id = fig
        .axes(0, 0)
        .scatter([0.0, 1.0, 2.0], [0.0, 1.0, 2.0])
        .colour_data([-1.0, 0.0, 1.0])
        .id();
    let default = fig.axes(0, 0).colour_scale().id();
    let s = series(&fig, id);
    let colours = s.colour.expect("the series has colour data");
    assert_eq!(data(&fig, colours), &NdArray::vector(vec![-1.0, 0.0, 1.0]));
    assert_eq!(s.colour_scale, Some(default));
    assert_eq!(s.line.colour, ColourSpec::Colourmapped);
    assert_eq!(
        s.marker.edge.shown_colour(),
        Some(ColourSpec::Auto),
        "the edge follows the colour of the series"
    );
    assert!(fig.validate().is_valid(), "{:?}", fig.validate());
}

// PROMISE: size data gives each marker its own diameter and leaves the marker size alone, because the marker size remains the size of the legend key.
#[test]
fn size_data_stores_one_diameter_per_point_and_keeps_the_marker_size() {
    let mut fig = Figure::new();
    let id = fig
        .axes(0, 0)
        .scatter([0.0, 1.0, 2.0], [0.0, 1.0, 2.0])
        .marker_size(5.0)
        .size_data([2.0, 4.0, 8.0])
        .id();
    let s = series(&fig, id);
    let sizes = s.size_pt.expect("the series has size data");
    assert_eq!(data(&fig, sizes), &NdArray::vector(vec![2.0, 4.0, 8.0]));
    assert_eq!(s.marker.size_pt, 5.0);
    assert!(fig.validate().is_valid());
}

// PROMISE: a fixed colour set after colour data colours the line and keeps the colour data and its scale, so that a series can have a fixed line with colour-mapped markers; only `colour_data` gives or replaces the values.
#[test]
fn a_fixed_colour_set_after_colour_data_keeps_the_colour_data() {
    let mut fig = Figure::new();
    let id = fig
        .axes(0, 0)
        .plot([0.0, 1.0, 2.0], [0.0, 1.0, 0.0])
        .marker(Marker::Circle)
        .colour_data([0.0, 1.0, 2.0])
        .colour(Colour::BLACK)
        .marker_face(ColourSpec::Colourmapped)
        .id();
    let default = fig.axes(0, 0).colour_scale().id();
    let s = series(&fig, id);
    assert_eq!(
        s.line.colour,
        ColourSpec::Rgba {
            colour: Colour::BLACK
        }
    );
    assert_eq!(s.marker.face.shown_colour(), Some(ColourSpec::Colourmapped));
    let colours = s.colour.expect("the colour data is kept");
    assert_eq!(data(&fig, colours), &NdArray::vector(vec![0.0, 1.0, 2.0]));
    assert_eq!(s.colour_scale, Some(default), "the scale is kept");
    assert_eq!(
        fig.ir().colour_scales.len(),
        1,
        "no second scale is created"
    );
    assert!(fig.validate().is_valid(), "{:?}", fig.validate());
}

// PROMISE: replacing size or colour data leaves no orphaned array behind, so the figure carries no unused data and no warning about it.
#[test]
fn replacing_size_or_colour_data_releases_the_array_it_replaced() {
    let mut fig = Figure::new();
    let id = fig
        .axes(0, 0)
        .scatter([0.0, 1.0], [0.0, 1.0])
        .colour_data([0.0, 1.0])
        .colour_data([5.0, 6.0])
        .size_data([1.0, 2.0])
        .size_data([3.0, 4.0])
        .id();
    let s = series(&fig, id);
    assert_eq!(
        data(&fig, s.colour.unwrap()),
        &NdArray::vector(vec![5.0, 6.0])
    );
    assert_eq!(
        data(&fig, s.size_pt.unwrap()),
        &NdArray::vector(vec![3.0, 4.0])
    );
    assert_eq!(
        fig.ir().data.len(),
        4,
        "x, y, and the last colour and size data"
    );
    assert!(
        fig.validate()
            .warnings
            .iter()
            .all(|w| w.kind != IssueKind::UnusedData)
    );
}

// PROMISE: colour data given by identifier is shared with the series that holds it, as every other data argument is, so a series coloured by another's y values does not copy them.
#[test]
fn colour_data_given_by_identifier_shares_the_array() {
    let mut fig = Figure::new();
    let shared = fig
        .axes(0, 0)
        .plot([0.0, 1.0, 2.0], [3.0, 1.0, 2.0])
        .y_data();
    let id = fig
        .axes(0, 0)
        .scatter([0.0, 1.0, 2.0], [0.0, 0.0, 0.0])
        .colour_data(shared)
        .id();
    assert_eq!(series(&fig, id).colour, Some(shared));
    assert_eq!(
        fig.ir().data.len(),
        4,
        "x and y of each series, nothing more"
    );
}

// PROMISE: a series names any scale by `colour_scale`, in place of the default its colour data named, and a default the call created is deleted when nothing else names it.
#[test]
fn a_series_names_another_scale_in_place_of_the_default() {
    let mut fig = Figure::new();
    let chosen = fig.indexed_scale([Colour::BLACK, Colour::WHITE]).id();
    let id = fig
        .axes(0, 0)
        .scatter([0.0, 1.0], [0.0, 1.0])
        .colour_data([0.0, 1.0])
        .colour_scale(chosen)
        .id();
    assert_eq!(series(&fig, id).colour_scale, Some(chosen));
    assert_eq!(
        fig.ir().colour_scales.len(),
        1,
        "the default the colour data created is deleted"
    );
    assert!(fig.validate().is_valid());
}

// PROMISE: reference lines remain series spanning the plot area in axes-fraction coordinates, in a fixed dark grey that takes no colour from the axes colour order.
#[test]
fn reference_lines_are_series_in_axes_fraction_coordinates_with_a_fixed_colour() {
    let mut fig = Figure::new();
    let mut ax = fig.axes(0, 0);
    let h = ax.hline(2.0).id();
    let v = ax.vline(3.0).id();
    for (name, id, fraction) in [("hline", h, (true, false)), ("vline", v, (false, true))] {
        let s = series(&fig, id);
        assert_eq!(
            (
                s.x_coords == Coords::AxesFraction,
                s.y_coords == Coords::AxesFraction
            ),
            fraction,
            "{name}"
        );
        assert!(
            matches!(s.line.colour, ColourSpec::Rgba { .. }),
            "{name}: a fixed colour"
        );
        assert_eq!(s.line.dash, DashStyle::Solid, "{name}");
        assert!(!s.marker.visible, "{name}");
        assert_eq!(s.colour, None, "{name}");
    }
    assert!(fig.validate().is_valid());
}

// PROMISE: a figure of series saved and reloaded, or wrapped with `from_ir`, is the same figure, and keeps adding colour-mapped series to the same default scale.
#[test]
fn series_survive_from_ir_and_a_round_trip_through_both_formats() {
    let mut fig = Figure::new();
    {
        let mut ax = fig.axes(0, 0);
        ax.plot([0.0, 1.0, 2.0], [0.0, 1.0, 0.0])
            .marker(Marker::Square)
            .colour_data([0.0, 0.5])
            .label("per segment");
        ax.scatter([0.0, 1.0, 2.0], [1.0, 0.0, 1.0])
            .size_data([3.0, 6.0, 9.0])
            .colour_data([2.0, 1.0, 0.0])
            .filled();
    }
    let scale = fig.axes(0, 0).colour_scale().id();
    let saved = fig.into_ir();
    assert!(saved.validate().is_valid(), "{:?}", saved.validate());
    for (name, restored) in [
        ("from_ir", saved.clone()),
        ("JSON", ir::Figure::from_json(&saved.to_json()).unwrap()),
        (
            "protobuf",
            ir::Figure::from_protobuf(&saved.to_protobuf()).unwrap(),
        ),
    ] {
        assert_eq!(restored, saved, "{name}");
        let mut wrapped = Figure::from_ir(restored);
        let later = wrapped
            .axes(0, 0)
            .scatter([0.0], [0.0])
            .colour_data([1.0])
            .id();
        assert_eq!(series(&wrapped, later).colour_scale, Some(scale), "{name}");
        assert_eq!(wrapped.ir().colour_scales.len(), 1, "{name}");
    }
}

// ---------------------------------------------------------------------------------
// The markers and their parts
// ---------------------------------------------------------------------------------

/// The width of the marker edges of a series, in points.
fn edge_width_pt(fig: &Figure, id: NodeId) -> f64 {
    series(fig, id).marker.edge.width_pt
}

// PROMISE: the edges of the markers of a series are as wide as its line, held between half a point and one and a half, while the line is drawn, and half a point wide while it is hidden. The figure holds that width, because the compiler draws the width it is given, so every call that changes the width or the visibility of the line must leave the edge following it, in whatever order the calls are made and whether or not the markers are shown yet.
#[test]
fn marker_edges_follow_the_line_width_and_visibility_in_whatever_order_they_are_set() {
    for (width_pt, followed) in [(0.25, 0.5), (1.0, 1.0), (3.0, 1.5)] {
        type Build = fn(&mut SeriesMut<'_>, f64);
        let drawn: [(&str, Build); 5] = [
            ("the width alone", |s, w| {
                s.line_width(w);
            }),
            ("the width and then the markers", |s, w| {
                s.line_width(w).marker(Marker::Circle);
            }),
            ("the markers and then the width", |s, w| {
                s.marker(Marker::Circle).line_width(w);
            }),
            ("the width and then a dash pattern", |s, w| {
                s.line_width(w).dash(Dash::Dashed);
            }),
            ("a line hidden, widened and shown again", |s, w| {
                s.dash(None).line_width(w).dash(Dash::Solid);
            }),
        ];
        let hidden: [(&str, Build); 3] = [
            ("the width and then a hidden line", |s, w| {
                s.line_width(w).dash(None);
            }),
            ("a hidden line and then the width", |s, w| {
                s.dash(None).line_width(w);
            }),
            ("the width and then a colour of none", |s, w| {
                s.line_width(w).colour(None);
            }),
        ];
        for (expected, cases) in [(followed, &drawn[..]), (0.5, &hidden[..])] {
            for (what, build) in cases {
                let mut fig = Figure::new();
                let id = {
                    let mut ax = fig.axes(0, 0);
                    let mut handle = ax.plot([0.0, 1.0], [0.0, 1.0]);
                    build(&mut handle, width_pt);
                    handle.id()
                };
                assert_eq!(
                    edge_width_pt(&fig, id),
                    expected,
                    "a line {width_pt} pt wide, {what}"
                );
            }
        }

        // A scatter has no line to follow until it is given one.
        let mut fig = Figure::new();
        let mut ax = fig.axes(0, 0);
        let alone = ax.scatter([0.0, 1.0], [0.0, 1.0]).line_width(width_pt).id();
        let joined = ax
            .scatter([0.0, 1.0], [0.0, 1.0])
            .line_width(width_pt)
            .dash(Dash::Solid)
            .id();
        let widened = ax
            .scatter([0.0, 1.0], [0.0, 1.0])
            .dash(Dash::Solid)
            .line_width(width_pt)
            .id();
        assert_eq!(
            edge_width_pt(&fig, alone),
            0.5,
            "a scatter of width {width_pt}"
        );
        for (what, id) in [("joined after", joined), ("joined before", widened)] {
            assert_eq!(
                edge_width_pt(&fig, id),
                followed,
                "a scatter {what} its width of {width_pt} pt is set"
            );
        }
    }
}

// PROMISE: every entry point that makes a series leaves the edges of its markers following its line, so that markers shown later, from the program or in the property editor, are drawn as they always were: three quarters of a point for the default line, and half a point for a scatter.
#[test]
fn every_entry_point_makes_marker_edges_that_follow_its_line() {
    let mut fig = Figure::new();
    let mut made = Vec::new();
    {
        let mut ax = fig.axes(0, 0);
        made.push(("plot", ax.plot([1.0, 2.0], [3.0, 4.0]).id(), 0.75));
        made.push(("loglog", ax.loglog([1.0, 2.0], [3.0, 4.0]).id(), 0.75));
        made.push(("semilogx", ax.semilogx([1.0, 2.0], [3.0, 4.0]).id(), 0.75));
        made.push(("semilogy", ax.semilogy([1.0, 2.0], [3.0, 4.0]).id(), 0.75));
        made.push(("scatter", ax.scatter([1.0, 2.0], [3.0, 4.0]).id(), 0.5));
    }
    {
        let mut ax = fig.axes(0, 1);
        made.push((
            "plot3",
            ax.plot3([1.0, 2.0], [3.0, 4.0], [5.0, 6.0]).id(),
            0.75,
        ));
        made.push((
            "scatter3",
            ax.scatter3([1.0, 2.0], [3.0, 4.0], [5.0, 6.0]).id(),
            0.5,
        ));
    }
    {
        let mut ax = fig.axes(1, 0);
        made.push(("polarplot", ax.polarplot([0.0, 1.0], [1.0, 2.0]).id(), 0.75));
        made.push((
            "polarscatter",
            ax.polarscatter([0.0, 1.0], [1.0, 2.0]).id(),
            0.5,
        ));
    }
    for (name, id, _) in &made {
        let s = series(&fig, *id);
        let followed = if s.draws_line() {
            s.line.width_pt.clamp(0.5, 1.5)
        } else {
            0.5
        };
        assert_eq!(s.marker.edge.width_pt, followed, "{name}");
    }
    for (name, id, expected) in made {
        assert_eq!(edge_width_pt(&fig, id), expected, "{name}");
    }

    // A reference line is as wide as the facade draws it, and its markers follow that width.
    let mut fig = Figure::new();
    let mut ax = fig.axes(0, 0);
    let h = ax.hline(2.0).id();
    let v = ax.vline(3.0).id();
    for (name, id) in [("hline", h), ("vline", v)] {
        let s = series(&fig, id);
        assert_eq!(
            s.marker.edge.width_pt,
            s.line.width_pt.clamp(0.5, 1.5),
            "{name}"
        );
    }
}

// PROMISE: the markers, their face and their edge are shown and hidden separately, and hiding one keeps its style: `marker(None)` keeps the shape, `marker_face(None)` and `marker_edge(None)` keep the colour, a colour shows the part it is given to, and `filled()` shows the face in the colour of the series.
#[test]
fn the_markers_and_their_face_and_edge_are_shown_and_hidden_and_keep_their_style() {
    let red = Colour::rgb(1.0, 0.0, 0.0);
    let fixed = ColourSpec::Rgba { colour: red };
    let mut fig = Figure::new();

    let id = fig
        .axes(0, 0)
        .plot([0.0, 1.0], [0.0, 1.0])
        .marker(Marker::Square)
        .marker_size(6.0)
        .id();
    let shown = series(&fig, id).marker;
    assert!(shown.visible && shown.shape == MarkerShape::Square);
    assert_eq!(shown.face.shown_colour(), None, "the face starts hidden");
    assert_eq!(shown.edge.shown_colour(), Some(ColourSpec::Auto));

    let mut ax = fig.axes(0, 0);
    let hidden = ax
        .plot([0.0, 1.0], [0.0, 1.0])
        .marker(Marker::Square)
        .marker_size(6.0)
        .marker_face(red)
        .marker_edge(red)
        .marker(None)
        .id();
    let parts = ax
        .plot([0.0, 1.0], [0.0, 1.0])
        .marker(Marker::Diamond)
        .marker_face(red)
        .marker_edge(red)
        .marker_face(None)
        .marker_edge(None)
        .id();
    let filled = ax
        .plot([0.0, 1.0], [0.0, 1.0])
        .marker(Marker::Circle)
        .filled()
        .id();
    let refilled = ax
        .plot([0.0, 1.0], [0.0, 1.0])
        .marker(Marker::Circle)
        .marker_face(red)
        .marker_face(None)
        .marker_face(red)
        .id();

    let s = series(&fig, hidden).marker;
    assert!(!s.visible, "`marker(None)` hides the markers");
    assert_eq!(
        (
            s.shape,
            s.size_pt,
            s.face.shown_colour(),
            s.edge.shown_colour()
        ),
        (MarkerShape::Square, 6.0, Some(fixed), Some(fixed)),
        "hidden markers keep their shape, size, face and edge"
    );

    let s = series(&fig, parts).marker;
    assert!(s.visible, "hiding the parts leaves the markers shown");
    assert_eq!(
        (s.face.visible, s.face.colour, s.edge.visible, s.edge.colour),
        (false, fixed, false, fixed),
        "a hidden face and a hidden edge keep their colours"
    );

    let s = series(&fig, filled).marker;
    assert_eq!(s.face.shown_colour(), Some(ColourSpec::Auto), "`filled()`");
    assert_eq!(
        series(&fig, refilled).marker.face.shown_colour(),
        Some(fixed),
        "a colour shows a hidden face"
    );
    assert!(fig.validate().is_valid(), "{:?}", fig.validate());
}

// PROMISE: `colour(None)` leaves a series nothing that takes the colour of the series: it hides the line and those of the marker's face and edge whose colour is automatic, and keeps a face or an edge that has a colour of its own.
#[test]
fn a_colour_of_none_hides_the_line_and_the_marker_parts_that_follow_it() {
    let red = Colour::rgb(1.0, 0.0, 0.0);
    let mut fig = Figure::new();
    let mut ax = fig.axes(0, 0);
    let following = ax
        .plot([0.0, 1.0], [0.0, 1.0])
        .marker(Marker::Circle)
        .filled()
        .colour(None)
        .id();
    let own = ax
        .plot([0.0, 1.0], [0.0, 1.0])
        .marker(Marker::Circle)
        .marker_face(red)
        .marker_edge(red)
        .colour(None)
        .id();

    let s = series(&fig, following);
    assert!(!s.draws_line(), "the line is hidden");
    assert!(s.marker.visible, "the markers themselves stay shown");
    assert_eq!(
        (s.marker.face.shown_colour(), s.marker.edge.shown_colour()),
        (None, None),
        "an automatic face and edge are hidden"
    );
    assert_eq!(
        (s.line.colour, s.marker.face.colour, s.marker.edge.colour),
        (ColourSpec::Auto, ColourSpec::Auto, ColourSpec::Auto),
        "the hidden parts keep their colours"
    );

    let s = series(&fig, own);
    assert!(!s.draws_line());
    let fixed = Some(ColourSpec::Rgba { colour: red });
    assert_eq!(
        (s.marker.face.shown_colour(), s.marker.edge.shown_colour()),
        (fixed, fixed),
        "a face and an edge of a fixed colour stay shown"
    );
}
