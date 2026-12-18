//! Frames, keys and the visibility of panels, inside legends and inside colourbars: a frame
//! holds its visibility, a key holds its visibility and its label, and a panel, a legend
//! inside a plot area and a colourbar inside a plot area can each be hidden while keeping
//! everything they hold. This file covers their defaults, their JSON and Protocol Buffers
//! forms, their property paths and what validation says of a hidden panel.

mod common;

use common::edits::{applied, path, set, tx};
use common::{legend_panel, out_of_range, single_line_figure};
use ironlab_ir::*;
use prost::Message;
use serde_json::{Value as JsonValue, json};

/// A figure of one row and two columns: an axes that holds a line, an inside legend and an
/// inside colourbar of a continuous scale, and a legend panel beside it that no axes names.
///
/// Returns the figure, the axes, the panel and the scale.
fn fixture() -> (Figure, NodeId, NodeId, NodeId) {
    let (mut fig, axes, _) = single_line_figure();
    fig.layout.cols = 2;
    let scale = NodeId(500);
    fig.colour_scales.push(ColourScale {
        id: scale,
        ..ColourScale::default()
    });
    let panel = NodeId(501);
    fig.panels.push(legend_panel(
        panel,
        Cell {
            row: 0,
            col: 1,
            ..Cell::default()
        },
    ));
    let ax = fig.axes_mut(axes).unwrap();
    ax.legend = Some(Legend::Inside(InsideLegend::default()));
    ax.colourbar = Some(InsideColourbar {
        colour_scale: scale,
        ..InsideColourbar::default()
    });
    (fig, axes, panel, scale)
}

/// Returns the inside legend of the first axes of a figure.
fn inside_legend(fig: &Figure) -> &InsideLegend {
    match &fig.axes[0].legend {
        Some(Legend::Inside(inside)) => inside,
        other => panic!("the axes holds an inside legend: {other:?}"),
    }
}

/// [`fixture`] with the frame of the axes, of the inside legend and of the panel legend
/// hidden; the inside legend, the inside colourbar and the panel hidden; and the key of
/// non-finite values shown with a label.
fn all_changed() -> Figure {
    let (mut fig, axes, panel, scale) = fixture();
    let ax = fig.axes_mut(axes).unwrap();
    ax.frame.visible = false;
    ax.colourbar.as_mut().unwrap().visible = false;
    let Some(Legend::Inside(inside)) = &mut ax.legend else {
        unreachable!()
    };
    inside.visible = false;
    inside.frame.visible = false;
    let panel = fig.panel_mut(panel).unwrap();
    panel.visible = false;
    let PanelContent::Legend(legend) = &mut panel.content else {
        unreachable!()
    };
    legend.frame.visible = false;
    fig.colour_scale_mut(scale).unwrap().non_finite.key = Key {
        visible: true,
        label: Some(Text::plain("missing")),
    };
    fig
}

// Why: every axes and legend drawn so far has its frame, no colourbar draws a key unless
// asked, and every panel, legend and colourbar that exists is drawn, so those must be what
// the new parts are by default.
#[test]
fn frames_are_visible_keys_are_hidden_and_nodes_are_visible_by_default() {
    assert_eq!(Frame::default(), Frame { visible: true });
    assert_eq!(
        Key::default(),
        Key {
            visible: false,
            label: None
        }
    );
    assert!(Axes::default().frame.visible);
    assert!(InsideLegend::default().visible);
    assert!(InsideLegend::default().frame.visible);
    assert!(PanelLegend::default().frame.visible);
    assert!(InsideColourbar::default().visible);
    assert_eq!(out_of_range(OutOfRange::Clamp).key, Key::default());
    assert_eq!(
        ColourScaleOutOfRange::new(OutOfRange::Strict).key,
        Key::default()
    );
}

