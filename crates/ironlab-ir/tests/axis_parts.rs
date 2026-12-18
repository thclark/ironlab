//! The parts of an axis: its line, tick marks, tick labels and grid lines, each of which
//! holds its own `visible`; their defaults, their JSON and Protocol Buffers forms, their
//! property paths and their validation, on an axis and on a colour scale.

mod common;

use common::edits::{applied, path, set, tx};
use common::{FigureBuilder, continuous, named, single_line_figure};
use ironlab_ir::*;
use prost::Message;
use serde_json::{Value as JsonValue, json};

/// Explicit labels for two ticks.
fn names() -> TickLabelText {
    TickLabelText::Custom {
        labels: vec![Text::plain("first"), Text::new("$x_2$")],
    }
}

/// A figure with one continuous colour scale, which nothing shows or maps through.
fn scale_figure() -> (Figure, NodeId) {
    let mut b = FigureBuilder::new();
    let scale = b.colour_scale(continuous(
        named(ColourmapName::Viridis),
        Limits::Manual { min: 0.0, max: 1.0 },
    ));
    (b.build(), scale)
}

/// The tick labels of a continuous colour scale.
fn scale_labels(fig: &mut Figure, scale: NodeId) -> &mut TickLabels {
    let scale = fig
        .colour_scales
        .iter_mut()
        .find(|s| s.id == scale)
        .expect("the figure holds the scale");
    match &mut scale.kind {
        ColourScaleKind::Continuous(continuous) => &mut continuous.tick_labels,
        other => panic!("the scale is continuous, not {other:?}"),
    }
}

// Why: every axis drawn so far has a line, tick marks and level tick labels that state the
// tick values, and no grid, so those must be the defaults of the parts; any other default
// would change every existing chart.
#[test]
fn an_axis_draws_its_line_marks_and_level_automatic_labels_and_no_grid_by_default() {
    let axis = Axis::default();
    assert!(axis.line.visible);
    assert!(axis.tick_marks.visible);
    assert_eq!(
        axis.tick_labels,
        TickLabels {
            visible: true,
            text: TickLabelText::Auto,
            angle_deg: 0.0
        }
    );
    assert!(!axis.grid.visible);
    assert_eq!(AxisLine::default(), AxisLine { visible: true });
    assert_eq!(TickMarks::default(), TickMarks { visible: true });
    assert_eq!(GridLines::default(), GridLines { visible: false });
}

// Why: a figure that leaves every part at its default must not be cluttered with flags, so
// JSON omits each `visible` and the angle at their defaults, as it omits the visibility of
// the axis; the parts themselves are written, so that a reader finds where each belongs.
#[test]
fn json_omits_the_visibility_of_each_part_and_the_angle_at_their_defaults() {
    let (fig, _, _) = single_line_figure();
    let value: JsonValue = serde_json::from_str(&fig.to_json()).unwrap();
    for name in ["x", "y", "z"] {
        let axis = &value["axes"][0][name];
        assert_eq!(axis["line"], json!({}), "{name}");
        assert_eq!(axis["tick_marks"], json!({}), "{name}");
        assert_eq!(
            axis["tick_labels"],
            json!({"text": {"type": "auto"}}),
            "{name}"
        );
        assert_eq!(axis["grid"], json!({}), "{name}");
    }
}

// Why: a part that differs from its default is written by hand from the documented form,
// so each property is written under its own name inside its own part, and must read back
// there; custom labels are written as a variant with its properties beside its type.
#[test]
fn json_writes_each_part_that_differs_from_its_default_in_the_documented_form() {
    let (mut fig, _, _) = single_line_figure();
    let axes = &mut fig.axes[0];
    axes.x.line.visible = false;
    axes.x.tick_marks.visible = false;
    axes.x.grid.visible = true;
    axes.y.ticks = Ticks::Values(vec![1.0, 2.0]);
    axes.y.tick_labels = TickLabels {
        visible: false,
        text: names(),
        angle_deg: 45.0,
    };
    let text = fig.to_json();
    let value: JsonValue = serde_json::from_str(&text).unwrap();
    let written = &value["axes"][0];
    assert_eq!(written["x"]["line"], json!({"visible": false}));
    assert_eq!(written["x"]["tick_marks"], json!({"visible": false}));
    assert_eq!(written["x"]["grid"], json!({"visible": true}));
    assert_eq!(
        written["y"]["tick_labels"],
        json!({
            "visible": false,
            "text": {
                "type": "custom",
                "labels": [
                    {"content": "first", "interpreter": "none"},
                    {"content": "$x_2$", "interpreter": "latex"}
                ]
            },
            "angle_deg": 45.0
        })
    );
    assert_eq!(Figure::from_json(&text).expect("own output parses"), fig);
}

