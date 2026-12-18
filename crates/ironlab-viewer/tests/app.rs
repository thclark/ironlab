//! The toolbar and the eframe application, driven through egui_kittest's accessibility tree.

mod common;

use std::sync::Arc;

use common::*;
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use ironlab_canvas::interaction::{PixelDatatip, PixelValue};
use ironlab_canvas::{FigureState, Origin, Problem, Tool, pixel_datatip_text};
use ironlab_ir::{Dimension, NodeId};
use ironlab_scene::display::{Point, Rect};
use ironlab_scene::hit::HitMap;
use ironlab_scene::{SceneWarning, SceneWarningKind};
use ironlab_viewer::{ViewerApp, toolbar};

const PLOT: Rect = Rect::new(50.0, 20.0, 200.0, 100.0);

/// The state a toolbar harness owns: the figure state, the problems shown, and whether export was ever requested.
struct ToolbarHarnessState {
    figure: FigureState,
    problems: Vec<Problem>,
    export_requested: bool,
    save_requested: bool,
    show_properties: bool,
}

fn toolbar_harness(
    figure: FigureState,
    problems: Vec<Problem>,
) -> Harness<'static, ToolbarHarnessState> {
    Harness::new_ui_state(
        |ui, state: &mut ToolbarHarnessState| {
            let response = toolbar(
                ui,
                &mut state.figure,
                &state.problems,
                &mut state.show_properties,
            );
            state.export_requested |= response.export_requested;
            state.save_requested |= response.save_requested;
        },
        ToolbarHarnessState {
            figure,
            problems,
            export_requested: false,
            save_requested: false,
            show_properties: false,
        },
    )
}

/// Two problems reported by the scene compiler: one about a node, one about the figure.
fn scene_problems() -> Vec<Problem> {
    [
        SceneWarning {
            node: Some(NodeId(2)),
            message: "unsupported command \\foo".to_owned(),
            kind: SceneWarningKind::General,
        },
        SceneWarning {
            node: None,
            message: "non-positive data on a log axis was dropped".to_owned(),
            kind: SceneWarningKind::General,
        },
    ]
    .iter()
    .map(Problem::from_scene)
    .collect()
}

fn panned_2d_state() -> FigureState {
    let mut state = FigureState::new(figure_with(vec![axes_2d(2)], vec![]));
    let hit = HitMap {
        axes: vec![hit_2d(2, PLOT)],
        legend_entries: vec![],
        panels: vec![],
        artists: vec![],
        images: vec![],
        colourbars: vec![],
        bars: vec![],
        steps: vec![],
        cells: vec![],
    };
    state.drag_start(&hit, Point::new(100.0, 50.0));
    state.drag_update(Point::new(160.0, 90.0));
    state.drag_end(Point::new(160.0, 90.0));
    state
}

// Why: "Refit" is the user's way back after getting lost; the button must be wired to the reset, not merely
// drawn.
#[test]
fn clicking_reset_view_after_a_pan_restores_the_limits() {
    let state = panned_2d_state();
    assert_ne!(
        manual_of(state.figure(), 2, Dimension::X),
        (0.0, 10.0),
        "precondition: the pan moved the view"
    );
    let mut harness = toolbar_harness(state, vec![]);

    harness.get_by_label("Refit").click();
    harness.run();

    let figure = &harness.state().figure;
    assert_eq!(manual_of(figure.figure(), 2, Dimension::X), (0.0, 10.0));
    assert_eq!(manual_of(figure.figure(), 2, Dimension::Y), (0.0, 5.0));
}

/// A toolbar harness `width` points wide, for testing how the toolbar lays itself out in the room it is given.
fn toolbar_harness_of_width(width: f32) -> Harness<'static, ToolbarHarnessState> {
    Harness::builder()
        .with_size(egui::vec2(width, 120.0))
        .build_ui_state(
            |ui, state: &mut ToolbarHarnessState| {
                toolbar(
                    ui,
                    &mut state.figure,
                    &state.problems,
                    &mut state.show_properties,
                );
            },
            ToolbarHarnessState {
                figure: FigureState::new(figure_with(vec![axes_2d(2)], vec![])),
                problems: vec![],
                export_requested: false,
                save_requested: false,
                show_properties: false,
            },
        )
}

/// The captions of every button of the toolbar, in the order they are drawn.
const TOOLBAR_BUTTONS: [&str; 9] = [
    "Pan",
    "Zoom",
    "Rotate",
    "Undo",
    "Redo",
    "Refit",
    "Export PDF…",
    "Save figure…",
    "Properties",
];