// Why: a figure that hides nothing must not be cluttered with flags, so JSON omits a
// `visible` that has its default (true for a frame, a panel, a legend and a colourbar;
// false for a key) and reads its absence as that default.
#[test]
fn json_omits_a_visibility_at_its_default_and_reads_its_absence_as_the_default() {
    let (fig, ..) = fixture();
    let value: JsonValue = serde_json::from_str(&fig.to_json()).unwrap();
    let axes = &value["axes"][0];
    assert_eq!(axes["frame"], json!({}));
    assert_eq!(axes["legend"]["frame"], json!({}));
    assert!(axes["legend"].get("visible").is_none());
    assert!(axes["colourbar"].get("visible").is_none());
    let panel = &value["panels"][0];
    assert!(panel.get("visible").is_none());
    assert_eq!(panel["location"], json!("centre"));
    assert_eq!(panel["content"]["frame"], json!({}));
    assert_eq!(
        value["colour_scales"][0]["non_finite"]["key"],
        json!({ "label": null })
    );
    assert_eq!(Figure::from_json(&value.to_string()).unwrap(), fig);

    let changed = all_changed();
    let value: JsonValue = serde_json::from_str(&changed.to_json()).unwrap();
    let axes = &value["axes"][0];
    assert_eq!(axes["frame"], json!({ "visible": false }));
    assert_eq!(axes["legend"]["frame"], json!({ "visible": false }));
    assert_eq!(axes["legend"]["visible"], json!(false));
    assert_eq!(axes["colourbar"]["visible"], json!(false));
    assert_eq!(value["panels"][0]["visible"], json!(false));
    assert_eq!(
        value["panels"][0]["content"]["frame"],
        json!({ "visible": false })
    );
    assert_eq!(
        value["colour_scales"][0]["non_finite"]["key"],
        json!({
            "visible": true,
            "label": { "content": "missing", "interpreter": "none" }
        })
    );
}

// Why: the properties that the parts replaced are gone from the file format, so a document
// that still writes one must not be read as if it had said nothing about a frame or a key.
#[test]
fn json_no_longer_writes_the_replaced_properties() {
    let value: JsonValue = serde_json::from_str(&all_changed().to_json()).unwrap();
    let axes = &value["axes"][0];
    assert!(axes.get("box").is_none());
    assert!(axes["legend"].get("boxed").is_none());
    let panel = &value["panels"][0];
    assert!(panel.get("align").is_none());
    assert!(panel["content"].get("boxed").is_none());
    let category = &value["colour_scales"][0]["non_finite"];
    assert!(category.get("show_key").is_none());
    assert!(category.get("label").is_none());
}

// Why: hiding must not lose what a hidden thing holds, or showing it again could not bring
// it back; that is what distinguishes a hidden legend, colourbar or panel from a removed
// one, and a hidden key from one that never had a label. It must hold in both formats.
#[test]
fn hidden_parts_keep_their_content_through_both_formats() {
    let fig = all_changed();
    assert_eq!(fig.validate().errors, vec![]);
    for restored in [
        Figure::from_json(&fig.to_json()).unwrap(),
        Figure::from_protobuf(&fig.to_protobuf()).unwrap(),
    ] {
        assert_eq!(restored, fig);
        let inside = inside_legend(&restored);
        assert!(!inside.visible && !inside.frame.visible);
        assert_eq!(inside.location, LegendLocation::NorthEast);
        let bar = restored.axes[0].colourbar.unwrap();
        assert!(!bar.visible);
        assert_eq!(bar.colour_scale, NodeId(500));
        assert!(!restored.panels[0].visible);
        assert_eq!(
            restored.colour_scales[0].non_finite.key,
            Key {
                visible: true,
                label: Some(Text::plain("missing"))
            }
        );
    }
    // A hidden key keeps its label, in both formats.
    let mut hidden_key = fig.clone();
    hidden_key.colour_scales[0].non_finite.key.visible = false;
    for restored in [
        Figure::from_json(&hidden_key.to_json()).unwrap(),
        Figure::from_protobuf(&hidden_key.to_protobuf()).unwrap(),
    ] {
        assert_eq!(
            restored.colour_scales[0].non_finite.key,
            Key {
                visible: false,
                label: Some(Text::plain("missing"))
            }
        );
    }
}