// Why: JSON written by hand, or by a writer that states only what it changes, leaves the
// visibilities and the angle out; each must then read as its default, and in particular an
// absent grid visibility as hidden and every other as visible.
#[test]
fn json_reads_an_absent_visibility_or_angle_as_its_default() {
    let read = |json: JsonValue| serde_json::from_value::<Axis>(json).expect("the axis reads");
    let axis = read(json!({
        "scale": "linear",
        "limits": {"type": "auto"},
        "reverse": false,
        "ticks": {"type": "auto"},
        "line": {},
        "tick_marks": {},
        "tick_labels": {"text": {"type": "auto"}},
        "grid": {},
        "label": null
    }));
    assert_eq!(axis, Axis::default());
}

// Why: hiding tick labels must not lose what they say, so that showing them again brings
// the same labels back; this is what distinguishes a hidden part from a removed one. It
// must hold in both file formats.
#[test]
fn hidden_custom_tick_labels_keep_their_texts_in_both_formats() {
    let (mut fig, _, _) = single_line_figure();
    fig.axes[0].y.ticks = Ticks::Values(vec![1.0, 2.0]);
    fig.axes[0].y.tick_labels = TickLabels {
        visible: false,
        text: names(),
        angle_deg: 0.0,
    };
    assert_eq!(fig.validate().errors, vec![]);
    for restored in [
        Figure::from_json(&fig.to_json()).unwrap(),
        Figure::from_protobuf(&fig.to_protobuf()).unwrap(),
    ] {
        assert_eq!(restored.axes[0].y.tick_labels.text, names());
        assert!(!restored.axes[0].y.tick_labels.visible);
        assert_eq!(restored, fig);
    }
}

// Why: explicit labels are paired with tick values by position whether or not they are
// drawn, because showing them again must give a valid figure; hidden labels that do not
// match their ticks are therefore the same error as visible ones.
#[test]
fn hidden_custom_tick_labels_must_still_name_explicit_tick_values_one_by_one() {
    let (mut fig, axes, _) = single_line_figure();
    fig.axes[0].y.tick_labels = TickLabels {
        visible: false,
        text: names(),
        angle_deg: 0.0,
    };
    let report = fig.validate();
    assert!(
        report
            .errors
            .iter()
            .any(|issue| issue.kind == IssueKind::InvalidTickLabels && issue.node == Some(axes)),
        "{report:?}"
    );
    fig.axes[0].y.ticks = Ticks::Values(vec![1.0, 2.0]);
    assert_eq!(fig.validate().errors, vec![]);
}

// Why: the binary format must carry every part of every axis, each with its own values, so
// that hiding the line of x hides neither its marks nor the line of y, and the encoder must
// write every visibility, so that a reader in another language need not know the defaults.
#[test]
fn every_part_of_each_axis_survives_the_binary_format() {
    let (mut fig, _, _) = single_line_figure();
    let axes = &mut fig.axes[0];
    axes.x.line.visible = false;
    axes.y.tick_marks.visible = false;
    axes.z.grid.visible = true;
    axes.x.ticks = Ticks::Values(vec![1.0, 2.0]);
    axes.x.tick_labels = TickLabels {
        visible: false,
        text: names(),
        angle_deg: -30.0,
    };
    let wire_figure = wire::Figure::from(&fig);
    let written = &wire_figure.axes[0];
    let visibilities: Vec<[Option<bool>; 4]> = [&written.x, &written.y, &written.z]
        .into_iter()
        .map(|axis| {
            let axis = axis.as_ref().expect("the encoder writes every axis");
            [
                axis.line.as_ref().and_then(|part| part.visible),
                axis.tick_marks.as_ref().and_then(|part| part.visible),
                axis.tick_labels.as_ref().and_then(|part| part.visible),
                axis.grid.as_ref().and_then(|part| part.visible),
            ]
        })
        .collect();
    assert_eq!(
        visibilities,
        [
            [Some(false), Some(true), Some(false), Some(false)],
            [Some(true), Some(false), Some(true), Some(false)],
            [Some(true), Some(true), Some(true), Some(true)],
        ]
    );
    let labels = written.x.as_ref().unwrap().tick_labels.as_ref().unwrap();
    assert_eq!(labels.angle_deg, Some(-30.0));
    assert_eq!(Figure::from_protobuf(&fig.to_protobuf()).unwrap(), fig);
}

