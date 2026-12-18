//! Titles and labels as parts: a title holds its visibility, its text and its alignment,
//! and a label holds its visibility and its text. This file covers their defaults, their
//! JSON and Protocol Buffers forms, their property paths, and the two readings of an
//! artist's label: the name of the artist and the text that is drawn.

mod common;

use common::edits::{applied, artist_ids, axes_ids, path, set, tx};
use common::{find_axes, kitchen_sink_figure, single_line_figure};
use ironlab_ir::*;
use prost::Message;
use serde_json::{Value as JsonValue, json};

/// A hidden, right-aligned title that says `text`.
fn hidden_title(text: &str) -> Title {
    Title::new(Text::plain(text))
        .with_align(TitleAlign::Right)
        .hidden()
}

/// A hidden label that says `text`.
fn hidden_label(text: &str) -> Label {
    Label::new(Text::plain(text)).hidden()
}

/// The kitchen-sink figure with a hidden title on the figure and on every axes, panel and
/// colour scale, and a hidden label on every axis and every artist, each with a text of
/// its own.
fn all_hidden() -> Figure {
    let mut fig = kitchen_sink_figure();
    fig.title = Some(hidden_title("figure"));
    for (i, axes) in fig.axes.iter_mut().enumerate() {
        axes.title = Some(hidden_title(&format!("axes {i}")));
        axes.x.label = Some(hidden_label(&format!("x {i}")));
        axes.y.label = Some(hidden_label(&format!("y {i}")));
        axes.z.label = Some(hidden_label(&format!("z {i}")));
    }
    for (i, panel) in fig.panels.iter_mut().enumerate() {
        panel.title = Some(hidden_title(&format!("panel {i}")));
    }
    for (i, scale) in fig.colour_scales.iter_mut().enumerate() {
        scale.title = Some(hidden_title(&format!("scale {i}")));
    }
    let edits: Vec<Edit> = axes_ids(&fig)
        .into_iter()
        .flat_map(|axes| artist_ids(&fig, axes))
        .map(|artist| {
            set(
                artist,
                "label",
                Value::Label(hidden_label(&format!("artist {artist}"))),
            )
        })
        .collect();
    assert!(!edits.is_empty());
    applied(&fig, &tx(edits)).unwrap().0
}

// Why: every title and label drawn so far is visible, and an axes or figure title is
// centred, so those must be what a new title and a new label are; a panel aligns its
// title on the left, which the panel states as the alignment of a new title of its own.
#[test]
fn a_new_title_is_visible_and_centred_and_a_new_label_is_visible() {
    let title = Title::new("Drag");
    assert!(title.visible);
    assert_eq!(title.text, Text::new("Drag"));
    assert_eq!(title.align, TitleAlign::Centre);
    assert_eq!(Title::default().align, TitleAlign::Centre);
    assert!(Title::default().visible);
    assert_eq!(Panel::TITLE_ALIGN, TitleAlign::Left);
    let label = Label::new("run 1");
    assert!(label.visible);
    assert_eq!(label.text, Text::new("run 1"));
    assert!(Label::default().visible);
}

// Why: a hidden part differs from an absent one only in that it keeps what it says, so
// hiding must change the visibility and nothing else, and the text that is drawn must be
// that of a visible part alone.
#[test]
fn hiding_a_title_or_a_label_keeps_its_text_and_alignment_and_draws_no_text() {
    let title = Title::new("Drag").with_align(TitleAlign::Right);
    let hidden = title.clone().hidden();
    assert_eq!(
        hidden,
        Title {
            visible: false,
            ..title.clone()
        }
    );
    assert_eq!(title.shown_text(), Some(&Text::new("Drag")));
    assert_eq!(hidden.shown_text(), None);
    let label = Label::new("run 1");
    let hidden = label.clone().hidden();
    assert_eq!(
        hidden,
        Label {
            visible: false,
            text: Text::new("run 1")
        }
    );
    assert_eq!(label.shown_text(), Some(&Text::new("run 1")));
    assert_eq!(hidden.shown_text(), None);
}