// Why: the file controls are laid out from the right edge inwards, and a window narrower than both groups together
// used to draw them over the tools rather than beside them, leaving Zoom half under Export. A control that cannot
// have its own room on the row takes the next row instead; it must never be drawn over another.
#[test]
fn a_narrow_toolbar_puts_its_file_controls_on_a_second_row_rather_than_over_the_tools() {
    let harness = toolbar_harness_of_width(420.0);
    let rects: Vec<(&str, egui::Rect)> = TOOLBAR_BUTTONS
        .iter()
        .map(|caption| (*caption, harness.get_by_label(caption).rect()))
        .collect();
    for (index, (first, one)) in rects.iter().enumerate() {
        for (second, other) in &rects[index + 1..] {
            assert!(
                !one.intersects(*other),
                "{first} ({one:?}) is drawn over {second} ({other:?})"
            );
        }
    }
    let reset = harness.get_by_label("Refit").rect();
    let export = harness.get_by_label("Export PDF…").rect();
    assert!(
        export.top() >= reset.bottom(),
        "the file controls take a second row beneath the tools: {reset:?} then {export:?}"
    );
}

// Why: the second row is for a toolbar that needs it. A window with room for both groups keeps them on one row,
// as they have always been, so that the toolbar does not grow taller for nothing.
#[test]
fn a_wide_toolbar_keeps_every_control_on_one_row() {
    let harness = toolbar_harness_of_width(900.0);
    let pan = harness.get_by_label("Pan").rect();
    let properties = harness.get_by_label("Properties").rect();
    assert!(
        (pan.center().y - properties.center().y).abs() < 1.0,
        "the tools and the file controls share a row: {pan:?} and {properties:?}"
    );
}

// Why: Refit acts on the view and nothing else, as the tools do, so it belongs with them: after Rotate, before the
// controls that move through the history. Among Undo and Redo it read as a step of the history, which it is not.
#[test]
fn refit_follows_the_tools() {
    let harness = toolbar_harness(panned_2d_state(), vec![]);
    let rotate = harness.get_by_label("Rotate").rect();
    let refit = harness.get_by_label("Refit").rect();
    let undo = harness.get_by_label("Undo").rect();
    assert!(
        rotate.right() <= refit.left() && refit.right() <= undo.left(),
        "Rotate, Refit and Undo come in that order: {rotate:?}, {refit:?}, {undo:?}"
    );
    assert!(
        refit.left() - rotate.right() < 12.0,
        "and Refit is next to Rotate, with the separator after it: {rotate:?} then {refit:?}"
    );
}

// Why: rotating a 2D axes is meaningless; the Rotate tool must be unavailable rather than silently doing nothing, and
// available as soon as the figure has a 3D axes.
#[test]
fn the_rotate_button_is_disabled_only_for_figures_without_3d_axes() {
    let harness = toolbar_harness(
        FigureState::new(figure_with(vec![axes_2d(2)], vec![])),
        vec![],
    );
    assert!(
        harness
            .get_by_label("Rotate")
            .accesskit_node()
            .is_disabled()
    );
    assert!(!harness.get_by_label("Pan").accesskit_node().is_disabled());

    let harness = toolbar_harness(
        FigureState::new(figure_with(vec![axes_2d(2), axes_3d(3)], vec![])),
        vec![],
    );
    assert!(
        !harness
            .get_by_label("Rotate")
            .accesskit_node()
            .is_disabled()
    );
}

// Why: the tool buttons are the only way to switch what a drag does; each must select its tool.
#[test]
fn tool_buttons_select_the_drag_tool() {
    let mut harness = toolbar_harness(
        FigureState::new(figure_with(vec![axes_3d(2)], vec![])),
        vec![],
    );

    harness.get_by_label("Zoom").click();
    harness.run();
    assert_eq!(harness.state().figure.tool, Tool::Zoom);

    harness.get_by_label("Rotate").click();
    harness.run();
    assert_eq!(harness.state().figure.tool, Tool::Rotate);

    harness.get_by_label("Pan").click();
    harness.run();
    assert_eq!(harness.state().figure.tool, Tool::Pan);
}

// Why: export needs a native save dialog, which the toolbar cannot own; it must report the request to the application
// and leave the figure untouched.
#[test]
fn clicking_export_pdf_reports_an_export_request() {
    let state = FigureState::new(figure_with(vec![axes_2d(2)], vec![]));
    let before = state.figure().clone();
    let mut harness = toolbar_harness(state, vec![]);
    assert!(!harness.state().export_requested);

    harness.get_by_label("Export PDF…").click();
    harness.run();

    assert!(harness.state().export_requested);
    assert_eq!(harness.state().figure.figure(), &before);
}

// Why: unsupported LaTeX and invalid data never stop a figure from drawing, so the problems indicator is the only
// signal that something was dropped; it must appear exactly when there are warnings.
#[test]
fn the_problems_indicator_appears_only_when_there_are_warnings() {
    let figure = || FigureState::new(figure_with(vec![axes_2d(2)], vec![]));
    let harness = toolbar_harness(figure(), vec![]);
    assert!(harness.query_by_label_contains("problem").is_none());

    let harness = toolbar_harness(figure(), scene_problems());
    assert!(harness.query_by_label_contains("2 problems").is_some());
}

