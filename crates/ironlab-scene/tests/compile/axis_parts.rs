//! The parts of an axis: its line, tick marks, tick labels and grid lines. Each has its own `visible`, which hides
//! that part and nothing else, in two-dimensional and three-dimensional axes; hidden tick labels reserve no space and
//! keep their text.

use ironlab_ir::{
    AxisSide, Limits, NodeId, PolarView, Projection, SphericalView, Text, TickLabelText, Ticks,
    View3d,
};
use ironlab_scene::Scene;
use ironlab_scene::display::{Point, Rect};

use crate::axis_display::{
    decorated_2d, fs, horizontal_spines, length, math_runs, segments, vertical_spines,
    x_grid_lines, x_tick_marks, y_grid_lines, y_tick_marks,
};
use crate::common::{Fx, cell, compile_figure};
use crate::probe::{
    assert_close, axes_hit, glyph_runs, leaves, runs_with_text, x_tick_labels, y_tick_labels,
};

/// Every run of text of a scene with its bounding box, in drawing order.
fn texts(scene: &Scene) -> Vec<(String, Option<Rect>)> {
    glyph_runs(&leaves(scene))
        .into_iter()
        .map(|(leaf, glyphs)| (glyphs.text.clone(), leaf.bbox()))
        .collect()
}

/// Compiles [`decorated_2d`] as it is and after `edit` changes its axes, and returns both scenes with the axes.
fn shown_and_edited(
    box_: bool,
    edit: impl FnOnce(&mut ironlab_ir::Axes),
) -> (Scene, Scene, NodeId) {
    let (mut fx, ax) = decorated_2d(box_);
    let shown = compile_figure(&fx.fig.clone());
    edit(fx.ax(ax));
    (shown, compile_figure(&fx.build()), ax)
}

// ---------------------------------------------------------------------------------------------------------------------
// Two-dimensional axes
// ---------------------------------------------------------------------------------------------------------------------

// Why: an author removes the line of an axis to open the plot on that side while keeping its scale readable, so
// hiding the line must remove the edges of the plot box along that axis (one with the box off, both with it on) and
// nothing else: the tick marks, tick labels, label and grid of the axis, the other axis and the plot area stay.
#[test]
fn a_hidden_axis_line_removes_only_the_box_edges_along_that_axis() {
    for box_ in [false, true] {
        let (shown, hidden, ax) = shown_and_edited(box_, |axes| axes.x.line.visible = false);
        let (sp, hp) = (
            axes_hit(&shown, ax).plot_rect,
            axes_hit(&hidden, ax).plot_rect,
        );
        assert_eq!(hp, sp, "box {box_}: the plot area keeps its place");
        assert_eq!(horizontal_spines(&shown, ax, sp, sp.bottom()), 1);
        assert_eq!(horizontal_spines(&shown, ax, sp, sp.y), usize::from(box_));

        assert_eq!(
            horizontal_spines(&hidden, ax, hp, hp.bottom()),
            0,
            "box {box_}"
        );
        assert_eq!(horizontal_spines(&hidden, ax, hp, hp.y), 0, "box {box_}");
        assert_eq!(vertical_spines(&hidden, ax, hp, hp.x), 1, "box {box_}");
        assert_eq!(
            vertical_spines(&hidden, ax, hp, hp.right()),
            usize::from(box_),
            "box {box_}"
        );
        assert!(x_tick_marks(&shown, ax, sp) >= 3);
        assert_eq!(
            x_tick_marks(&hidden, ax, hp),
            x_tick_marks(&shown, ax, sp),
            "box {box_}: x tick marks"
        );
        assert_eq!(
            y_tick_marks(&hidden, ax, hp),
            y_tick_marks(&shown, ax, sp),
            "box {box_}: y tick marks"
        );
        assert_eq!(x_grid_lines(&hidden, ax, hp), 3, "box {box_}");
        assert_eq!(y_grid_lines(&hidden, ax, hp), 3, "box {box_}");
        assert_eq!(texts(&hidden), texts(&shown), "box {box_}: every text");
    }
}