// Why: a figure that hides nothing must not be cluttered with flags, so JSON omits
// `visible` when it is true and reads its absence as true. The alignment of a title is
// always written, because its value for a new title differs between kinds of node and a
// reader must not have to know which node it is reading.
#[test]
fn json_omits_a_true_visibility_and_always_writes_the_alignment() {
    let text = json!({ "content": "Drag", "interpreter": "latex" });
    assert_eq!(
        serde_json::to_value(Title::new("Drag")).unwrap(),
        json!({ "text": text, "align": "centre" })
    );
    assert_eq!(
        serde_json::to_value(Title::new("Drag").with_align(TitleAlign::Left).hidden()).unwrap(),
        json!({ "visible": false, "text": text, "align": "left" })
    );
    assert_eq!(
        serde_json::to_value(Label::new("Drag")).unwrap(),
        json!({ "text": text })
    );
    assert_eq!(
        serde_json::to_value(Label::new("Drag").hidden()).unwrap(),
        json!({ "visible": false, "text": text })
    );
    let read: Title = serde_json::from_value(json!({ "text": text, "align": "right" })).unwrap();
    assert_eq!(read, Title::new("Drag").with_align(TitleAlign::Right));
    let read: Label = serde_json::from_value(json!({ "text": text })).unwrap();
    assert_eq!(read, Label::new("Drag"));
}

// Why: the title and its alignment are one part, so a node writes no alignment of its
// own beside the title, and a node without a title writes null and no alignment at all.
#[test]
fn a_node_writes_its_title_as_one_part_and_no_alignment_beside_it() {
    let mut fig = kitchen_sink_figure();
    fig.axes[0].title = Some(Title::new(Text::plain("Section")).with_align(TitleAlign::Left));
    fig.axes[1].title = None;
    fig.panels[0].title = None;
    let value: JsonValue = serde_json::from_str(&fig.to_json()).unwrap();
    assert_eq!(
        value["axes"][0]["title"],
        json!({ "text": { "content": "Section", "interpreter": "none" }, "align": "left" })
    );
    assert!(value["axes"][1]["title"].is_null());
    assert!(value["panels"][0]["title"].is_null());
    for node in [&value["axes"][0], &value["axes"][1], &value["panels"][0]] {
        assert!(node.get("title_align").is_none(), "{node}");
    }
}

// Why: hiding a title or a label must not lose what it says, on any kind of node, so
// that showing it again brings the same text and alignment back; that is what
// distinguishes a hidden part from a removed one, and it must hold in both file formats.
#[test]
fn a_hidden_title_or_label_on_every_kind_of_node_survives_both_formats() {
    let fig = all_hidden();
    assert_eq!(fig.validate().errors, vec![]);
    for restored in [
        Figure::from_json(&fig.to_json()).unwrap(),
        Figure::from_protobuf(&fig.to_protobuf()).unwrap(),
    ] {
        assert_eq!(restored.title, Some(hidden_title("figure")));
        assert_eq!(restored.axes[2].title, Some(hidden_title("axes 2")));
        assert_eq!(restored.axes[2].y.label, Some(hidden_label("y 2")));
        assert_eq!(restored.panels[1].title, Some(hidden_title("panel 1")));
        assert_eq!(
            restored.colour_scales[0].title,
            Some(hidden_title("scale 0"))
        );
        for artist in restored.axes.iter().flat_map(|axes| &axes.artists) {
            assert_eq!(
                artist.label(),
                Some(&hidden_label(&format!("artist {}", artist.id())))
            );
        }
        assert_eq!(restored, fig);
    }
}