// Why: the user has to find the object a problem concerns in order to put it right, and
// the only names they have for it are the ones the object tree shows; a problem headed by
// a bare identifier would leave them searching.
#[test]
fn a_problem_is_headed_by_the_object_and_property_it_concerns() {
    let figure = figure_with_artists();
    let problem = |node: Option<NodeId>, at: Option<&str>| Problem {
        origin: Origin::Refused,
        node,
        path: at.map(|at| at.parse().expect("a property path")),
        detail: "the limits do not increase".to_owned(),
    };

    assert_eq!(
        problem(Some(NodeId(2)), Some("x.limits")).subject(&figure),
        "Axes (Speed) — x.limits",
        "an axes is named by its title, as the object tree names it"
    );
    assert_eq!(
        problem(Some(NodeId(4)), None).subject(&figure),
        "Series (Measured)",
        "a plot is named by its display name"
    );
    assert_eq!(
        problem(Some(NodeId(3)), None).subject(&figure),
        "Axes (row 0, col 1)",
        "an axes with no title is named by its cell"
    );
    assert_eq!(
        problem(Some(NodeId(99)), Some("visible")).subject(&figure),
        "Node 99 — visible",
        "a node that has gone has nothing left to be called but its identifier"
    );
    assert_eq!(
        problem(None, None).subject(&figure),
        "The figure",
        "a problem that names no node concerns the figure as a whole"
    );
}

// Why: a count in the corner tells the user that something is wrong but not what, and a
// figure cannot be put right from a number; clicking the indicator must name each problem
// in full, with the object and property it concerns and how it arose.
#[test]
fn clicking_the_problems_indicator_lists_each_problem_with_its_subject_and_its_origin() {
    let mut harness = toolbar_harness(
        FigureState::new(figure_with(vec![axes_2d(2)], vec![])),
        scene_problems(),
    );
    harness.run();
    assert!(
        harness
            .query_by_label_contains("unsupported command")
            .is_none(),
        "the list is closed until it is asked for"
    );

    harness.get_by_label_contains("2 problems").click();
    harness.run();

    assert!(
        harness
            .query_by_label_contains("unsupported command")
            .is_some(),
        "the list names the problem in full"
    );
    assert!(
        harness
            .query_by_label_contains("non-positive data on a log axis")
            .is_some(),
        "and every other problem too"
    );
    assert_eq!(
        harness
            .get_all_by_label_contains("Reported while the figure was drawn")
            .count(),
        2,
        "and says of each one how it arose"
    );
    assert!(
        harness.query_by_label_contains("Axes").is_some(),
        "and names the object it concerns"
    );
}

// Why: a refused change and a discarded change are different things — one left the figure
// alone, the other threw a change away — and the user can only act on them once the list
// distinguishes them and names the property each concerned.
#[test]
fn the_list_names_the_property_and_the_origin_of_a_refused_and_a_discarded_change() {
    let mut state = FigureState::new(figure_with(vec![axes_2d(2)], vec![]));
    // Limits that are not increasing are refused before they are recorded.
    state.try_record(&set(
        2,
        "x.limits",
        ironlab_ir::Value::Limits(manual(4.0, 4.0)),
    ));
    let refused: Vec<Problem> = state.problems().to_vec();
    assert_eq!(refused.len(), 1, "{refused:?}");

    // The same limits recorded without the check are composed and then discarded.
    let mut discarded_state = FigureState::new(figure_with(vec![axes_2d(2)], vec![]));
    discarded_state.record(&set(
        2,
        "x.limits",
        ironlab_ir::Value::Limits(manual(4.0, 4.0)),
    ));
    let mut problems = refused;
    problems.extend(discarded_state.problems().iter().cloned());
    assert_eq!(problems.len(), 2, "{problems:?}");

    let mut harness = toolbar_harness(state, problems);
    harness.run();
    harness.get_by_label_contains("2 problems").click();
    harness.run();

    assert_eq!(
        harness.get_all_by_label_contains("x.limits").count(),
        2,
        "the list names the property that each change concerned"
    );
    assert!(
        harness
            .query_by_label_contains("Your change was refused")
            .is_some(),
        "the refused change says the figure is unchanged"
    );
    assert!(
        harness
            .query_by_label_contains("Your change could not be shown")
            .is_some(),
        "the discarded change says it was thrown away"
    );
}

// Why: a problem that outlives its cause teaches the user to ignore the indicator; a
// change that is taken back must take the problem it raised with it, leaving the
// indicator silent again.
#[test]
fn a_problem_does_not_outlive_the_change_that_raised_it() {
    let mut state = FigureState::new(figure_with(vec![axes_2d(2)], vec![]));
    state.try_record(&set(
        2,
        "x.limits",
        ironlab_ir::Value::Limits(manual(4.0, 4.0)),
    ));
    assert_eq!(state.problems().len(), 1, "precondition: a refusal");

    assert!(state.try_record(&set(
        2,
        "x.limits",
        ironlab_ir::Value::Limits(manual(1.0, 2.0))
    )));
    assert!(
        state.problems().is_empty(),
        "a change that the figure accepted replaces the refusal: {:?}",
        state.problems()
    );

    state.try_record(&set(
        2,
        "x.limits",
        ironlab_ir::Value::Limits(manual(4.0, 4.0)),
    ));
    assert_eq!(state.problems().len(), 1);
    state.revert_all();
    assert!(
        state.problems().is_empty(),
        "discarding every change discards what they reported"
    );

    let harness = toolbar_harness(state, vec![]);
    assert!(
        harness.query_by_label_contains("problem").is_none(),
        "the indicator is silent again"
    );
}