// Why: proto3 reads an absent boolean as false, so a reader that took the wire value at
// face value would hide the line, the marks and the labels of every axis written by a
// client that leaves them out. An absent part, and a part without its visibility, must
// decode as the default of that part: visible, or hidden for grid lines.
#[test]
fn an_absent_part_or_visibility_decodes_as_the_default_of_the_part() {
    let (fig, _, _) = single_line_figure();
    let mut without_parts = wire::Figure::from(&fig);
    let mut without_visibilities = wire::Figure::from(&fig);
    for axis in {
        let axes = &mut without_parts.axes[0];
        [&mut axes.x, &mut axes.y, &mut axes.z]
    } {
        let axis = axis.as_mut().expect("the encoder writes every axis");
        axis.line = None;
        axis.tick_marks = None;
        axis.tick_labels = None;
        axis.grid = None;
    }
    for axis in {
        let axes = &mut without_visibilities.axes[0];
        [&mut axes.x, &mut axes.y, &mut axes.z]
    } {
        let axis = axis.as_mut().expect("the encoder writes every axis");
        axis.line = Some(wire::AxisLine { visible: None });
        axis.tick_marks = Some(wire::TickMarks { visible: None });
        axis.tick_labels = Some(wire::TickLabels {
            visible: None,
            text: None,
            angle_deg: None,
        });
        axis.grid = Some(wire::GridLines { visible: None });
    }
    for wire_figure in [without_parts, without_visibilities] {
        let decoded = Figure::from_protobuf(&wire_figure.encode_to_vec()).unwrap();
        assert_eq!(decoded, fig);
    }
}

// Why: the viewer hides and shows each part by its path, and offers undo, so each part
// must be read and set by its own path, a whole part must be settable at once, and the
// inverse must restore the figure exactly, custom label texts included.
#[test]
fn each_part_is_set_by_its_path_and_the_inverse_restores_it() {
    let (mut fig, axes, _) = single_line_figure();
    fig.axes[0].x.ticks = Ticks::Values(vec![1.0, 2.0]);
    fig.axes[0].x.tick_labels.text = names();
    let (edited, inverse) = applied(
        &fig,
        &tx([
            set(axes, "x.line.visible", Value::Bool(false)),
            set(axes, "x.tick_marks.visible", Value::Bool(false)),
            set(axes, "x.tick_labels.visible", Value::Bool(false)),
            set(axes, "x.tick_labels.angle_deg", Value::Double(60.0)),
            set(axes, "x.grid.visible", Value::Bool(true)),
            set(
                axes,
                "y.tick_marks",
                Value::TickMarks(TickMarks { visible: false }),
            ),
            set(
                axes,
                "y.grid",
                Value::GridLines(GridLines { visible: true }),
            ),
            set(axes, "y.line", Value::AxisLine(AxisLine { visible: false })),
        ]),
    )
    .unwrap();
    let mut expected = fig.clone();
    let e = &mut expected.axes[0];
    e.x.line.visible = false;
    e.x.tick_marks.visible = false;
    e.x.tick_labels.visible = false;
    e.x.tick_labels.angle_deg = 60.0;
    e.x.grid.visible = true;
    e.y.tick_marks.visible = false;
    e.y.grid.visible = true;
    e.y.line.visible = false;
    assert_eq!(edited, expected);
    assert_eq!(
        edited.get(axes, &path("x.tick_labels.text")).unwrap(),
        Value::TickLabelText(names()),
        "hidden labels keep their texts"
    );
    assert_eq!(
        edited
            .get(axes, &path("x.tick_labels.text.labels"))
            .unwrap(),
        Value::Texts(vec![Text::plain("first"), Text::new("$x_2$")])
    );
    assert_eq!(
        edited.get(axes, &path("x.tick_labels")).unwrap(),
        Value::TickLabels(TickLabels {
            visible: false,
            text: names(),
            angle_deg: 60.0
        })
    );
    let (restored, _) = applied(&edited, &inverse).unwrap();
    assert_eq!(restored, fig);

    // Showing the labels again brings back the texts they kept.
    let (shown, _) = applied(
        &edited,
        &tx([set(axes, "x.tick_labels.visible", Value::Bool(true))]),
    )
    .unwrap();
    assert_eq!(shown.axes[0].x.tick_labels.text, names());
    assert!(shown.axes[0].x.tick_labels.visible);
}