// Why: proto3 reads an absent boolean as false, so a reader that took the wire value at
// face value would hide every frame, panel, legend and colourbar written by a client that
// leaves the visibility out; an absent visibility must mean the default of the part, which
// is visible for all of them and hidden for a key.
#[test]
fn an_absent_visibility_or_part_decodes_as_its_default() {
    let (fig, ..) = fixture();
    let mut wire_figure = wire::Figure::from(&fig);
    let axes = &mut wire_figure.axes[0];
    assert_eq!(axes.frame.as_ref().unwrap().visible, Some(true));
    axes.frame = None;
    let colourbar = axes.colourbar.as_mut().unwrap();
    assert_eq!(colourbar.visible, Some(true));
    colourbar.visible = None;
    let Some(wire::LegendKind::Inside(inside)) = axes.legend.as_mut().unwrap().kind.as_mut() else {
        panic!("the encoder writes the inside legend");
    };
    let inside = inside.inside.as_mut().unwrap();
    assert_eq!(inside.visible, Some(true));
    inside.visible = None;
    inside.frame = Some(wire::Frame { visible: None });
    let panel = &mut wire_figure.panels[0];
    assert_eq!(panel.visible, Some(true));
    panel.visible = None;
    let Some(wire::PanelContentKind::Legend(content)) =
        panel.content.as_mut().unwrap().kind.as_mut()
    else {
        panic!("the encoder writes the panel legend");
    };
    content.legend.as_mut().unwrap().frame = None;
    let category = wire_figure.colour_scales[0].non_finite.as_mut().unwrap();
    assert_eq!(category.key.as_ref().unwrap().visible, Some(false));
    category.key = None;
    assert_eq!(
        Figure::from_protobuf(&wire_figure.encode_to_vec()).unwrap(),
        fig
    );
}

// Why: the registry is what the viewer's inspector lists, so a hidden panel, legend or
// colourbar can be shown again only if its visibility is listed, and a frame and a key
// must be listed as parts with their fields below them, in place of the flags they
// replaced.
#[test]
fn the_registry_lists_the_new_parts_and_not_the_properties_they_replaced() {
    let listed = |kind: NodeKind| -> Vec<(String, ValueType, bool)> {
        properties(kind)
            .into_iter()
            .map(|p| (p.path.to_string(), p.value_type, p.optional))
            .collect()
    };
    let has = |all: &[(String, ValueType, bool)], at: &str, value_type: ValueType, optional| {
        assert!(
            all.iter()
                .any(|(p, t, o)| p == at && *t == value_type && *o == optional),
            "{at} as {value_type:?}"
        );
    };
    let lacks = |all: &[(String, ValueType, bool)], at: &str| {
        assert!(all.iter().all(|(p, ..)| p != at), "{at} is still listed");
    };

    let axes = listed(NodeKind::Axes);
    has(&axes, "frame", ValueType::Frame, false);
    has(&axes, "frame.visible", ValueType::Bool, false);
    has(&axes, "legend.inside.visible", ValueType::Bool, false);
    has(&axes, "legend.inside.frame", ValueType::Frame, false);
    has(&axes, "legend.inside.frame.visible", ValueType::Bool, false);
    has(&axes, "colourbar.visible", ValueType::Bool, false);
    lacks(&axes, "box");
    lacks(&axes, "legend.inside.boxed");

    let panel = listed(NodeKind::Panel);
    has(&panel, "visible", ValueType::Bool, false);
    has(&panel, "location", ValueType::PanelLocation, false);
    has(&panel, "content.legend.frame", ValueType::Frame, false);
    has(
        &panel,
        "content.legend.frame.visible",
        ValueType::Bool,
        false,
    );
    lacks(&panel, "align");
    lacks(&panel, "content.legend.boxed");

    let scale = listed(NodeKind::ColourScale);
    for category in [
        "non_finite",
        "kind.continuous.below",
        "kind.continuous.above",
        "kind.discrete.below",
        "kind.discrete.above",
        "kind.indexed.outside",
        "kind.categorical.outside",
    ] {
        has(&scale, &format!("{category}.key"), ValueType::Key, false);
        has(
            &scale,
            &format!("{category}.key.visible"),
            ValueType::Bool,
            false,
        );
        has(
            &scale,
            &format!("{category}.key.label"),
            ValueType::Text,
            true,
        );
        lacks(&scale, &format!("{category}.show_key"));
        lacks(&scale, &format!("{category}.label"));
    }
}