fn app_harness(figures: Vec<(String, ironlab_ir::Figure)>) -> Harness<'static, ViewerApp> {
    Harness::builder()
        .with_size(egui::vec2(900.0, 600.0))
        .build_eframe(|_cc| ViewerApp::new(figures, TEXT.clone()))
}

// Why: the application shows one figure at a time, and the toolbar is that figure's: what it enables must follow
// the figure shown, not the first one opened, or the Rotate tool would be dead on every three-dimensional figure
// but the first.
#[test]
fn the_app_shows_one_figure_at_a_time_with_that_figures_toolbar() {
    let mut harness = app_harness(vec![
        ("flat.fig".to_owned(), figure_with(vec![axes_2d(2)], vec![])),
        (
            "solid.fig".to_owned(),
            figure_with(vec![axes_3d(2)], vec![]),
        ),
    ]);
    harness.run();

    assert_eq!(harness.state().shown(), 0, "the first figure opens");
    assert_eq!(
        harness.query_all_by_label("Rotate").count(),
        1,
        "one toolbar is drawn, not one per figure"
    );
    assert!(
        harness
            .get_by_label("Rotate")
            .accesskit_node()
            .is_disabled(),
        "and it is the flat figure's, on which Rotate does nothing"
    );

    assert!(harness.state_mut().show_figure(1));
    harness.run();
    assert!(
        !harness
            .get_by_label("Rotate")
            .accesskit_node()
            .is_disabled(),
        "showing the three-dimensional figure enables Rotate"
    );
}

// Why: R is the documented keyboard shortcut for Refit; it must act on the active figure.
#[test]
fn pressing_r_resets_the_view_of_the_active_figure() {
    let mut harness = app_harness(vec![(
        "flat.fig".to_owned(),
        figure_with(vec![axes_2d(2)], vec![]),
    )]);
    harness.run();
    record_limits(
        harness.state_mut().figure_state_mut(0).expect("one figure"),
        2,
        Dimension::X,
        manual(3.0, 4.0),
    );

    harness.key_press(egui::Key::R);
    harness.run();

    let state = harness.state().figure_state(0).expect("one figure");
    assert_eq!(manual_of(state.figure(), 2, Dimension::X), (0.0, 10.0));
}

/// A position well inside the canvas of a 900 × 600 harness: the figure is scaled to fit the area below the tab bar
/// and toolbar, so this point lies near the figure centre, inside the plot rectangle of a single axes.
const CANVAS_CENTRE: egui::Pos2 = egui::pos2(450.0, 340.0);

// Why: the interaction logic is tested in figure space, so the canvas glue (screen-to-figure conversion, the hit map
// of the current compilation, forwarding the wheel) is otherwise untested; a wheel notch over the plot must zoom the
// active figure in about the pointer, as in MATLAB, where rolling the wheel away from the user zooms in.
#[test]
fn scrolling_up_over_the_canvas_zooms_the_figure_in() {
    let mut harness = app_harness(vec![(
        "flat.fig".to_owned(),
        figure_with(vec![axes_2d(2)], vec![]),
    )]);
    harness.run();

    harness.hover_at(CANVAS_CENTRE);
    harness.run();
    harness.event(egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Line,
        delta: egui::vec2(0.0, 1.0),
        phase: egui::TouchPhase::Move,
        modifiers: egui::Modifiers::NONE,
    });
    harness.run();

    let state = harness.state().figure_state(0).expect("one figure");
    let x = manual_of(state.figure(), 2, Dimension::X);
    let y = manual_of(state.figure(), 2, Dimension::Y);
    assert!(
        x.1 - x.0 < 10.0 && y.1 - y.0 < 5.0,
        "the view narrowed: x {x:?}, y {y:?}"
    );
    assert!(
        x.0 > 0.0 && x.1 < 10.0 && y.0 > 0.0 && y.1 < 5.0,
        "the zoom is about a point inside the plot, so both limits move inwards: x {x:?}, y {y:?}"
    );
}

// Why: a drag with the Pan tool must move the data with the pointer; a sign error or a missing screen-to-figure
// conversion in the canvas would move the view the wrong way or by the wrong amount.
#[test]
fn dragging_right_over_the_canvas_pans_the_data_to_the_right() {
    let mut harness = app_harness(vec![(
        "flat.fig".to_owned(),
        figure_with(vec![axes_2d(2)], vec![]),
    )]);
    harness.run();

    harness.drag_at(CANVAS_CENTRE);
    harness.run();
    harness.hover_at(CANVAS_CENTRE + egui::vec2(60.0, 0.0));
    harness.run();
    harness.drop_at(CANVAS_CENTRE + egui::vec2(60.0, 0.0));
    harness.run();

    let state = harness.state().figure_state(0).expect("one figure");
    let x = manual_of(state.figure(), 2, Dimension::X);
    let y = manual_of(state.figure(), 2, Dimension::Y);
    assert!(
        x.0 < 0.0 && x.1 < 10.0,
        "the data moved right, so the x limits decreased: {x:?}"
    );
    assert_close(x.1 - x.0, 10.0, 1e-9, "panning keeps the x range");
    assert_close(y.0, 0.0, 1e-9, "a horizontal drag leaves y alone");
    assert_close(y.1, 5.0, 1e-9, "a horizontal drag leaves y alone");
}