// Why: the properties that the parts replaced must not linger, or a client could keep
// setting an angle beside the axis or a grid flag and believe it had effect: the old path
// of the angle names nothing, and the grid, now a part, refuses a bare flag.
#[test]
fn the_properties_that_the_parts_replaced_cannot_be_set() {
    let (fig, axes, _) = single_line_figure();
    let result = applied(
        &fig,
        &tx([set(axes, "x.tick_label_angle", Value::Double(30.0))]),
    );
    assert!(
        matches!(result, Err(EditError::UnknownPath { .. })),
        "{result:?}"
    );
    let result = applied(&fig, &tx([set(axes, "x.grid", Value::Bool(true))]));
    assert!(
        matches!(result, Err(EditError::TypeMismatch { .. })),
        "{result:?}"
    );
}

// Why: a colour scale holds the same tick labels as an axis, so a colourbar hides its
// labels by `visible` and keeps their texts; its paths and both formats must carry the
// structure as they do for an axis.
#[test]
fn a_colour_scale_holds_the_same_tick_labels_as_an_axis() {
    let (mut fig, scale) = scale_figure();
    let (edited, inverse) = applied(
        &fig,
        &tx([
            set(
                scale,
                "kind.continuous.ticks",
                Value::Ticks(Ticks::Values(vec![0.0, 1.0])),
            ),
            set(
                scale,
                "kind.continuous.tick_labels.text",
                Value::TickLabelText(names()),
            ),
            set(
                scale,
                "kind.continuous.tick_labels.visible",
                Value::Bool(false),
            ),
        ]),
    )
    .unwrap();
    let labels = scale_labels(&mut fig, scale);
    labels.visible = false;
    labels.text = names();
    let mut expected = fig.clone();
    match &mut expected.colour_scales[0].kind {
        ColourScaleKind::Continuous(continuous) => {
            continuous.ticks = Ticks::Values(vec![0.0, 1.0]);
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(edited, expected);
    assert_eq!(edited.validate().errors, vec![]);
    assert_eq!(Figure::from_json(&edited.to_json()).unwrap(), edited);
    assert_eq!(
        Figure::from_protobuf(&edited.to_protobuf()).unwrap(),
        edited
    );
    let value: JsonValue = serde_json::from_str(&edited.to_json()).unwrap();
    let written = &value["colour_scales"][0]["kind"]["tick_labels"];
    assert_eq!(written["visible"], json!(false));
    assert_eq!(written["text"]["type"], json!("custom"));
    assert!(written.get("angle_deg").is_none(), "{written}");
    let (restored, _) = applied(&edited, &inverse).unwrap();
    assert_eq!(
        scale_labels(&mut restored.clone(), scale).text,
        TickLabelText::Auto
    );
}

// Why: a colourbar draws its tick labels level, so an angle set on the tick labels of a
// colour scale changes nothing. The author must be told, as for the angle of a
// three-dimensional axis, and the figure must still be valid, because it is drawn.
#[test]
fn a_tick_label_angle_on_a_colour_scale_is_a_warning() {
    let (mut fig, scale) = scale_figure();
    let ignored = |fig: &Figure| {
        fig.validate()
            .warnings
            .iter()
            .filter(|issue| {
                issue.kind == IssueKind::TickLabelAngleIgnored && issue.node == Some(scale)
            })
            .count()
    };
    assert_eq!(ignored(&fig), 0, "a level angle is not reported");
    scale_labels(&mut fig, scale).angle_deg = 45.0;
    let report = fig.validate();
    assert_eq!(report.errors, vec![], "the figure is still drawn");
    assert_eq!(ignored(&fig), 1, "{report:?}");
    let message = &report
        .warnings
        .iter()
        .find(|issue| issue.kind == IssueKind::TickLabelAngleIgnored)
        .unwrap()
        .message;
    assert!(
        message.contains("45") && message.contains("colour"),
        "{message}"
    );
}
