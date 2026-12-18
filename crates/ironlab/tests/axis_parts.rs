//! The parts of an axis in the facade: the setters that show and hide the line, the tick marks, the tick labels and
//! the grid lines of each axis, and what the tick label setters do to labels that are hidden.

mod common;

use common::axes;
use ironlab::prelude::*;
use ironlab::{TickLabelText, TickLabels, Ticks};

/// Explicit labels with the given names.
fn custom(names: &[&str]) -> TickLabelText {
    TickLabelText::Custom {
        labels: names.iter().map(|name| Text::new(*name)).collect(),
    }
}

// WHY: the line and the tick marks of an axis are parts of the figure model, and a part that the facade could not
// reach could be hidden only by editing the figure by hand. Each setter must reach its own part of its own axis and
// nothing else.
#[test]
fn line_and_tick_mark_setters_reach_their_own_part_of_their_own_axis() {
    let mut fig = Figure::new();
    let id = fig
        .axes(0, 0)
        .xaxis_line_visible(false)
        .ytick_marks_visible(false)
        .id();
    let a = axes(&fig, id);
    assert!(!a.x.line.visible && a.y.line.visible && a.z.line.visible);
    assert!(a.x.tick_marks.visible && !a.y.tick_marks.visible && a.z.tick_marks.visible);
    assert!(a.x.visible && a.y.visible, "the axes themselves stay");
    assert!(a.x.tick_labels.visible && a.y.tick_labels.visible);

    let id = fig
        .axes(0, 0)
        .xaxis_line_visible(true)
        .yaxis_line_visible(false)
        .zaxis_line_visible(false)
        .xtick_marks_visible(false)
        .ytick_marks_visible(true)
        .ztick_marks_visible(false)
        .id();
    let a = axes(&fig, id);
    assert!(a.x.line.visible && !a.y.line.visible && !a.z.line.visible);
    assert!(!a.x.tick_marks.visible && a.y.tick_marks.visible && !a.z.tick_marks.visible);
    assert!(fig.validate().is_valid(), "{:?}", fig.validate());
}

// WHY: hiding tick labels is a statement about drawing, not about what the labels say, so the names given to an axis
// must survive being hidden; a later change that shows them again, in code or in the viewer, then finds them.
#[test]
fn hiding_tick_labels_keeps_their_texts_and_their_angle() {
    let mut fig = Figure::new();
    let id = fig
        .axes(0, 0)
        .xticks([0.0, 1.0])
        .xtick_labels(["inlet", "outlet"])
        .xtick_label_angle(30.0)
        .xtick_labels_hidden()
        .id();
    assert_eq!(
        axes(&fig, id).x.tick_labels,
        TickLabels {
            visible: false,
            text: custom(&["inlet", "outlet"]),
            angle_deg: 30.0
        }
    );
    assert!(fig.validate().is_valid(), "{:?}", fig.validate());
}

// WHY: naming the ticks of an axis is a request to see the names, as it was when hidden labels were replaced by the
// names; labels given after the axis was hidden must therefore be drawn, on a plain axis and on a categorical one.
#[test]
fn giving_tick_labels_shows_them() {
    let mut fig = Figure::new();
    let id = fig
        .axes(0, 0)
        .xtick_labels_hidden()
        .ytick_labels_hidden()
        .xticks([0.0, 1.0])
        .xtick_labels(["inlet", "outlet"])
        .ycategories(["first", "second"])
        .id();
    let a = axes(&fig, id);
    assert!(a.x.tick_labels.visible && a.y.tick_labels.visible);
    assert_eq!(a.x.tick_labels.text, custom(&["inlet", "outlet"]));
    assert_eq!(a.y.tick_labels.text, custom(&["first", "second"]));
    assert_eq!(a.y.ticks, Ticks::Values(vec![0.0, 1.0]));
}

// WHY: `grid` is how every figure so far turns its grid on, so it must keep showing and hiding the grid lines of
// every axis together, now that each axis holds them as a part.
#[test]
fn grid_shows_and_hides_the_grid_lines_of_every_axis() {
    let mut fig = Figure::new();
    let id = fig.axes(0, 0).grid(true).id();
    let a = axes(&fig, id);
    assert!(a.x.grid.visible && a.y.grid.visible && a.z.grid.visible);
    let id = fig.axes(0, 0).grid(false).id();
    let a = axes(&fig, id);
    assert!(!a.x.grid.visible && !a.y.grid.visible && !a.z.grid.visible);
}

// WHY: a colour scale holds the tick labels an axis holds, so hiding them on a scale keeps the names of its entries,
// and naming them again shows them.
#[test]
fn hiding_the_tick_labels_of_a_colour_scale_keeps_their_texts() {
    let labels = |fig: &Figure, id: NodeId| match &fig
        .ir()
        .colour_scale(id)
        .expect("the figure holds the scale")
        .kind
    {
        ironlab::ir::ColourScaleKind::Continuous(scale) => scale.tick_labels.clone(),
        other => panic!("the scale is continuous, not {other:?}"),
    };
    let mut fig = Figure::new();
    let hidden = fig
        .colour_scale()
        .limits(0.0, 1.0)
        .tick_labels([(0.0, "cold"), (1.0, "hot")])
        .tick_labels_hidden()
        .id();
    assert_eq!(
        labels(&fig, hidden),
        TickLabels {
            visible: false,
            text: custom(&["cold", "hot"]),
            angle_deg: 0.0
        }
    );
    let shown = fig
        .colour_scale()
        .limits(0.0, 1.0)
        .tick_labels_hidden()
        .tick_labels([(0.0, "low"), (1.0, "high")])
        .id();
    assert_eq!(
        labels(&fig, shown),
        TickLabels {
            visible: true,
            text: custom(&["low", "high"]),
            angle_deg: 0.0
        }
    );
}