// Why: undo and redo are the only way back from a change the user did not intend; the buttons must act on the
// figure and must be offered exactly when there is something to undo or redo, so that they never look available and
// then do nothing.
#[test]
fn the_undo_and_redo_buttons_step_through_the_history_and_are_disabled_when_it_is_empty() {
    let pristine = toolbar_harness(
        FigureState::new(figure_with(vec![axes_2d(2)], vec![])),
        vec![],
    );
    assert!(pristine.get_by_label("Undo").accesskit_node().is_disabled());
    assert!(pristine.get_by_label("Redo").accesskit_node().is_disabled());

    let state = panned_2d_state();
    let panned = manual_of(state.figure(), 2, Dimension::X);
    let mut harness = toolbar_harness(state, vec![]);
    assert!(!harness.get_by_label("Undo").accesskit_node().is_disabled());
    assert!(harness.get_by_label("Redo").accesskit_node().is_disabled());

    harness.get_by_label("Undo").click();
    harness.run();
    assert_eq!(
        manual_of(harness.state().figure.figure(), 2, Dimension::X),
        (0.0, 10.0),
        "undo restores the limits from before the pan"
    );
    assert!(harness.get_by_label("Undo").accesskit_node().is_disabled());

    harness.get_by_label("Redo").click();
    harness.run();
    assert_eq!(
        manual_of(harness.state().figure.figure(), 2, Dimension::X),
        panned,
        "redo re-applies the pan"
    );
}

// Why: saving needs a native dialog, which the toolbar cannot own; it must report the request to the application and
// leave the figure untouched, exactly as export does.
#[test]
fn clicking_save_figure_reports_a_save_request() {
    let state = FigureState::new(figure_with(vec![axes_2d(2)], vec![]));
    let before = state.figure().clone();
    let mut harness = toolbar_harness(state, vec![]);
    assert!(!harness.state().save_requested);

    harness.get_by_label("Save figure…").click();
    harness.run();

    assert!(harness.state().save_requested);
    assert!(!harness.state().export_requested, "saving is not exporting");
    assert_eq!(harness.state().figure.figure(), &before);
}

// Why: ⌘Z and ⌘⇧Z (Ctrl+Z and Ctrl+Shift+Z elsewhere) are what every user reaches for first; they must act on the
// figure in the visible tab without going through the toolbar.
#[test]
fn the_undo_and_redo_shortcuts_act_on_the_active_figure() {
    let mut harness = app_harness(vec![(
        "flat.fig".to_owned(),
        figure_with(vec![axes_2d(2)], vec![]),
    )]);
    harness.run();
    record_limits(
        harness.state_mut().figure_state_mut(0).expect("one figure"),
        2,
        Dimension::X,
        manual(3.0, 4.0),
    );

    harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Z);
    harness.run();
    assert_eq!(
        manual_of(
            harness
                .state()
                .figure_state(0)
                .expect("one figure")
                .figure(),
            2,
            Dimension::X
        ),
        (0.0, 10.0),
        "the undo shortcut restored the limits"
    );

    harness.key_press_modifiers(
        egui::Modifiers::COMMAND | egui::Modifiers::SHIFT,
        egui::Key::Z,
    );
    harness.run();
    assert_eq!(
        manual_of(
            harness
                .state()
                .figure_state(0)
                .expect("one figure")
                .figure(),
            2,
            Dimension::X
        ),
        (3.0, 4.0),
        "the redo shortcut re-applied them"
    );
}

// Why: an overlay entry that the figure cannot show is dropped during composition, and the problems indicator is the
// only place the viewer can say so; a dropped change must be reported there rather than disappearing silently.
#[test]
fn a_dropped_overlay_entry_is_reported_by_the_problems_indicator() {
    let mut harness = app_harness(vec![(
        "flat.fig".to_owned(),
        figure_with(vec![axes_2d(2)], vec![]),
    )]);
    harness.run();
    assert!(harness.query_by_label_contains("problem").is_none());

    harness
        .state_mut()
        .figure_state_mut(0)
        .expect("one figure")
        .record(&set(
            2,
            "x.limits",
            ironlab_ir::Value::Limits(manual(4.0, 4.0)),
        ));
    harness.run();

    assert!(harness.query_by_label_contains("1 problem").is_some());
}