// Why: the line of the y axis is the same part along the other dimension, and hiding the lines of both axes must
// leave no edge of the box at all, whatever the box says, because the box governs how many edges a line has and
// not whether a hidden line is drawn.
#[test]
fn hiding_the_lines_of_both_axes_leaves_no_edge_of_the_box() {
    for box_ in [false, true] {
        let (shown, hidden, ax) = shown_and_edited(box_, |axes| {
            axes.x.line.visible = false;
            axes.y.line.visible = false;
        });
        let plot = axes_hit(&hidden, ax).plot_rect;
        for edge in [plot.y, plot.bottom()] {
            assert_eq!(horizontal_spines(&hidden, ax, plot, edge), 0, "box {box_}");
        }
        for edge in [plot.x, plot.right()] {
            assert_eq!(vertical_spines(&hidden, ax, plot, edge), 0, "box {box_}");
        }
        assert_eq!(
            x_tick_marks(&hidden, ax, plot) + y_tick_marks(&hidden, ax, plot),
            x_tick_marks(&shown, ax, plot) + y_tick_marks(&shown, ax, plot),
            "box {box_}: the tick marks stay"
        );
    }
}

// Why: an axis through the middle of the plot draws its line across the plot area, and with the box on the frame
// repeats it on both edges; all three are the line of that axis, so hiding it removes all three and leaves the
// edges of the other axis.
#[test]
fn a_hidden_line_of_an_axis_through_the_middle_removes_the_line_across_the_plot() {
    for box_ in [false, true] {
        let (shown, hidden, ax) = shown_and_edited(box_, |axes| {
            axes.x.side = AxisSide::Centre;
            axes.x.line.visible = false;
        });
        let _ = shown;
        let plot = axes_hit(&hidden, ax).plot_rect;
        let middle = plot.y + plot.height / 2.0;
        // The y grid line at 0 lies on the middle too, and is strictly inside the plot area, so the line of the
        // axis is told from it by reaching the edges of the plot area.
        let across = segments(&hidden, ax)
            .into_iter()
            .filter(|(a, b)| {
                (a.y - middle).abs() < 1e-6
                    && (b.y - middle).abs() < 1e-6
                    && (length((*a, *b)) - plot.width).abs() < 1e-6
            })
            .count();
        assert_eq!(across, 1, "box {box_}: only the grid line at 0 remains");
        for edge in [plot.y, plot.bottom()] {
            assert_eq!(horizontal_spines(&hidden, ax, plot, edge), 0, "box {box_}");
        }
        assert_eq!(vertical_spines(&hidden, ax, plot, plot.x), 1, "box {box_}");
    }
}

// Why: tick marks are removed to declutter an axis whose labels already say where the ticks are (a categorical
// axis, a table). Hiding them must remove the marks of that axis only, on every edge that carries them, and must
// not move anything: the labels stay where they were and the plot area keeps its size.
#[test]
fn hidden_tick_marks_remove_only_the_marks_of_that_axis_and_move_nothing() {
    for box_ in [false, true] {
        let (shown, hidden, ax) = shown_and_edited(box_, |axes| axes.x.tick_marks.visible = false);
        let (sp, hp) = (
            axes_hit(&shown, ax).plot_rect,
            axes_hit(&hidden, ax).plot_rect,
        );
        assert_eq!(hp, sp, "box {box_}");
        assert!(x_tick_marks(&shown, ax, sp) >= 3, "box {box_}");
        assert_eq!(x_tick_marks(&hidden, ax, hp), 0, "box {box_}");
        assert_eq!(
            y_tick_marks(&hidden, ax, hp),
            y_tick_marks(&shown, ax, sp),
            "box {box_}"
        );
        assert_eq!(
            horizontal_spines(&hidden, ax, hp, hp.bottom()),
            1,
            "box {box_}: the line stays"
        );
        assert_eq!(x_grid_lines(&hidden, ax, hp), 3, "box {box_}");
        assert_eq!(texts(&hidden), texts(&shown), "box {box_}: every text");
    }
}