// Why: the viewer hides and shows by path and offers undo, so each new property must be
// read and set by its own path, hiding must change nothing else, and the inverse must
// restore the figure exactly.
#[test]
fn each_new_property_is_set_by_its_path_and_undone() {
    let (fig, axes, panel, scale) = fixture();
    let label = Text::plain("missing");
    let edits = tx([
        set(axes, "frame.visible", Value::Bool(false)),
        set(axes, "legend.inside.visible", Value::Bool(false)),
        set(axes, "legend.inside.frame.visible", Value::Bool(false)),
        set(axes, "colourbar.visible", Value::Bool(false)),
        set(panel, "visible", Value::Bool(false)),
        set(
            panel,
            "location",
            Value::PanelLocation(PanelLocation::NorthWest),
        ),
        set(panel, "content.legend.frame.visible", Value::Bool(false)),
        set(scale, "non_finite.key.visible", Value::Bool(true)),
        set(scale, "non_finite.key.label", Value::Text(label.clone())),
    ]);
    let (edited, inverse) = applied(&fig, &edits).unwrap();

    let mut expected = all_changed();
    expected.panels[0].location = PanelLocation::NorthWest;
    assert_eq!(edited, expected);
    assert_eq!(
        edited.get(axes, &path("frame")).unwrap(),
        Value::Frame(Frame { visible: false })
    );
    assert_eq!(
        edited.get(axes, &path("colourbar.visible")).unwrap(),
        Value::Bool(false)
    );
    assert_eq!(
        edited.get(panel, &path("visible")).unwrap(),
        Value::Bool(false)
    );
    assert_eq!(
        edited.get(scale, &path("non_finite.key")).unwrap(),
        Value::Key(Key {
            visible: true,
            label: Some(label.clone())
        })
    );
    assert_eq!(applied(&edited, &inverse).unwrap().0, fig);

    // Hiding the key again keeps its label, and unsetting the label keeps the visibility.
    let (hidden, _) = applied(
        &edited,
        &tx([set(scale, "non_finite.key.visible", Value::Bool(false))]),
    )
    .unwrap();
    assert_eq!(
        hidden.colour_scales[0].non_finite.key,
        Key {
            visible: false,
            label: Some(label)
        }
    );
    let (unlabelled, _) = applied(
        &edited,
        &tx([set(scale, "non_finite.key.label", Value::Unset)]),
    )
    .unwrap();
    assert_eq!(
        unlabelled.colour_scales[0].non_finite.key,
        Key {
            visible: true,
            label: None
        }
    );
}

// Why: a frame and a key are parts, so one edit can set a whole one, and a client that
// still sends the flags and paths that they replaced must be told, not have its edit
// silently accepted.
#[test]
fn whole_parts_are_set_and_the_replaced_properties_cannot_be() {
    let (fig, axes, panel, scale) = fixture();
    let key = Key {
        visible: true,
        label: Some(Text::new("$> 40$")),
    };
    let (edited, inverse) = applied(
        &fig,
        &tx([
            set(axes, "frame", Value::Frame(Frame { visible: false })),
            set(
                panel,
                "content.legend.frame",
                Value::Frame(Frame { visible: false }),
            ),
            set(scale, "kind.continuous.above.key", Value::Key(key.clone())),
        ]),
    )
    .unwrap();
    assert!(!edited.axes[0].frame.visible);
    let ColourScaleKind::Continuous(kind) = &edited.colour_scales[0].kind else {
        panic!("the scale is continuous");
    };
    assert_eq!(kind.above.key, key);
    assert_eq!(applied(&edited, &inverse).unwrap().0, fig);

    for (node, at, value) in [
        (axes, "box", Value::Bool(false)),
        (axes, "frame", Value::Bool(false)),
        (axes, "legend.inside.boxed", Value::Bool(false)),
        (panel, "content.legend.boxed", Value::Bool(false)),
        (
            panel,
            "align",
            Value::PanelLocation(PanelLocation::NorthWest),
        ),
        (scale, "non_finite.show_key", Value::Bool(true)),
        (scale, "non_finite.label", Value::Text(Text::plain("t"))),
        (scale, "non_finite.key", Value::Bool(true)),
    ] {
        assert!(
            applied(&fig, &tx([set(node, at, value)])).is_err(),
            "{at} is refused"
        );
    }
}