// Why: proto3 reads an absent boolean as false, so a reader that took the wire value at
// face value would hide every title and label written by a client that leaves the
// visibility out; an absent visibility must mean visible. An unspecified alignment must
// mean the alignment of a new title of the node, which is left for a panel and centre
// elsewhere, so that a client that states no alignment gets what the facade gives.
#[test]
fn an_absent_visibility_decodes_as_visible_and_an_unspecified_alignment_as_that_of_the_node() {
    let mut fig = kitchen_sink_figure();
    fig.title = Some(Title::new("figure"));
    fig.axes[0].title = Some(Title::new("axes"));
    fig.axes[0].x.label = Some(Label::new("x"));
    fig.panels[0].title = Some(Title::new("panel").with_align(Panel::TITLE_ALIGN));
    fig.colour_scales[0].title = Some(Title::new("scale"));
    let mut wire_figure = wire::Figure::from(&fig);
    let strip = |title: &mut Option<wire::Title>| {
        let title = title.as_mut().expect("the encoder writes the title");
        assert_eq!(title.visible, Some(true), "the encoder writes visibility");
        title.visible = None;
        title.align = 0;
    };
    strip(&mut wire_figure.title);
    strip(&mut wire_figure.axes[0].title);
    strip(&mut wire_figure.panels[0].title);
    strip(&mut wire_figure.colour_scales[0].title);
    let label = wire_figure.axes[0]
        .x
        .as_mut()
        .and_then(|axis| axis.label.as_mut())
        .expect("the encoder writes the label");
    assert_eq!(label.visible, Some(true));
    label.visible = None;
    let decoded = Figure::from_protobuf(&wire_figure.encode_to_vec()).unwrap();
    assert_eq!(decoded, fig);
}

// Why: a title or a label without a text says nothing, and a reader cannot invent one,
// so a message that leaves the text out is refused rather than read as an empty text.
#[test]
fn a_title_or_a_label_without_its_text_is_refused() {
    let (mut fig, _, _) = single_line_figure();
    fig.title = Some(Title::new("figure"));
    fig.axes[0].x.label = Some(Label::new("x"));
    let mut without_title_text = wire::Figure::from(&fig);
    without_title_text.title.as_mut().unwrap().text = None;
    assert!(Figure::from_protobuf(&without_title_text.encode_to_vec()).is_err());
    let mut without_label_text = wire::Figure::from(&fig);
    let axis = without_label_text.axes[0].x.as_mut().unwrap();
    axis.label.as_mut().unwrap().text = None;
    assert!(Figure::from_protobuf(&without_label_text.encode_to_vec()).is_err());
}

// Why: the registry is what the viewer's inspector lists, so every node that holds a
// title must list the whole title as an optional value with its visibility, text and
// alignment below it, and no `title_align` of its own; every artist and every axis must
// list its label likewise.
#[test]
fn the_registry_lists_the_parts_of_every_title_and_label() {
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
    for kind in [
        NodeKind::Figure,
        NodeKind::Axes,
        NodeKind::Panel,
        NodeKind::ColourScale,
    ] {
        let all = listed(kind);
        has(&all, "title", ValueType::Title, true);
        has(&all, "title.visible", ValueType::Bool, false);
        has(&all, "title.text", ValueType::Text, false);
        has(&all, "title.text.content", ValueType::String, false);
        has(&all, "title.align", ValueType::TitleAlign, false);
        assert!(
            !all.iter().any(|(p, _, _)| p == "title_align"),
            "{kind:?} lists title_align"
        );
    }
    let axes = listed(NodeKind::Axes);
    for axis in ["x", "y", "z"] {
        has(&axes, &format!("{axis}.label"), ValueType::Label, true);
        has(
            &axes,
            &format!("{axis}.label.visible"),
            ValueType::Bool,
            false,
        );
        has(&axes, &format!("{axis}.label.text"), ValueType::Text, false);
    }
    for kind in [
        NodeKind::Series,
        NodeKind::Contour,
        NodeKind::Surface,
        NodeKind::Quiver,
        NodeKind::Image,
        NodeKind::ScalarImage,
        NodeKind::Bar,
        NodeKind::Stairs,
        NodeKind::Cells,
    ] {
        let all = listed(kind);
        has(&all, "label", ValueType::Label, true);
        has(&all, "label.visible", ValueType::Bool, false);
        has(&all, "label.text", ValueType::Text, false);
    }
}