// Why: hidden tick labels are how the inner panels of a shared grid drop their numbers. They must draw no label and
// no common exponent and give their space to the plot area, and must leave the line, the tick marks, the grid and
// the axis label, which are other parts.
#[test]
fn hidden_tick_labels_remove_only_the_labels_and_reserve_no_space() {
    let (shown, hidden, ax) = shown_and_edited(true, |axes| axes.x.tick_labels.visible = false);
    let (sp, hp) = (
        axes_hit(&shown, ax).plot_rect,
        axes_hit(&hidden, ax).plot_rect,
    );
    assert_eq!(x_tick_labels(&leaves(&shown), sp).len(), 3);
    assert!(math_runs(&shown) > 0, "the x labels carry an exponent");
    assert!(x_tick_labels(&leaves(&hidden), hp).is_empty());
    assert_eq!(math_runs(&hidden), 0, "the exponent goes with the labels");
    assert!(
        hp.bottom() > sp.bottom() + 0.5 * fs(),
        "{hp:?} grows into the row of labels of {sp:?}"
    );
    assert_close(hp.x, sp.x, 1e-6);
    assert_eq!(x_tick_marks(&hidden, ax, hp), x_tick_marks(&shown, ax, sp));
    assert_eq!(horizontal_spines(&hidden, ax, hp, hp.bottom()), 1);
    assert_eq!(x_grid_lines(&hidden, ax, hp), 3);
    assert!(!runs_with_text(&leaves(&hidden), "Chord").is_empty());
    assert_eq!(y_tick_labels(&leaves(&hidden), hp).len(), 3);
}

// Why: a hidden part keeps its content, so that showing it again restores the drawing exactly; tick labels that lost
// their texts when hidden would come back as numbers.
#[test]
fn hidden_custom_tick_labels_draw_nothing_and_return_when_shown() {
    let names = ["alpha", "beta", "gamma"];
    let (mut fx, ax) = decorated_2d(true);
    fx.ax(ax).y.tick_labels.text = TickLabelText::Custom {
        labels: names.iter().map(|n| Text::plain(*n)).collect(),
    };
    let shown = compile_figure(&fx.fig.clone());
    for name in names {
        assert_eq!(runs_with_text(&leaves(&shown), name).len(), 1, "{name}");
    }
    fx.ax(ax).y.tick_labels.visible = false;
    let hidden = compile_figure(&fx.fig.clone());
    for name in names {
        assert!(runs_with_text(&leaves(&hidden), name).is_empty(), "{name}");
    }
    let plot = axes_hit(&hidden, ax).plot_rect;
    assert!(
        y_tick_labels(&leaves(&hidden), plot).is_empty(),
        "no number stands in for a hidden name"
    );
    assert!(
        plot.x < axes_hit(&shown, ax).plot_rect.x - 0.5 * fs(),
        "the plot area takes the space of the names"
    );
    fx.ax(ax).y.tick_labels.visible = true;
    let again = compile_figure(&fx.build());
    assert_eq!(again.display_list, shown.display_list);
}

// Why: grid lines are a part like the others, so their visibility must show the lines of that axis only.
#[test]
fn grid_lines_follow_their_own_visibility() {
    let (shown, hidden, ax) = shown_and_edited(true, |axes| axes.x.grid.visible = false);
    let plot = axes_hit(&hidden, ax).plot_rect;
    assert_eq!(x_grid_lines(&shown, ax, plot), 3);
    assert_eq!(x_grid_lines(&hidden, ax, plot), 0);
    assert_eq!(y_grid_lines(&hidden, ax, plot), 3);
    assert_eq!(texts(&hidden), texts(&shown));
}

// Why: a hidden axis draws none of its parts whatever their own visibility, and showing a part of a hidden axis must
// not bring it back, or `visible` on the axis would not mean what it says.
#[test]
fn a_hidden_axis_draws_no_part_whatever_the_visibility_of_the_part() {
    let (mut fx, ax) = decorated_2d(true);
    fx.ax(ax).x.visible = false;
    let hidden = compile_figure(&fx.fig.clone());
    let axes = fx.ax(ax);
    axes.x.line.visible = false;
    axes.x.tick_marks.visible = false;
    axes.x.tick_labels.visible = false;
    let parts_hidden = compile_figure(&fx.build());
    assert_eq!(parts_hidden.display_list, hidden.display_list);
}

// ---------------------------------------------------------------------------------------------------------------------
// Three-dimensional axes
// ---------------------------------------------------------------------------------------------------------------------

/// A 3D axes with a line through it, manual limits and explicit ticks on every axis, so that the ticks are the same
/// whatever the room the labels take; `edit` adjusts the axes.
fn decorated_3d(edit: impl FnOnce(&mut ironlab_ir::Axes)) -> (Scene, NodeId) {
    let mut fx = Fx::new();
    let ax = fx.axes3d(0, 0, View3d::default());
    fx.line(ax, &[0.5, 3.5], &[0.5, 3.5], Some(&[0.5, 3.5]), |_| {});
    let axes = fx.ax(ax);
    for axis in [&mut axes.x, &mut axes.y, &mut axes.z] {
        axis.limits = Limits::Manual { min: 0.0, max: 4.0 };
        axis.ticks = Ticks::Values(vec![1.0, 2.0, 3.0]);
    }
    edit(axes);
    (compile_figure(&fx.build()), ax)
}