// Why: the datatip logic is tested in figure space, so the canvas glue — converting the pointer position, reading the
// hit map of the current compilation and showing the result — is otherwise untested. Hovering over a dense series must
// name a point of it, and hovering where the figure draws nothing must say nothing.
#[test]
fn hovering_over_a_dense_series_reads_the_point_under_the_pointer() {
    let mut harness = app_harness(vec![(
        "dense.fig".to_owned(),
        figure_with_dense_scatter(200_000),
    )]);
    harness.run();

    harness.hover_at(CANVAS_CENTRE);
    harness.run();
    harness.run();
    assert!(
        harness.query_by_label_contains("index ").is_some(),
        "the datatip names the index of the point under the pointer"
    );
    assert!(
        harness.query_by_label_contains("Samples").is_some(),
        "the datatip names the series the point belongs to"
    );

    harness.hover_at(egui::pos2(10.0, 590.0));
    harness.run();
    harness.run();
    assert!(
        harness.query_by_label_contains("index ").is_none(),
        "nothing is read where the figure draws no data"
    );
}

// Why: the pixel datatip is tested in figure space, so the canvas glue for images — asking for a pixel where no
// point is within reach, and showing what it says — is otherwise untested. Hovering over an image must name the
// pixel and the image it belongs to, and hovering where the figure draws nothing must say nothing.
#[test]
fn hovering_over_an_image_reads_the_pixel_under_the_pointer() {
    let mut harness = app_harness(vec![(
        "image.fig".to_owned(),
        figure_with_named_image(4, 4),
    )]);
    harness.run();

    harness.hover_at(CANVAS_CENTRE);
    harness.run();
    harness.run();
    assert!(
        harness.query_by_label_contains("column ").is_some(),
        "the datatip names the pixel by its row and column"
    );
    assert!(
        harness.query_by_label_contains("value = ").is_some(),
        "the datatip shows the value of the pixel"
    );
    assert!(
        harness.query_by_label_contains("Temperature").is_some(),
        "the datatip names the image the pixel belongs to"
    );

    harness.hover_at(egui::pos2(10.0, 590.0));
    harness.run();
    harness.run();
    assert!(
        harness.query_by_label_contains("column ").is_none(),
        "nothing is read where the figure draws no data"
    );
}

/// A pixel datatip for the pixel in row 1, column 2, centred on (12.5, −0.5), of an artist labelled `label`.
fn pixel_tip(label: Option<&str>, value: PixelValue) -> PixelDatatip {
    PixelDatatip {
        axes: NodeId(2),
        artist: NodeId(3),
        label: label.map(str::to_owned),
        row: 1,
        column: 2,
        x: 12.5,
        y: -0.5,
        position: Point::new(100.0, 50.0),
        value,
    }
}

/// The lines of a datatip's text.
fn lines(text: &str) -> Vec<&str> {
    text.lines().collect()
}

// Why: the text is all a reader gets from a hover, so it must name the artist when it has a name, the pixel by its
// row and column (the indices the reader would use in their own array), its centre in data coordinates, and its
// value in the words of its kind — a value, an index or the components — with every number formatted as the point
// datatip formats it, so that the two callouts read as one. The components are listed red, green, blue and then
// alpha, each formatted by that rule; what separates them is the implementer's choice and is not pinned.
#[test]
fn a_pixel_datatip_text_names_the_artist_the_pixel_its_centre_and_its_value_by_kind() {
    let text = pixel_datatip_text(&pixel_tip(Some("Heat"), PixelValue::Value(0.5)));
    let found = lines(&text);
    assert_eq!(
        found.first().copied(),
        Some("Heat"),
        "the name comes first, as it does for a point: {text:?}"
    );
    assert!(found.contains(&"row 1, column 2"), "{text:?}");
    assert!(found.contains(&"x = 12.5"), "{text:?}");
    assert!(found.contains(&"y = -0.5"), "{text:?}");
    assert!(found.contains(&"value = 0.5"), "{text:?}");

    let text = pixel_datatip_text(&pixel_tip(None, PixelValue::Index(2.9)));
    let found = lines(&text);
    assert!(found.contains(&"index = 2.9"), "{text:?}");
    assert!(found.contains(&"row 1, column 2"), "{text:?}");
    assert!(
        !text.contains("None") && !found.iter().any(|line| line.trim().is_empty()),
        "an image without a name gets no line for one: {text:?}"
    );
    assert!(
        !text.contains("value ="),
        "an index is not called a value: {text:?}"
    );

    let text = pixel_datatip_text(&pixel_tip(
        None,
        PixelValue::Components(vec![255.0, 7.0, 128.0]),
    ));
    for component in ["255", "7", "128"] {
        assert!(
            text.contains(component),
            "the 8-bit component {component} reads as a byte: {text:?}"
        );
    }
    assert!(
        !text.contains("255.0"),
        "a whole number is written without a fraction: {text:?}"
    );
    let text = pixel_datatip_text(&pixel_tip(
        None,
        PixelValue::Components(vec![0.375, 0.25, 0.125, 0.75]),
    ));
    let positions: Vec<usize> = ["0.375", "0.25", "0.125", "0.75"]
        .iter()
        .map(|component| {
            text.find(component).unwrap_or_else(|| {
                panic!("the floating-point component {component} reads as stored: {text:?}")
            })
        })
        .collect();
    assert!(
        positions.windows(2).all(|pair| pair[0] < pair[1]),
        "the components are listed red, green, blue, alpha: {text:?}"
    );
}