// Why: a frame and a key travel in transactions between a client and the viewer, so each
// must survive the JSON and the binary form of an edit.
#[test]
fn frame_and_key_values_survive_both_forms_of_a_transaction() {
    let (_, axes, panel, scale) = fixture();
    let transaction = tx([
        set(axes, "frame", Value::Frame(Frame { visible: false })),
        set(
            panel,
            "content.legend.frame",
            Value::Frame(Frame { visible: true }),
        ),
        set(
            scale,
            "non_finite.key",
            Value::Key(Key {
                visible: true,
                label: Some(Text::new("$\\varnothing$")),
            }),
        ),
        set(
            scale,
            "kind.continuous.below.key",
            Value::Key(Key::default()),
        ),
        set(panel, "visible", Value::Bool(false)),
    ]);
    assert_eq!(
        Transaction::from_json(&transaction.to_json()).unwrap(),
        transaction
    );
    assert_eq!(
        Transaction::from_protobuf(&transaction.to_protobuf()).unwrap(),
        transaction
    );
}

// Why: a hidden panel still exists, so an axes that lists its entries in it must stay
// valid, and showing the panel again must need no repair of the figure. A panel that the
// user has hidden draws nothing by choice, so validation must not warn that it has
// nothing to draw, as it does for a visible panel that no axes names.
#[test]
fn a_hidden_panel_is_still_named_by_axes_and_is_not_warned_about() {
    let (mut fig, axes, panel, _) = fixture();
    let nothing_to_draw = |fig: &Figure| -> Vec<NodeId> {
        fig.validate()
            .warnings
            .iter()
            .filter(|issue| issue.kind == IssueKind::NothingToDraw)
            .filter_map(|issue| issue.node)
            .collect()
    };
    assert_eq!(nothing_to_draw(&fig), [panel], "a visible, unnamed panel");
    fig.panel_mut(panel).unwrap().visible = false;
    assert_eq!(nothing_to_draw(&fig), []);

    fig.axes_mut(axes).unwrap().legend = Some(Legend::Panel(panel));
    let report = fig.validate();
    assert_eq!(report.errors, vec![]);
    assert_eq!(nothing_to_draw(&fig), []);
}

// Why: what a hidden panel, legend or colourbar holds is kept so that it can be shown
// again, so it must still be checked: an error hidden with its part would surface only
// when the part is shown.
#[test]
fn what_a_hidden_part_holds_is_still_validated() {
    let (mut fig, axes, panel, _) = fixture();
    let ax = fig.axes_mut(axes).unwrap();
    ax.colourbar = Some(InsideColourbar {
        visible: false,
        colour_scale: NodeId(9_999),
        ..InsideColourbar::default()
    });
    ax.legend = Some(Legend::Inside(InsideLegend {
        visible: false,
        entries: LegendEntries::Explicit(vec![LegendItem::artist(NodeId(9_998))]),
        ..InsideLegend::default()
    }));
    let hidden = fig.panel_mut(panel).unwrap();
    hidden.visible = false;
    hidden.cell.col = 7;
    let report = fig.validate();
    let reported: Vec<Option<NodeId>> = report.errors.iter().map(|issue| issue.node).collect();
    assert!(reported.contains(&Some(axes)), "{report:?}");
    assert!(reported.contains(&Some(panel)), "{report:?}");
    assert!(report.errors.len() >= 3, "{report:?}");
}

// Why: step 8 let a label be hidden, so an explicit legend item can now name an artist
// whose label exists and is not drawn; the warning must not tell the user that such an
// artist has no label.
#[test]
fn an_unnamed_legend_item_is_explained_for_an_absent_and_a_hidden_label_alike() {
    let (fig, axes, line) = single_line_figure();
    let message = |label: Value| {
        let (mut fig, _) = applied(&fig, &tx([set(line, "label", label)])).unwrap();
        fig.axes_mut(axes).unwrap().legend = Some(Legend::Inside(InsideLegend {
            entries: LegendEntries::Explicit(vec![LegendItem::artist(line)]),
            ..InsideLegend::default()
        }));
        let report = fig.validate();
        let issue = report
            .warnings
            .iter()
            .find(|issue| issue.kind == IssueKind::UnnamedLegendItem)
            .expect("the item is reported");
        issue.message.clone()
    };
    let hidden = message(Value::Label(Label::new("run 1").hidden()));
    let absent = message(Value::Unset);
    assert_eq!(hidden, absent);
    assert!(hidden.contains("no visible label"), "{hidden}");
}