/// The tick marks of a 3D axes: the segments it draws that are as long as a 3D tick mark, 0.35 font sizes.
fn marks_3d(scene: &Scene, ax: NodeId) -> Vec<(Point, Point)> {
    segments(scene, ax)
        .into_iter()
        .filter(|&s| (length(s) - 0.35 * fs()).abs() < 1e-6)
        .collect()
}

/// The number of runs of text that are one of the tick labels "1", "2" and "3".
fn tick_label_runs(scene: &Scene) -> usize {
    texts(scene)
        .iter()
        .filter(|(text, _)| ["1", "2", "3"].contains(&text.as_str()))
        .count()
}

// Why: the tick marks and the tick labels of a three-dimensional axis are separate parts, as they are in two
// dimensions, so hiding the labels must leave a mark at every tick; an axis that lost its marks with its labels
// would give no way to show unlabelled ticks.
#[test]
fn hidden_tick_labels_of_a_3d_axes_keep_the_tick_marks() {
    let (shown, ax) = decorated_3d(|_| {});
    assert_eq!(marks_3d(&shown, ax).len(), 9, "three marks on each axis");
    assert!(tick_label_runs(&shown) >= 6, "{:?}", texts(&shown));

    let (hidden, ax) = decorated_3d(|axes| {
        for axis in [&mut axes.x, &mut axes.y, &mut axes.z] {
            axis.tick_labels.visible = false;
        }
    });
    assert_eq!(tick_label_runs(&hidden), 0, "{:?}", texts(&hidden));
    assert_eq!(marks_3d(&hidden, ax).len(), 9);

    let (one, ax) = decorated_3d(|axes| axes.z.tick_labels.visible = false);
    assert_eq!(marks_3d(&one, ax).len(), 9, "z keeps its marks");
}

// Why: hiding the tick marks of one axis of a three-dimensional axes must remove its three marks and no other, and
// must leave every label where it was, as in two dimensions.
#[test]
fn hidden_tick_marks_of_a_3d_axes_remove_only_the_marks_of_that_axis() {
    let (shown, ax) = decorated_3d(|_| {});
    let (hidden, _) = decorated_3d(|axes| axes.z.tick_marks.visible = false);
    let (before, after) = (marks_3d(&shown, ax), marks_3d(&hidden, ax));
    assert_eq!(after.len(), 6);
    assert!(
        after.iter().all(|mark| before.contains(mark)),
        "the marks of x and y stay where they were"
    );
    assert_eq!(texts(&hidden), texts(&shown), "every label keeps its place");
    assert_eq!(
        segments(&hidden, ax).len() + 3,
        segments(&shown, ax).len(),
        "nothing but the three marks is removed"
    );
}

// Why: a hidden axis of a three-dimensional axes draws no tick marks, as before the marks were a part of their own;
// keeping the marks when only the labels are hidden must not bring them back on a hidden axis.
#[test]
fn a_hidden_axis_of_a_3d_axes_draws_no_tick_marks() {
    let (hidden, ax) = decorated_3d(|axes| axes.z.visible = false);
    assert_eq!(marks_3d(&hidden, ax).len(), 6);
}

// Why: in a three-dimensional axes the only line that belongs to one axis is the line of an axis drawn through the
// middle of the box; the edges of the box belong to the box. Hiding the line must remove that line alone, and on an
// axis drawn along an edge it must change nothing.
#[test]
fn a_hidden_line_of_a_3d_axis_removes_only_its_line_through_the_middle() {
    let (shown, ax) = decorated_3d(|axes| axes.x.side = AxisSide::Centre);
    let (hidden, _) = decorated_3d(|axes| {
        axes.x.side = AxisSide::Centre;
        axes.x.line.visible = false;
    });
    assert!(
        segments(&hidden, ax).len() < segments(&shown, ax).len(),
        "the line through the middle is removed"
    );
    assert_eq!(marks_3d(&hidden, ax), marks_3d(&shown, ax));
    assert_eq!(texts(&hidden), texts(&shown));

    let (edge, _) = decorated_3d(|_| {});
    let (edge_hidden, _) = decorated_3d(|axes| axes.x.line.visible = false);
    assert_eq!(edge_hidden.display_list, edge.display_list);
}