// Why: a categorical colour scale turns whole numbers into named classes, and the name is what the reader hovers to
// learn, so a pixel through such a scale reads as its category, with the stored index beside it so that the reader
// can still find it in their array; an index that names no category has no name to show and reads as the index
// alone, never as an empty or invented name.
#[test]
fn a_pixel_datatip_text_names_the_category_of_a_categorical_pixel() {
    let text = pixel_datatip_text(&pixel_tip(
        None,
        PixelValue::Category {
            index: 2.0,
            label: Some("Forest".to_owned()),
        },
    ));
    assert!(
        lines(&text).contains(&"category = Forest (index 2)"),
        "the category is named, with its index: {text:?}"
    );

    let text = pixel_datatip_text(&pixel_tip(
        None,
        PixelValue::Category {
            index: 2.5,
            label: None,
        },
    ));
    assert!(
        lines(&text).contains(&"index = 2.5"),
        "an index that names no category reads as the index alone: {text:?}"
    );
    assert!(!text.contains("category"), "{text:?}");
}

// Why: a pixel's value is formatted by the same rule as a point's coordinates, and the rule has two branches the
// reader would notice: a value that is not finite is written as such, and one far from unity is written in
// exponent form rather than as a string of digits; both must reach the pixel text.
#[test]
fn a_pixel_datatip_text_formats_its_numbers_as_the_point_datatip_does() {
    let text = pixel_datatip_text(&pixel_tip(None, PixelValue::Value(f64::NAN)));
    assert!(
        lines(&text).contains(&"value = NaN"),
        "a NaN is written as NaN: {text:?}"
    );

    let text = pixel_datatip_text(&pixel_tip(None, PixelValue::Value(1.5e7)));
    assert!(
        lines(&text).contains(&"value = 1.5000e7"),
        "a large value takes the exponent form of the point datatip: {text:?}"
    );

    let text = pixel_datatip_text(&pixel_tip(None, PixelValue::Index(3.0)));
    assert!(
        lines(&text).contains(&"index = 3"),
        "a whole index is written without a fraction: {text:?}"
    );
}

// Why: the canvas keeps one draw list per figure and hands the painter the same `Arc` frame after frame, which is
// what lets the painter upload a figure once and draw it from its buffers thereafter; a list rebuilt every frame, or
// on a resize too small to change what the geometry is prepared for, would upload the figure every frame and make
// the window stutter under every resize. The geometry is flattened and the glyphs tessellated for the scale it was
// built at, so a window half again as large would show curves as polygons and text as lumps if the list were kept,
// and an edit changes the scene the list was built from; both must yield a new list, or the user would look at a
// stale figure. The headless harness has no graphics device, so nothing is drawn, but the list is built all the
// same.
#[test]
fn the_draw_list_is_kept_through_idle_frames_and_small_resizes_but_not_large_ones_or_edits() {
    let mut harness = app_harness(vec![(
        "flat.fig".to_owned(),
        figure_with(vec![axes_2d(2)], vec![]),
    )]);
    harness.run();
    let initial = harness.ctx.viewport_rect().size();
    let mut previous = harness
        .state()
        .draw_list(0)
        .expect("the first frame builds the draw list of the figure");

    // Each step follows the ones before it; a resize is a factor of the window's initial size.
    for (what, resize, kept) in [
        ("an idle frame", None, true),
        ("a resize of the window by 10 %", Some(1.1_f32), true),
        ("a resize of the window by 50 %", Some(1.5), false),
    ] {
        if let Some(factor) = resize {
            harness.set_size(initial * factor);
        }
        harness.run();
        let current = harness
            .state()
            .draw_list(0)
            .expect("the figure has a draw list after every frame");
        assert_eq!(
            Arc::ptr_eq(&previous, &current),
            kept,
            "after {what} the list is {}",
            if kept { "kept" } else { "rebuilt" }
        );
        previous = current;
    }

    record_limits(
        harness.state_mut().figure_state_mut(0).expect("one figure"),
        2,
        Dimension::X,
        manual(3.0, 4.0),
    );
    harness.run();
    let edited = harness
        .state()
        .draw_list(0)
        .expect("the figure has a draw list after the edit");
    assert!(
        !Arc::ptr_eq(&previous, &edited),
        "after an edit through figure_state_mut the list is rebuilt from the new scene"
    );
}

// ---------------------------------------------------------------------------------------------------------------
// Colourbars (stage 6 of the colourbar epic)
// ---------------------------------------------------------------------------------------------------------------

/// The colour scale of [`figure_with_centred_colourbar`].
const BAR_SCALE: NodeId = NodeId(10);