// Why: the viewer hides, retitles and realigns by path and offers undo, so each field of
// a title and of a label must be read and set by its own path on every kind of node that
// holds one, hiding must keep the text and the alignment, and the inverse must restore
// the figure exactly.
#[test]
fn each_field_of_a_title_and_a_label_is_set_by_its_path_and_undone() {
    let mut fig = kitchen_sink_figure();
    fig.title = Some(Title::new("figure"));
    let axes = fig.axes[0].id;
    let artist = fig.axes[0].artists[0].id();
    let panel = fig.panels[0].id;
    let scale = fig.colour_scales[0].id;
    fig.axes[0].title = Some(Title::new("axes"));
    fig.axes[0].x.label = Some(Label::new("x"));
    fig.panels[0].title = Some(Title::new("panel").with_align(TitleAlign::Left));
    fig.colour_scales[0].title = Some(Title::new("scale"));
    let labelled = applied(
        &fig,
        &tx([set(artist, "label", Value::Label(Label::new("artist")))]),
    )
    .unwrap()
    .0;

    let titled = [fig.id, axes, panel, scale];
    let mut edits = Vec::new();
    for node in titled {
        edits.push(set(node, "title.visible", Value::Bool(false)));
        edits.push(set(
            node,
            "title.align",
            Value::TitleAlign(TitleAlign::Right),
        ));
    }
    edits.push(set(
        axes,
        "title.text.content",
        Value::String("renamed".to_owned()),
    ));
    edits.push(set(axes, "x.label.visible", Value::Bool(false)));
    edits.push(set(artist, "label.visible", Value::Bool(false)));
    edits.push(set(artist, "label.text", Value::Text(Text::plain("b"))));
    let (edited, inverse) = applied(&labelled, &tx(edits)).unwrap();

    for (node, text) in [
        (fig.id, "figure"),
        (axes, "renamed"),
        (panel, "panel"),
        (scale, "scale"),
    ] {
        assert_eq!(
            edited.get(node, &path("title")).unwrap(),
            Value::Title(Title::new(text).with_align(TitleAlign::Right).hidden()),
        );
        assert_eq!(
            edited.get(node, &path("title.visible")).unwrap(),
            Value::Bool(false)
        );
    }
    assert_eq!(
        find_axes(&edited, axes).x.label,
        Some(Label::new("x").hidden())
    );
    assert_eq!(
        edited.get(artist, &path("label")).unwrap(),
        Value::Label(Label::new(Text::plain("b")).hidden())
    );
    assert_eq!(applied(&edited, &inverse).unwrap().0, labelled);
}

// Why: `None` still means that the part does not exist, so unsetting a title or a label
// removes it whether it is visible or hidden, a field below an absent one has nothing to
// set, and setting the whole part creates it, hidden if that is what is set.
#[test]
fn unset_removes_a_title_or_label_and_a_whole_value_creates_it_hidden_or_not() {
    let (fig, axes, line) = single_line_figure();
    let (cleared, _) = applied(
        &fig,
        &tx([
            set(fig.id, "title", Value::Unset),
            set(axes, "title", Value::Unset),
            set(axes, "x.label", Value::Unset),
            set(line, "label", Value::Unset),
        ]),
    )
    .unwrap();
    assert_eq!(cleared.title, None);
    assert_eq!(cleared.axes[0].title, None);
    assert_eq!(cleared.axes[0].x.label, None);
    assert_eq!(cleared.axes[0].artists[0].label(), None);
    for (node, at, value) in [
        (axes, "title.visible", Value::Bool(false)),
        (axes, "title.align", Value::TitleAlign(TitleAlign::Left)),
        (axes, "x.label.visible", Value::Bool(false)),
        (line, "label.visible", Value::Bool(false)),
    ] {
        assert!(
            matches!(
                applied(&cleared, &tx([set(node, at, value)])),
                Err(EditError::AbsentValue { .. })
            ),
            "{at}"
        );
    }
    let (created, inverse) = applied(
        &cleared,
        &tx([
            set(axes, "title", Value::Title(hidden_title("kept"))),
            set(line, "label", Value::Label(hidden_label("kept"))),
            set(axes, "y.label", Value::Label(Label::new("shown"))),
        ]),
    )
    .unwrap();
    assert_eq!(created.axes[0].title, Some(hidden_title("kept")));
    assert_eq!(
        created.axes[0].artists[0].label(),
        Some(&hidden_label("kept"))
    );
    assert_eq!(created.axes[0].y.label, Some(Label::new("shown")));
    assert_eq!(applied(&created, &inverse).unwrap().0, cleared);
}