/// A spherical axes with a line inside it and explicit radial ticks; `edit` adjusts the axes.
fn decorated_sphere(edit: impl FnOnce(&mut ironlab_ir::Axes)) -> (Scene, NodeId) {
    let mut fx = Fx::new();
    let ax = fx.axes_in(
        cell(0, 0, 1, 1),
        Projection::Spherical {
            view3d: View3d::default(),
            spherical: SphericalView::default(),
        },
    );
    fx.line(ax, &[0.0, 90.0], &[0.0, 45.0], Some(&[0.5, 0.5]), |_| {});
    let axes = fx.ax(ax);
    axes.z.limits = Limits::Manual { min: 0.0, max: 1.0 };
    axes.z.ticks = Ticks::Values(vec![0.25, 0.5, 0.75]);
    edit(axes);
    (compile_figure(&fx.build()), ax)
}

// Why: a globe hides its radial tick labels, which would be numbers inside the sphere, and may keep or drop the
// marks: they are separate parts on the radial axis of spherical axes too. Hiding the labels keeps the marks, and
// hiding the marks keeps the labels where they were.
#[test]
fn the_radial_axis_of_spherical_axes_hides_its_labels_and_its_marks_separately() {
    let (shown, ax) = decorated_sphere(|_| {});
    let (no_labels, _) = decorated_sphere(|axes| axes.z.tick_labels.visible = false);
    let (no_marks, _) = decorated_sphere(|axes| axes.z.tick_marks.visible = false);
    let radial = |scene: &Scene| {
        texts(scene)
            .iter()
            .filter(|(text, _)| ["0.25", "0.50", "0.75"].contains(&text.as_str()))
            .count()
    };
    assert_eq!(radial(&shown), 3, "{:?}", texts(&shown));
    assert_eq!(radial(&no_labels), 0);
    assert_eq!(
        marks_3d(&no_labels, ax).len(),
        marks_3d(&shown, ax).len(),
        "the radial marks stay when the labels are hidden"
    );
    assert_eq!(
        marks_3d(&no_marks, ax).len() + 3,
        marks_3d(&shown, ax).len(),
        "the three radial marks are removed"
    );
    assert_eq!(texts(&no_marks), texts(&shown));
}

// Why: the radial axis of spherical axes draws a line of its own from the centre along azimuth 0, which crosses
// whatever the sphere shows; an author hides it to leave a clean globe. Hiding it must remove that line and leave
// the equator, the meridian, the marks and the labels.
#[test]
fn a_hidden_line_of_the_radial_axis_of_spherical_axes_removes_the_line_from_the_centre() {
    let (shown, ax) = decorated_sphere(|_| {});
    let (hidden, _) = decorated_sphere(|axes| axes.z.line.visible = false);
    assert!(
        segments(&hidden, ax).len() < segments(&shown, ax).len(),
        "the radial line is removed"
    );
    assert_eq!(marks_3d(&hidden, ax), marks_3d(&shown, ax));
    assert_eq!(texts(&hidden), texts(&shown));

    // The angles have no line of their own: the equator and the meridian are the frame.
    let (angles, _) = decorated_sphere(|axes| {
        axes.x.line.visible = false;
        axes.y.line.visible = false;
    });
    assert_eq!(angles.display_list, shown.display_list);
}

// Why: polar axes draw neither an axis line nor tick marks: the rim and the hole are the frame, and the ticks are
// shown by their labels and the grid. The two properties exist on every axis, so on polar axes they must change
// nothing, rather than remove a part of the frame.
#[test]
fn the_line_and_the_tick_marks_have_no_effect_on_polar_axes() {
    let scene = |edit: fn(&mut ironlab_ir::Axes)| {
        let mut fx = Fx::new();
        let ax = fx.axes_in(
            cell(0, 0, 1, 1),
            Projection::Polar {
                polar: PolarView::default(),
            },
        );
        fx.line(ax, &[0.0, 90.0, 180.0], &[0.5, 0.8, 0.6], None, |_| {});
        edit(fx.ax(ax));
        compile_figure(&fx.build())
    };
    let plain = scene(|_| {});
    let hidden = scene(|axes| {
        for axis in [&mut axes.x, &mut axes.y] {
            axis.line.visible = false;
            axis.tick_marks.visible = false;
        }
    });
    assert_eq!(hidden.display_list, plain.display_list);
}