/// A figure of one cell holding nothing but a standing colourbar panel of a continuous scale of manual limits
/// [0, 10], centred, at a base font size of 60 points so that the bar, which is as thick as the font is large, is
/// wide on screen, and with its tick labels hidden so that the bar sits near the centre of its panel. The bar is long
/// along the height of the canvas, so the centre row of the canvas crosses it; where along that row it lies is found
/// by [`locate_bar`] rather than assumed.
fn figure_with_centred_colourbar() -> ironlab_ir::Figure {
    use ironlab_ir::{
        ColourScale, ColourScaleKind, ColourbarOrientation, ContinuousColourScale, Panel,
        PanelColourbar, PanelContent, PanelLocation, TickLabels,
    };
    ironlab_ir::Figure {
        id: NodeId(1),
        font_size_pt: 60.0,
        colour_scales: vec![ColourScale {
            id: BAR_SCALE,
            kind: ColourScaleKind::Continuous(ContinuousColourScale {
                limits: manual(0.0, 10.0),
                tick_labels: TickLabels {
                    visible: false,
                    ..TickLabels::default()
                },
                ..ContinuousColourScale::default()
            }),
            ..ColourScale::default()
        }],
        panels: vec![Panel {
            id: NodeId(20),
            cell: ironlab_ir::Cell::default(),
            align: PanelLocation::Centre,
            title: None,
            title_align: ironlab_ir::TitleAlign::Left,
            content: PanelContent::Colourbar(PanelColourbar {
                colour_scale: BAR_SCALE,
                orientation: ColourbarOrientation::Vertical,
                ..PanelColourbar::default()
            }),
        }],
        ..ironlab_ir::Figure::new()
    }
}

/// Sweeps the pointer along the centre row of the canvas and returns the first position at which the datatip reads
/// the scale, so that no test depends on where the layout of the window puts the bar.
fn locate_bar(harness: &mut Harness<'static, ViewerApp>) -> egui::Pos2 {
    (0..90)
        .map(|k| egui::pos2(5.0 + 10.0 * k as f32, CANVAS_CENTRE.y))
        .find(|&pos| {
            harness.hover_at(pos);
            harness.run();
            harness.run();
            harness.query_by_label_contains("value = ").is_some()
        })
        .expect("the centre row of the canvas crosses the bar")
}

fn bar_limits(state: &FigureState) -> ironlab_ir::Limits {
    state
        .figure()
        .colour_scale(BAR_SCALE)
        .and_then(|scale| scale.kind.limits())
        .expect("the scale has limits")
}

// Why: hovering a bar is tested in figure space and through the host-agnostic canvas, so what this proves is that
// the egui host forwards the hover to the canvas and shows the callout it answers: over the bar, the reading of the
// scale. Twin: `a_callout_over_a_bar_rings_a_value_and_outlines_a_band` in `crates/ironlab-canvas/tests/figure_canvas.rs`.
#[test]
fn hovering_over_a_colourbar_reads_the_scale() {
    let mut harness = app_harness(vec![(
        "bar.fig".to_owned(),
        figure_with_centred_colourbar(),
    )]);
    harness.run();

    let on_bar = locate_bar(&mut harness);
    assert!(
        harness.query_by_label_contains("value = ").is_some(),
        "the datatip reads the value of the scale under the pointer"
    );

    // The bar is about a hundred screen points wide, so a point two hundred to the side of where the sweep first met
    // it is in the canvas but off the bar.
    let beside = if on_bar.x > 450.0 {
        on_bar - egui::vec2(200.0, 0.0)
    } else {
        on_bar + egui::vec2(300.0, 0.0)
    };
    harness.hover_at(beside);
    harness.run();
    harness.run();
    assert!(
        harness.query_by_label_contains("value = ").is_none(),
        "nothing is read off the bar, at {beside:?} beside the bar at {on_bar:?}"
    );
}

// Why: the wheel over a bar zooms its scale, and the egui host must forward the wheel over a bar exactly as over a
// plot: the scale's limits narrow and become manual, in one step that the toolbar's Undo takes back. Twin:
// `the_wheel_and_a_drag_over_a_bar_zoom_and_pan_the_scale_through_the_fit` in
// `crates/ironlab-canvas/tests/figure_canvas.rs`.
#[test]
fn scrolling_over_a_colourbar_zooms_its_scale() {
    let mut harness = app_harness(vec![(
        "bar.fig".to_owned(),
        figure_with_centred_colourbar(),
    )]);
    harness.run();

    // A few points past where the sweep met the edge of the bar, so that the wheel is well over the bar.
    let on_bar = locate_bar(&mut harness) + egui::vec2(10.0, 0.0);
    harness.hover_at(on_bar);
    harness.run();
    harness.event(egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Line,
        delta: egui::vec2(0.0, 1.0),
        phase: egui::TouchPhase::Move,
        modifiers: egui::Modifiers::NONE,
    });
    // egui spreads the scroll over a few frames and hides the tooltip while it scrolls, and the datatip over the bar
    // then shows again (one frame to show it, one to size it), which is more frames than `run` allows.
    harness.run_steps(8);

    let state = harness.state().figure_state(0).expect("one figure");
    match bar_limits(state) {
        ironlab_ir::Limits::Manual { min, max } => assert!(
            min > 0.0 && max < 10.0,
            "the zoom is about a value inside the bar, so both limits move inwards: [{min}, {max}]"
        ),
        other => panic!("the scale is zoomed to manual limits, not {other:?}"),
    }
    assert!(state.can_undo(), "the zoom is a step of the history");
}