// Why: a title or a label is now a part, so a bare text is no longer a value of either,
// and the alignment is no longer a property of the node; a client that still sends the
// old forms must be told, not have its edit silently accepted.
#[test]
fn the_properties_that_the_parts_replaced_cannot_be_set() {
    let mut fig = kitchen_sink_figure();
    fig.axes[0].title = Some(Title::new("axes"));
    let axes = fig.axes[0].id;
    let artist = fig.axes[0].artists[0].id();
    let panel = fig.panels[0].id;
    for (node, at, value) in [
        (axes, "title", Value::Text(Text::new("t"))),
        (artist, "label", Value::Text(Text::new("t"))),
        (axes, "x.label", Value::Text(Text::new("t"))),
        (axes, "title_align", Value::TitleAlign(TitleAlign::Left)),
        (panel, "title_align", Value::TitleAlign(TitleAlign::Left)),
        (axes, "title.content", Value::String("t".to_owned())),
    ] {
        assert!(
            applied(&fig, &tx([set(node, at, value)])).is_err(),
            "{at} is refused"
        );
    }
}

// Why: a title and a label travel in transactions between a client and the viewer, so
// each must survive the JSON and the binary form of an edit, hidden or not.
#[test]
fn title_and_label_values_survive_both_forms_of_a_transaction() {
    let (fig, axes, line) = single_line_figure();
    let transaction = tx([
        set(fig.id, "title", Value::Title(hidden_title("figure"))),
        set(
            axes,
            "title",
            Value::Title(Title::new("axes").with_align(TitleAlign::Left)),
        ),
        set(line, "label", Value::Label(hidden_label("line"))),
        set(axes, "x.label", Value::Label(Label::new("$x$"))),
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

// Why: a legend lists what an author wants read, and the viewer names what a user
// clicks; hiding a label must take the artist out of the first without touching the
// second, so the two readings are separate accessors, and they agree for a visible label
// and for none.
#[test]
fn an_artist_is_named_by_a_hidden_label_that_is_not_drawn() {
    let (fig, _, line) = single_line_figure();
    let with = |label: Option<Label>| {
        let value = label.map_or(Value::Unset, Value::Label);
        applied(&fig, &tx([set(line, "label", value)])).unwrap().0
    };
    let shown = with(Some(Label::new("run 1")));
    let artist = &shown.axes[0].artists[0];
    assert_eq!(artist.label_text(), Some(&Text::new("run 1")));
    assert_eq!(artist.shown_label(), Some(&Text::new("run 1")));

    let hidden = with(Some(Label::new("run 1").hidden()));
    let artist = &hidden.axes[0].artists[0];
    assert_eq!(artist.label_text(), Some(&Text::new("run 1")));
    assert_eq!(artist.shown_label(), None);

    let none = with(None);
    let artist = &none.axes[0].artists[0];
    assert_eq!(artist.label_text(), None);
    assert_eq!(artist.shown_label(), None);
}

// Why: an explicit legend item that names an artist without a label has nothing to
// write beside its sample, which validation reports as a warning; an artist whose label
// is hidden gives the legend the same nothing, so it must be reported the same way
// rather than be listed under a text its author hid.
#[test]
fn an_explicit_legend_item_naming_an_artist_with_a_hidden_label_warns_as_for_no_label() {
    let (fig, axes, line) = single_line_figure();
    let explicit = |label: Value| {
        let (mut fig, _) = applied(&fig, &tx([set(line, "label", label)])).unwrap();
        let ax = fig.axes_mut(axes).unwrap();
        ax.legend = Some(Legend::Inside(InsideLegend {
            entries: LegendEntries::Explicit(vec![LegendItem::artist(line)]),
            ..InsideLegend::default()
        }));
        fig.validate()
    };
    let shown = explicit(Value::Label(Label::new("run 1")));
    let hidden = explicit(Value::Label(Label::new("run 1").hidden()));
    let none = explicit(Value::Unset);
    assert_eq!(hidden.errors, none.errors);
    assert_eq!(hidden.warnings, none.warnings);
    assert!(
        hidden.warnings.len() > shown.warnings.len(),
        "a hidden label is reported: {:?}",
        hidden.warnings
    );
}
