//! The property editor: the object tree, the inspector, the parameters editor and the
//! selection that the canvas shares with them.
//!
//! The logic that builds the panel's contents and turns a change of a widget into a
//! transaction is pure, and is tested here directly; the panel itself is driven through
//! egui_kittest's accessibility tree, as the toolbar is.

mod common;

use common::*;
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use ironlab_canvas::inspector::{
    DATA_REASON, Editor, ParameterKind, ParametersDraft, PropertyGroup, PropertyRow, commit,
    is_shown, kind_name, property_groups, read_only_reason, tree_rows,
};
use ironlab_canvas::{FigureState, Origin};
use ironlab_ir::{
    Choice, ColourScaleKind, Colourmap, ColourmapName, ContinuousColourScale, Dimension, Figure,
    Label, NodeId, NodeKind, Parameter, Projection, Title, Value, View3d,
};
use ironlab_scene::display::{Point, Rect};
use ironlab_scene::hit::{HitMap, LegendHit, LegendOwner};
use ironlab_viewer::panel::{FOOTER_ID, OBJECT_TREE_ID, revert_all_label};
use ironlab_viewer::{PropertyPanel, property_panel};

const PLOT: Rect = Rect::new(50.0, 20.0, 200.0, 100.0);

/// The 2D axes, the 3D axes, the line, the series of markers, the surface and the colour scale of
/// [`figure_with_artists`].
const FIGURE: NodeId = NodeId(1);
const FLAT: NodeId = NodeId(2);
const SOLID: NodeId = NodeId(3);
const LINE: NodeId = NodeId(4);
const SCATTER: NodeId = NodeId(5);
const SURFACE: NodeId = NodeId(6);
const SCALE: NodeId = NodeId(7);

/// The colourmap name of the continuous colour scale [`SCALE`] of a figure.
fn scale_colourmap(figure: &Figure) -> ColourmapName {
    match figure.colour_scale(SCALE).map(|scale| &scale.kind) {
        Some(ColourScaleKind::Continuous(ContinuousColourScale {
            colourmap: Colourmap::Named { name, .. },
            ..
        })) => *name,
        other => panic!("the colour scale is continuous with a named colourmap: {other:?}"),
    }
}

fn state_with_artists() -> FigureState {
    FigureState::new(figure_with_artists())
}

/// The group named `name` of the properties of a node, or a panic naming the groups
/// there are.
fn group<'a>(groups: &'a [PropertyGroup], name: &str) -> &'a PropertyGroup {
    groups
        .iter()
        .find(|group| group.name == name)
        .unwrap_or_else(|| {
            let names: Vec<&str> = groups.iter().map(|g| g.name.as_str()).collect();
            panic!("there is no group {name:?}; there are {names:?}")
        })
}

/// The labels of the rows of every group, as `group/label`.
fn row_paths(groups: &[PropertyGroup]) -> Vec<String> {
    groups
        .iter()
        .flat_map(|group| {
            group
                .rows
                .iter()
                .map(move |row| format!("{}/{}", group.name, row.label))
        })
        .collect()
}

fn groups_of(state: &FigureState, node: NodeId) -> Vec<PropertyGroup> {
    property_groups(state.figure(), state.overlay(), node)
}

// ---------------------------------------------------------------------------------
// The object tree
// ---------------------------------------------------------------------------------

// Why: the tree is the only way to reach an artist until the canvas can pick one
// (issue #1), so every node must be in it, under the axes it belongs to, in the order in
// which it is drawn; a node missing from the tree cannot be edited at all.
#[test]
fn the_tree_lists_every_node_under_its_parent_in_drawing_order() {
    let figure = figure_with_artists();
    let rows = tree_rows(&figure);
    let summary: Vec<(Option<NodeId>, usize, &str)> = rows
        .iter()
        .map(|row| (row.node, row.depth, row.label.as_str()))
        .collect();
    assert_eq!(
        summary,
        [
            (Some(FIGURE), 0, "Figure"),
            (None, 1, "Data arrays"),
            (Some(array_id(0)), 2, "Data array (3)"),
            (Some(array_id(1)), 2, "Data array (3)"),
            (Some(array_id(2)), 2, "Data array (3)"),
            (Some(array_id(3)), 2, "Data array (2)"),
            (Some(array_id(4)), 2, "Data array (2 × 3)"),
            (None, 1, "Colour scales"),
            (Some(SCALE), 2, "Colour scale (continuous)"),
            (Some(FLAT), 1, "Axes (Speed)"),
            (Some(LINE), 2, "Series (Measured)"),
            (Some(SCATTER), 2, "Series"),
            (Some(SOLID), 1, "Axes (row 0, col 1)"),
            (Some(SURFACE), 2, "Surface"),
        ],
        "every row names its kind first, and the name of the object itself follows in \
         brackets when it has one; the data arrays and the colour scales are each gathered \
         in a group of their own"
    );
    assert_eq!(
        rows.iter().map(|row| row.kind).collect::<Vec<NodeKind>>(),
        [
            NodeKind::Figure,
            NodeKind::DataArray,
            NodeKind::DataArray,
            NodeKind::DataArray,
            NodeKind::DataArray,
            NodeKind::DataArray,
            NodeKind::DataArray,
            NodeKind::ColourScale,
            NodeKind::ColourScale,
            NodeKind::Axes,
            NodeKind::Series,
            NodeKind::Series,
            NodeKind::Axes,
            NodeKind::Surface,
        ]
    );
}

// Why: a colour scale draws nothing of its own until a colourbar shows it, so the tree
// names it by what is drawn with it, its title, or, when it has none, by its kind, which is
// what tells an untitled continuous scale from an untitled categorical one. The scales are
// gathered in a group of their own between the data arrays and the axes, in the order of
// the figure's tree, and an artist names its scale through a read-only row that says where
// the scale itself is edited.
#[test]
fn colour_scales_are_gathered_in_a_group_and_named_by_their_title_or_their_kind() {
    use ironlab_ir::{
        CategoricalColourScale, ColourScale, DiscreteColourScale, IndexedColourScale, Text,
    };

    let mut figure = figure_with_artists();
    figure.colour_scales.extend([
        ColourScale {
            id: NodeId(20),
            title: Some(Title::new(r"$T$ (K)")),
            ..ColourScale::default()
        },
        ColourScale {
            id: NodeId(21),
            kind: ColourScaleKind::Discrete(DiscreteColourScale::default()),
            ..ColourScale::default()
        },
        ColourScale {
            id: NodeId(22),
            kind: ColourScaleKind::Indexed(IndexedColourScale::default()),
            title: Some(Title::new(Text::plain("  "))),
            ..ColourScale::default()
        },
        ColourScale {
            id: NodeId(23),
            kind: ColourScaleKind::Categorical(CategoricalColourScale::default()),
            ..ColourScale::default()
        },
    ]);
    let rows: Vec<(Option<NodeId>, usize, String)> = tree_rows(&figure)
        .into_iter()
        .filter(|row| row.kind == NodeKind::ColourScale)
        .map(|row| (row.node, row.depth, row.label))
        .collect();
    assert_eq!(
        rows,
        [
            (None, 1, "Colour scales".to_owned()),
            (Some(SCALE), 2, "Colour scale (continuous)".to_owned()),
            (Some(NodeId(20)), 2, r"Colour scale ($T$ (K))".to_owned()),
            (Some(NodeId(21)), 2, "Colour scale (discrete)".to_owned()),
            (Some(NodeId(22)), 2, "Colour scale (indexed)".to_owned()),
            (Some(NodeId(23)), 2, "Colour scale (categorical)".to_owned()),
        ],
        "a scale is named by its title as its source, or by its kind when it has no title \
         or a blank one"
    );
    let kinds: Vec<NodeKind> = tree_rows(&figure).iter().map(|row| row.kind).collect();
    let first_scale = kinds.iter().position(|kind| *kind == NodeKind::ColourScale);
    let last_array = kinds.iter().rposition(|kind| *kind == NodeKind::DataArray);
    let first_axes = kinds.iter().position(|kind| *kind == NodeKind::Axes);
    assert!(
        last_array < first_scale && first_scale < first_axes,
        "the scales lie between the data arrays and the axes: {kinds:?}"
    );

    let state = FigureState::new(figure_with_artists());
    match &row(&groups_of(&state, SURFACE), "colour_scale", "").editor {
        Editor::ReadOnly { reason } => assert!(
            reason.contains("Colour scales") && reason.ends_with('.'),
            "the reason says where the scale is edited: {reason}"
        ),
        other => panic!("the colour scale of an artist is read-only, not {other:?}"),
    }
}

// Why: the tree mixes objects of six kinds, and a title such as "Speed" says nothing
// about what kind of object carries it. Naming the kind first, and the object's own name
// after it in brackets, is what makes a row readable on its own; this pins that rule for
// every kind of node, for a titled and an untitled object of each kind that can have a
// title, and for a name written as LaTeX, which the tree shows as its source because it
// does not typeset it.
#[test]
fn every_row_names_its_kind_first_and_its_own_name_in_brackets() {
    use ironlab_ir::{
        Artist, Axes, Cell, Contour, Image, Quiver, ScalarImage, Series, Surface, Text,
    };

    let titled = Axes {
        id: NodeId(2),
        title: Some(Title::new(Text::plain("Speed"))),
        artists: vec![
            Artist::Series(Series {
                id: NodeId(3),
                label: Some(Label::new(r"$\sin \omega t$")),
                ..Series::default()
            }),
            Artist::Series(Series {
                id: NodeId(4),
                label: Some(Label::new(Text::plain("Samples"))),
                ..markers()
            }),
            Artist::Contour(Contour {
                id: NodeId(5),
                ..Contour::default()
            }),
            Artist::Quiver(Quiver {
                id: NodeId(6),
                label: Some(Label::new(Text::plain("Wind"))),
                ..Quiver::default()
            }),
            Artist::Surface(Surface {
                id: NodeId(7),
                ..Surface::default()
            }),
            Artist::Image(Image {
                id: NodeId(8),
                ..Image::default()
            }),
            Artist::ScalarImage(ScalarImage {
                id: NodeId(9),
                label: Some(Label::new(Text::plain("Classes"))),
                ..ScalarImage::default()
            }),
            Artist::ScalarImage(ScalarImage {
                id: NodeId(10),
                ..ScalarImage::default()
            }),
        ],
        ..Axes::default()
    };
    let untitled = Axes {
        id: NodeId(11),
        cell: Cell {
            row: 1,
            col: 2,
            ..Cell::default()
        },
        ..Axes::default()
    };
    let mut figure = Figure {
        id: NodeId(1),
        title: Some(Title::new(Text::plain("A damped oscillator"))),
        axes: vec![titled, untitled],
        ..Figure::new()
    };

    let labels: Vec<String> = tree_rows(&figure)
        .into_iter()
        .map(|row| row.label)
        .collect();
    assert_eq!(
        labels,
        [
            "Figure (A damped oscillator)",
            "Axes (Speed)",
            r"Series ($\sin \omega t$)",
            "Series (Samples)",
            "Contour",
            "Quiver (Wind)",
            "Surface",
            "Image",
            "Scalar image (Classes)",
            "Scalar image",
            "Axes (row 1, col 2)",
        ],
        "a title or label is shown in brackets after the kind, as its source; an \
         axes with no title shows its cell instead, and a figure or artist with no name \
         shows its kind alone"
    );

    figure.title = None;
    assert_eq!(
        tree_rows(&figure)
            .first()
            .expect("the figure is a row")
            .label,
        "Figure",
        "a figure with no title is named by its kind alone, with no empty brackets"
    );
}

// Why: a data array draws nothing, so the tree names it by what tells it apart from the
// others: the name the program gave it, or, when it has none, its shape. A panel holds a
// key rather than a title, so it is named by what it holds and where it sits, with a span
// written as the range of rows or columns it covers. Both are gathered under a group of
// their own, which is not a node and so selects nothing; a figure with neither has no
// such group, as the test above shows.
#[test]
fn data_arrays_and_panels_are_gathered_in_groups_and_named_by_what_tells_them_apart() {
    use ironlab_ir::{Cell, DataArray, NdArray, Panel, PanelContent, PanelLegend, PanelLocation};

    let array = |id: u64, name: Option<&str>, shape: Vec<usize>| {
        let len = shape.iter().product();
        DataArray {
            id: NodeId(id),
            name: name.map(str::to_owned),
            array: NdArray::from_shape(shape, vec![0.0; len]).expect("the shape matches"),
        }
    };
    let panel = |id: u64, cell: Cell| Panel {
        id: NodeId(id),
        cell,
        visible: true,
        location: PanelLocation::Centre,
        title: None,
        content: PanelContent::Legend(PanelLegend::default()),
    };
    let figure = Figure {
        id: NodeId(1),
        data: vec![
            array(2, Some("pressure"), vec![4]),
            array(3, None, vec![1000, 3]),
            array(4, Some("  "), vec![2, 2]),
        ],
        panels: vec![
            panel(
                5,
                Cell {
                    row: 2,
                    ..Cell::default()
                },
            ),
            panel(
                6,
                Cell {
                    col: 2,
                    row_span: 2,
                    ..Cell::default()
                },
            ),
        ],
        ..Figure::new()
    };

    let summary: Vec<(Option<NodeId>, NodeKind, usize, String)> = tree_rows(&figure)
        .into_iter()
        .map(|row| (row.node, row.kind, row.depth, row.label))
        .collect();
    let entry = |node: Option<u64>, kind, depth, label: &str| {
        (node.map(NodeId), kind, depth, label.to_owned())
    };
    assert_eq!(
        summary,
        [
            entry(Some(1), NodeKind::Figure, 0, "Figure"),
            entry(None, NodeKind::DataArray, 1, "Data arrays"),
            entry(Some(2), NodeKind::DataArray, 2, "Data array (pressure)"),
            entry(Some(3), NodeKind::DataArray, 2, "Data array (1000 × 3)"),
            entry(Some(4), NodeKind::DataArray, 2, "Data array (2 × 2)"),
            entry(None, NodeKind::Panel, 1, "Panels"),
            entry(Some(5), NodeKind::Panel, 2, "Legend panel (row 2, col 0)"),
            entry(
                Some(6),
                NodeKind::Panel,
                2,
                "Legend panel (rows 0–1, col 2)"
            ),
        ],
        "a blank name is no name, so that array is named by its shape"
    );

    // The name of a data array, like the data itself, comes from the program.
    let state = FigureState::new(figure);
    let groups = groups_of(&state, NodeId(2));
    let name = row(&groups, "name", "");
    assert_eq!(name.value, Value::String("pressure".to_owned()));
    assert!(
        matches!(name.editor, Editor::ReadOnly { .. }),
        "the name of a data array is shown read-only, not {:?}",
        name.editor
    );

    // Which key a panel holds is structure, like its cell, so the choice of content is
    // read-only; how that key looks is not structure, so its properties stay editable.
    let groups = groups_of(&state, NodeId(5));
    let content = row(&groups, "content", "");
    assert!(
        matches!(content.editor, Editor::ReadOnly { .. }),
        "the content of a panel is shown read-only, not {:?}",
        content.editor
    );
    let framed = row(&groups, "content", "legend.frame.visible");
    assert!(
        !matches!(framed.editor, Editor::ReadOnly { .. }),
        "the properties of the legend a panel holds stay editable, not {:?}",
        framed.editor
    );
}

// Why: the tree names a node by what it shows on the page (ADR 0023), so a panel given a
// title is named by that title, as a scale or an axes is, followed by its cell, because two
// panels may carry one title; a panel with no title, or a blank one, keeps the name of what
// it holds. The title names the panel whatever it holds, so a titled colourbar panel and a
// titled legend panel read alike.
#[test]
fn a_titled_panel_is_named_by_its_title_and_its_cell() {
    use ironlab_ir::{
        Cell, Panel, PanelColourbar, PanelContent, PanelLegend, PanelLocation, Text, TitleAlign,
    };

    let mut figure = figure_with_artists();
    let legend = || PanelContent::Legend(PanelLegend::default());
    let colourbar = || {
        PanelContent::Colourbar(PanelColourbar {
            colour_scale: SCALE,
            ..PanelColourbar::default()
        })
    };
    for (id, row, title, content) in [
        (900, 2, Some(Text::plain("Key")), legend()),
        (901, 3, Some(Text::new(r"$T$ (K)")), colourbar()),
        (902, 4, None, legend()),
        (903, 5, None, colourbar()),
        (904, 6, Some(Text::plain("  ")), colourbar()),
    ] {
        figure.panels.push(Panel {
            id: NodeId(id),
            cell: Cell {
                row,
                ..Cell::default()
            },
            visible: true,
            location: PanelLocation::Centre,
            title: title.map(|text| Title::new(text).with_align(TitleAlign::Left)),
            content,
        });
    }
    let names: Vec<(Option<NodeId>, String)> = tree_rows(&figure)
        .into_iter()
        .filter(|row| row.kind == NodeKind::Panel && row.node.is_some())
        .map(|row| (row.node, row.label))
        .collect();
    assert_eq!(
        names,
        [
            (Some(NodeId(900)), "Key (row 2, col 0)".to_owned()),
            (Some(NodeId(901)), r"$T$ (K) (row 3, col 0)".to_owned()),
            (Some(NodeId(902)), "Legend panel (row 4, col 0)".to_owned()),
            (
                Some(NodeId(903)),
                "Colourbar panel (row 5, col 0)".to_owned()
            ),
            (
                Some(NodeId(904)),
                "Colourbar panel (row 6, col 0)".to_owned()
            ),
        ],
        "a title names its panel as its source, before the cell; no title or a blank one \
         leaves the name of the panel's content"
    );
}

// Why: an author hides a title or a label to keep it off the page, not to lose the name of
// the node: a user who hid the label of a line must still find that line in the tree by the
// text, and hide or show it again. So the tree names every node by its title or label
// whether or not that is drawn, and hiding one renames nothing.
#[test]
fn a_node_is_named_by_its_title_or_label_whether_or_not_that_is_drawn() {
    use ironlab_ir::{Cell, ColourScale, Label, Panel, PanelContent, PanelLegend, PanelLocation};

    let mut figure = figure_with_artists();
    figure.colour_scales.push(ColourScale {
        id: NodeId(20),
        ..ColourScale::default()
    });
    figure.panels.push(Panel {
        id: NodeId(900),
        cell: Cell::default(),
        visible: true,
        location: PanelLocation::Centre,
        title: None,
        content: PanelContent::Legend(PanelLegend::default()),
    });
    let mut state = FigureState::new(figure);
    let named = |kind: NodeKind| match kind {
        NodeKind::DataArray => None,
        NodeKind::Figure | NodeKind::Axes | NodeKind::Panel | NodeKind::ColourScale => {
            Some("title")
        }
        _ => Some("label"),
    };
    let nodes: Vec<(NodeId, &str)> = tree_rows(state.figure())
        .into_iter()
        .filter_map(|row| Some((row.node?, named(row.kind)?)))
        .collect();
    for &(node, property) in &nodes {
        let text = ironlab_ir::Text::plain(format!("Name {}", node.0));
        let value = if property == "title" {
            Value::Title(Title::new(text))
        } else {
            Value::Label(Label::new(text))
        };
        assert!(state.try_record(&set(node.0, property, value)), "{node}");
    }
    let shown = tree_rows(state.figure());
    for &(node, _) in &nodes {
        let row = shown.iter().find(|row| row.node == Some(node)).unwrap();
        assert!(
            row.label.contains(&format!("Name {}", node.0)),
            "{node} is named by its text: {:?}",
            row.label
        );
    }
    for &(node, property) in &nodes {
        let at = format!("{property}.visible");
        assert!(
            state.try_record(&set(node.0, &at, Value::Bool(false))),
            "{node}"
        );
    }
    let hidden = tree_rows(state.figure());
    let names = |rows: &[ironlab_canvas::inspector::TreeRow]| -> Vec<(Option<NodeId>, String)> {
        rows.iter()
            .map(|row| (row.node, row.label.clone()))
            .collect()
    };
    assert_eq!(names(&hidden), names(&shown));
}

// Why: a panel's title and its alignment, a bar's length and where a scale's title is drawn
// beside a bar change how the figure looks, not what it holds or how it is arranged, so the
// inspector offers them for editing like an axes title: the panel title as an optional text,
// its alignment and the title placement as choices, and the length of a panel bar as an
// optional number whose absence is the automatic length.
#[test]
fn the_layout_of_panels_and_colourbars_is_edited_in_the_inspector() {
    use ironlab_ir::{
        Cell, ColourbarTitlePlacement, InsideColourbar, Panel, PanelColourbar, PanelContent,
        PanelLegend, PanelLocation, Text,
    };

    let mut figure = figure_with_artists();
    let (key, bar) = (NodeId(900), NodeId(901));
    for (id, content) in [
        (key, PanelContent::Legend(PanelLegend::default())),
        (
            bar,
            PanelContent::Colourbar(PanelColourbar {
                colour_scale: SCALE,
                ..PanelColourbar::default()
            }),
        ),
    ] {
        figure.panels.push(Panel {
            id,
            cell: Cell::default(),
            visible: true,
            location: PanelLocation::Centre,
            title: None,
            content,
        });
    }
    figure.axes_mut(FLAT).expect("the 2D axes").colourbar = Some(InsideColourbar {
        colour_scale: SCALE,
        ..InsideColourbar::default()
    });
    let mut state = FigureState::new(figure);

    for panel in [key, bar] {
        let groups = groups_of(&state, panel);
        let title = row(&groups, "title", "");
        assert!(
            !matches!(title.editor, Editor::ReadOnly { .. }),
            "a panel's title is editable, not {:?}",
            title.editor
        );
        assert!(title.optional, "a panel need not have a title");
    }
    // The alignment belongs to the title, so it is offered once the panel has one.
    assert!(state.try_record(&set(
        key.0,
        "title",
        Value::Title(Title::new(Text::plain("Key")).with_align(Panel::TITLE_ALIGN))
    )));
    assert_eq!(
        offered(&groups_of(&state, key), "title", "align"),
        ["Centre", "Left", "Right"]
    );
    let groups = groups_of(&state, bar);
    let length = row(&groups, "content", "colourbar.length");
    assert!(
        !matches!(length.editor, Editor::ReadOnly { .. }),
        "a bar's length is editable, not {:?}",
        length.editor
    );
    assert!(
        length.optional,
        "the automatic length is the absence of one"
    );
    assert_eq!(length.value, Value::Unset);
    assert_eq!(
        offered(&groups, "content", "colourbar.title_placement").len(),
        2
    );
    assert_eq!(
        offered(&groups_of(&state, FLAT), "colourbar", "title_placement").len(),
        2
    );

    assert!(state.try_record(&set(
        bar.0,
        "title",
        Value::Title(Title::new(Text::plain("Speed")))
    )));
    assert!(state.try_record(&set(
        bar.0,
        "content.colourbar.title_placement",
        Value::ColourbarTitlePlacement(ColourbarTitlePlacement::Above)
    )));
    let panel = state.figure().panel(bar).expect("the bar's panel");
    assert_eq!(panel.title, Some(Title::new(Text::plain("Speed"))));
    assert!(matches!(
        panel.content,
        PanelContent::Colourbar(PanelColourbar {
            title_placement: ColourbarTitlePlacement::Above,
            ..
        })
    ));
}

// Why: a hidden plot is still in the tree and still editable, so the tree must show which
// plots are hidden; without that the user cannot tell why a plot is missing from the
// canvas.
#[test]
fn the_tree_greys_a_hidden_artist_and_nothing_else() {
    let figure = figure_with_artists();
    let dimmed: Vec<NodeId> = tree_rows(&figure)
        .into_iter()
        .filter(|row| row.dimmed)
        .filter_map(|row| row.node)
        .collect();
    assert_eq!(dimmed, [SCATTER], "only the hidden series is greyed");
}

// ---------------------------------------------------------------------------------
// The inspector
// ---------------------------------------------------------------------------------

// Why: an axes has more than thirty properties; showing them as one flat list would be
// unusable, so they are gathered under the value they belong to, and each row is named by
// what distinguishes it within that value.
#[test]
fn the_properties_of_a_node_are_grouped_by_the_first_segment_of_their_path() {
    let groups = groups_of(&state_with_artists(), FLAT);
    let x = group(&groups, "x");
    let labels: Vec<&str> = x.rows.iter().map(|row| row.label.as_str()).collect();
    assert_eq!(
        labels,
        [
            "grid.visible",
            "label",
            "limits",
            "line.visible",
            "reverse",
            "scale",
            "side",
            "tick_labels.angle_deg",
            "tick_labels.text",
            "tick_labels.visible",
            "tick_marks.visible",
            "ticks",
            "visible"
        ],
        "the rows of a group are labelled by the rest of their path"
    );
    assert_eq!(x.rows[2].path.to_string(), "x.limits");
    assert!(
        groups.iter().any(|group| group.name == "y"),
        "each axis is its own group"
    );
    assert!(
        group(&groups, "aspect_adjust")
            .rows
            .iter()
            .any(|row| row.label.is_empty()),
        "a property that is its group's only value keeps an empty label"
    );
}

// Why: a two-dimensional axes has no camera, so offering its azimuth would offer a change
// the IR refuses; a three-dimensional one must offer it, or the camera could only be
// changed by dragging.
#[test]
fn only_a_three_dimensional_axes_shows_the_properties_of_its_camera() {
    let state = state_with_artists();

    let flat = row_paths(&groups_of(&state, FLAT));
    assert!(
        flat.contains(&"x/limits".to_owned()),
        "a 2D axes shows its limits: {flat:?}"
    );
    assert!(
        !flat.iter().any(|row| row.contains("view3d")),
        "a 2D axes shows no camera: {flat:?}"
    );

    let solid = row_paths(&groups_of(&state, SOLID));
    assert!(
        solid.contains(&"projection/view3d.azimuth_deg".to_owned()),
        "a 3D axes shows its camera: {solid:?}"
    );
}

// Why: a two-dimensional axes ignores its z axis altogether, so a label, a scale, limits
// and grid lines shown for it would be controls that change nothing on screen. The rule
// reads the projection rather than the path, so promoting the axes to three dimensions
// must bring the rows back; otherwise the panel would be the one place a z axis could not
// be set up.
#[test]
fn the_z_axis_is_shown_only_while_the_axes_is_three_dimensional() {
    let mut state = state_with_artists();

    let flat = row_paths(&groups_of(&state, FLAT));
    assert!(
        !flat.iter().any(|row| row.starts_with('z')),
        "a 2D axes shows nothing of its z axis: {flat:?}"
    );
    assert!(
        flat.contains(&"x/limits".to_owned()) && flat.contains(&"y/limits".to_owned()),
        "the axes it does draw are still shown: {flat:?}"
    );
    for label in ["label", "scale", "limits", "grid.visible"] {
        assert!(
            !is_shown(
                state.figure(),
                FLAT,
                NodeKind::Axes,
                &path(&format!("z.{label}"))
            ),
            "z.{label} is hidden while the axes is two-dimensional"
        );
    }

    let solid = row_paths(&groups_of(&state, SOLID));
    for row in [
        "z/label",
        "z/scale",
        "z/limits",
        "z/limits.min",
        "z/grid.visible",
    ] {
        assert!(
            solid.contains(&(*row).to_owned()),
            "a 3D axes shows {row}: {solid:?}"
        );
    }

    // Promoting the flat axes must reveal exactly the rows that were hidden, because the
    // rule is asked afresh for every frame rather than fixed when the figure was opened.
    assert!(state.try_record(&set(
        FLAT.0,
        "projection",
        Value::Projection(Projection::ThreeD {
            view3d: View3d::default()
        })
    )));
    let promoted = row_paths(&groups_of(&state, FLAT));
    for row in ["z/label", "z/scale", "z/limits", "z/grid.visible"] {
        assert!(
            promoted.contains(&(*row).to_owned()),
            "promoting the axes shows {row}: {promoted:?}"
        );
    }
}

// Why: the aspect, its adjustment and the alignment of the title are properties of how an
// axes is drawn, which the viewer may change, on two- and three-dimensional axes alike: a
// mesh seen in 3D is distorted unless its units are of one length. Choosing a ratio offers
// the ratios of y and of z beneath it, keeping the values of a ratio already set. The two
// new dash patterns are choices of a line's dash like the others.
#[test]
fn the_aspect_is_offered_on_every_axes_and_the_title_alignment_on_titled_axes() {
    let mut state = state_with_artists();
    for node in [FLAT, SOLID] {
        // The alignment belongs to the title, so it is offered on an axes that has one.
        assert!(state.try_record(&set(
            node.0,
            "title",
            Value::Title(Title::new(ironlab_ir::Text::plain("Section")))
        )));
        let groups = groups_of(&state, node);
        assert_eq!(
            offered(&groups, "aspect", ""),
            ["Automatic", "Equal", "Ratio"]
        );
        assert_eq!(
            offered(&groups, "aspect_adjust", ""),
            ["Shape the box", "Widen the limits"]
        );
        assert_eq!(
            offered(&groups, "title", "align"),
            ["Centre", "Left", "Right"]
        );
        assert!(choice(&groups, "aspect", "", "Equal").unavailable.is_none());
    }
    assert!(state.try_record(&set(
        SOLID.0,
        "aspect",
        Value::Aspect(ironlab_ir::Aspect::Ratio { y: 1.0, z: 2.0 })
    )));
    let rows = row_paths(&groups_of(&state, SOLID));
    for row in ["aspect/y", "aspect/z"] {
        assert!(rows.contains(&row.to_owned()), "{rows:?}");
    }
    let groups = groups_of(&state, SOLID);
    assert_eq!(
        choice(&groups, "aspect", "", "Ratio").value,
        Value::Aspect(ironlab_ir::Aspect::Ratio { y: 1.0, z: 2.0 }),
        "choosing a ratio again keeps the ratios set"
    );
    let dashes = offered(&groups_of(&state, LINE), "line", "dash");
    for label in ["Dash-dot-dot", "Long dash"] {
        assert!(dashes.contains(&label), "{dashes:?}");
    }
}

// Why: a property below a variant that is not set, or below an optional value that is
// absent, cannot be read; showing it as a broken row would fill the inspector with
// errors that mean nothing. The value itself must still be offered, so that the user can
// switch the variant or give the absent value one.
#[test]
fn a_property_of_an_inactive_variant_or_an_absent_optional_value_is_hidden_not_broken() {
    let state = state_with_artists();
    let rows = row_paths(&groups_of(&state, SOLID));

    assert!(
        rows.contains(&"title/".to_owned()),
        "the absent title is offered: {rows:?}"
    );
    assert!(
        !rows.iter().any(|row| row.starts_with("title/content")),
        "nothing below the absent title is shown: {rows:?}"
    );

    let groups = groups_of(&state, SOLID);
    let title = &group(&groups, "title").rows[0];
    assert_eq!(title.value, Value::Unset, "an absent value reads as unset");
    assert!(title.optional, "an unset row offers to give the value one");

    // The limits of the 3D axes are manual, so their bounds are shown; the limits of the
    // colour scale are automatic, so theirs are not.
    assert!(rows.contains(&"x/limits.min".to_owned()), "{rows:?}");
    let scale_rows = row_paths(&groups_of(&state, SCALE));
    assert!(
        scale_rows.contains(&"kind/continuous.limits".to_owned()),
        "the automatic limits are offered: {scale_rows:?}"
    );
    assert!(
        !scale_rows
            .iter()
            .any(|row| row.starts_with("kind/continuous.limits.min")),
        "the bounds of automatic limits belong to a variant that is not set: {scale_rows:?}"
    );
}

// Why: a value that is only a container of other values, such as an axis or a line style,
// has nothing to edit of its own; showing it as a row would give the user a control that
// does nothing. A tagged value is different: its row is how the variant is chosen.
#[test]
fn a_composite_value_is_a_heading_and_a_tagged_value_is_a_row_with_the_values_below_it() {
    let mut state = state_with_artists();
    let x = group(&groups_of(&state, FLAT), "x").clone();
    assert!(
        !x.rows.iter().any(|row| row.label.is_empty()),
        "the axis itself is a heading, not a row: {:?}",
        row_paths(std::slice::from_ref(&x))
    );

    let limits = x
        .rows
        .iter()
        .find(|row| row.label == "limits")
        .expect("the limits are a row");
    assert!(
        matches!(limits.editor, Editor::Choice { .. }),
        "a tagged value is chosen from a list: {:?}",
        limits.editor
    );

    state.record(&set(FLAT.0, "x.limits", Value::Limits(manual(0.0, 1.0))));
    let x = group(&groups_of(&state, FLAT), "x").clone();
    let bounds: Vec<(&str, usize)> = x
        .rows
        .iter()
        .filter(|row| row.label.starts_with("limits."))
        .map(|row| (row.label.as_str(), row.depth))
        .collect();
    assert_eq!(
        bounds,
        [("limits.max", 2), ("limits.min", 2)],
        "the bounds of manual limits are nested below them"
    );
}

// Why: editing the data of a plot by typing an array identifier invites a figure that
// refers to data that is the wrong shape or missing; the reference is therefore shown
// with the shape of what it refers to, and left alone.
#[test]
fn a_data_reference_is_read_only_and_carries_the_shape_of_its_array() {
    let groups = groups_of(&state_with_artists(), LINE);
    let x = &group(&groups, "x").rows[0];
    assert_eq!(x.path.to_string(), "x");
    match &x.editor {
        Editor::Data { shape } => assert_eq!(shape.as_deref(), Some(&[3usize][..])),
        other => panic!("the x data of a line is a data reference, not {other:?}"),
    }
}

// Why: the mark and the revert control are how the user tells their own changes from the
// figure's, and how they take one back; marking the wrong property, or none, makes the
// overlay invisible.
#[test]
fn exactly_the_properties_the_overlay_overrides_are_marked() {
    let mut state = state_with_artists();
    state.record(&set(FLAT.0, "frame.visible", Value::Bool(false)));

    let overridden: Vec<String> = groups_of(&state, FLAT)
        .iter()
        .flat_map(|group| group.rows.iter())
        .filter(|row| row.overridden)
        .map(|row| row.path.to_string())
        .collect();
    assert_eq!(overridden, ["frame.visible".to_owned()]);
}

// ---------------------------------------------------------------------------------
// From a widget to a transaction
// ---------------------------------------------------------------------------------

// Why: linked axes share their limits, and the property editor is another way to set
// them; if it set only the axes on screen, the link would be broken by editing rather
// than honoured, and the figure would disagree with itself.
#[test]
fn editing_the_limits_of_a_linked_axes_sets_every_axes_of_the_group() {
    let figure = figure_with(
        vec![axes_2d(2), axes_2d(3)],
        vec![link(Dimension::X, &[2, 3])],
    );
    let transaction = commit(
        &figure,
        NodeId(2),
        &path("x.limits"),
        Value::Limits(manual(1.0, 2.0)),
    );
    assert_eq!(
        transaction.edits.len(),
        2,
        "both axes of the group are set: {transaction:?}"
    );

    // A bound of the limits is set through the whole limits, so the group follows it too.
    let transaction = commit(
        &figure,
        NodeId(2),
        &path("x.limits.max"),
        Value::Double(7.0),
    );
    let mut figure = figure.clone();
    figure.apply(&transaction).expect("the limits are valid");
    assert_eq!(limits_of(&figure, 2, Dimension::X), manual(0.0, 7.0));
    assert_eq!(
        limits_of(&figure, 3, Dimension::X),
        manual(0.0, 7.0),
        "the linked axes follows"
    );
}

// Why: every other property belongs to the node the user is looking at and to nothing
// else, so committing one must be exactly one set of that property; anything more would
// change what the user did not touch.
#[test]
fn editing_any_other_property_is_one_set_of_that_property() {
    let figure = figure_with_artists();
    let transaction = commit(&figure, LINE, &path("visible"), Value::Bool(false));
    assert_eq!(transaction, set(LINE.0, "visible", Value::Bool(false)));
}

// ---------------------------------------------------------------------------------
// The parameters editor
// ---------------------------------------------------------------------------------

// Why: parameters are what make a collection of figures sortable and searchable, and
// they are the one property whose entries the user creates; adding, renaming, retyping,
// changing and removing must all reach the map that is committed.
#[test]
fn the_parameters_draft_adds_renames_retypes_changes_and_removes_entries() {
    let mut draft = ParametersDraft::of(&std::collections::BTreeMap::from([(
        "solver".to_owned(),
        Parameter::String("simple".to_owned()),
    )]));
    assert_eq!(draft.rows().len(), 1);

    draft.add();
    let fresh = draft.rows().len() - 1;
    draft.set_name(fresh, "reynolds_number");
    draft.set_kind(fresh, ParameterKind::Number);
    draft.set_text(fresh, "1e5");
    draft.set_text(0, "k–ω SST");
    assert_eq!(
        draft.to_map().expect("the draft is complete"),
        std::collections::BTreeMap::from([
            ("solver".to_owned(), Parameter::String("k–ω SST".to_owned())),
            ("reynolds_number".to_owned(), Parameter::Number(1.0e5)),
        ])
    );

    draft.set_name(0, "solver_name");
    draft.set_kind(fresh, ParameterKind::Integer);
    draft.set_text(fresh, "100000");
    assert_eq!(
        draft.to_map().expect("the draft is complete"),
        std::collections::BTreeMap::from([
            (
                "solver_name".to_owned(),
                Parameter::String("k–ω SST".to_owned())
            ),
            ("reynolds_number".to_owned(), Parameter::Integer(100_000)),
        ])
    );

    draft.remove(0);
    assert_eq!(
        draft.to_map().expect("the draft is complete"),
        std::collections::BTreeMap::from([(
            "reynolds_number".to_owned(),
            Parameter::Integer(100_000)
        )])
    );
}

// Why: a half-typed number and a name typed over another are ordinary states of an
// editor; committing them would write a figure the IR refuses or lose a parameter
// silently, so the draft must refuse to be committed and say why.
#[test]
fn the_parameters_draft_refuses_a_name_or_a_number_that_would_lose_or_break_an_entry() {
    let mut draft = ParametersDraft::of(&std::collections::BTreeMap::new());
    draft.add();
    draft.set_name(0, "");
    assert!(draft.to_map().is_err(), "an unnamed parameter is refused");

    draft.set_name(0, "n");
    draft.set_kind(0, ParameterKind::Integer);
    draft.set_text(0, "twelve");
    assert!(draft.to_map().is_err(), "an unparsable integer is refused");
    draft.set_text(0, "12");
    assert!(draft.to_map().is_ok());

    draft.add();
    draft.set_name(1, "n");
    assert!(draft.to_map().is_err(), "a repeated name is refused");

    draft.set_name(1, "m");
    draft.set_kind(1, ParameterKind::Number);
    draft.set_text(1, "inf");
    assert!(
        draft.to_map().is_err(),
        "a number that is not finite is refused"
    );
}

// ---------------------------------------------------------------------------------
// Selection, steps and refusals in the figure state
// ---------------------------------------------------------------------------------

fn hit_map_with_legend(artist: NodeId) -> HitMap {
    HitMap {
        axes: vec![hit_2d(FLAT.0, PLOT)],
        legend_entries: vec![LegendHit {
            legend: LegendOwner::Axes(FLAT),
            targets: vec![(FLAT, artist)],
            rect: Rect::new(60.0, 30.0, 20.0, 10.0),
        }],
        panels: vec![],
        artists: vec![],
        images: vec![],
        colourbars: vec![],
        bars: vec![],
        steps: vec![],
        cells: vec![],
    }
}

// Why: the canvas cannot yet pick a plot, so a legend entry is the only place on the
// canvas that names one; clicking it must select the plot as well as toggling it, or the
// inspector would still be showing something else.
#[test]
fn clicking_a_legend_entry_selects_the_artist_it_toggles() {
    let mut state = state_with_artists();
    let hit = hit_map_with_legend(LINE);

    assert!(
        state.click(&hit, Point::new(65.0, 35.0)),
        "the plot toggled"
    );

    assert_eq!(state.selection(), Some(LINE));
    assert!(
        !state
            .figure()
            .artist(LINE)
            .expect("the line is in the figure")
            .1
            .visible(),
        "the click still hides the plot"
    );
}

// Why: clicking an axes is how the user asks for the axes they are looking at, and it
// must not disturb the view; a click that also panned or reset would make selection
// dangerous.
#[test]
fn clicking_inside_an_axes_selects_it_without_changing_the_figure() {
    let mut state = state_with_artists();
    let before = state.figure().clone();
    let hit = HitMap {
        axes: vec![hit_2d(FLAT.0, PLOT)],
        legend_entries: vec![],
        panels: vec![],
        artists: vec![],
        images: vec![],
        colourbars: vec![],
        bars: vec![],
        steps: vec![],
        cells: vec![],
    };

    assert!(
        !state.click(&hit, Point::new(150.0, 70.0)),
        "selecting is not a change of the figure"
    );
    assert_eq!(state.selection(), Some(FLAT));
    assert_eq!(state.figure(), &before);

    assert!(!state.click(&hit, Point::new(1000.0, 1000.0)));
    assert_eq!(
        state.selection(),
        Some(FLAT),
        "a click outside every axes keeps the selection"
    );
}

// Why: the inspector shows the selected node while the user pans and zooms; a gesture
// that cleared or moved the selection would make the panel useless during navigation.
#[test]
fn the_selection_survives_a_gesture() {
    let mut state = state_with_artists();
    state.select(Some(SURFACE));
    let hit = HitMap {
        axes: vec![hit_2d(FLAT.0, PLOT)],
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
    state.drag_update(Point::new(140.0, 80.0));
    state.drag_end(Point::new(140.0, 80.0));

    assert_eq!(state.selection(), Some(SURFACE));
    assert!(state.can_undo(), "the gesture still happened");
}

// Why: a change the IR refuses must cost the user nothing: the figure must be what it
// was, the reason must be said where every other problem is said, and undo must still
// reach the change before it rather than an empty step.
#[test]
fn a_refused_edit_leaves_the_figure_unchanged_with_a_problem_and_no_undo_step() {
    let mut state = state_with_artists();
    state.try_record(&set(FLAT.0, "frame.visible", Value::Bool(false)));
    let before = state.figure().clone();
    assert_eq!(state.problems(), &[]);

    // Limits that are not increasing are refused by validation.
    let refused = state.try_record(&set(FLAT.0, "x.limits", Value::Limits(manual(4.0, 4.0))));

    assert!(!refused, "a refused edit changes nothing");
    assert_eq!(state.figure(), &before);
    assert_eq!(
        state.overlay().entries().len(),
        1,
        "the refused edit is not in the overlay"
    );
    assert_eq!(state.problems().len(), 1, "the reason is reported");
    assert_eq!(state.problems()[0].origin, Origin::Refused);
    assert_eq!(
        state.problems()[0].path.as_ref().map(ToString::to_string),
        Some("x.limits".to_owned()),
        "the problem names the property"
    );

    assert!(state.undo(), "the change before the refusal is still there");
    assert!(
        !state.can_undo(),
        "the refusal left no step of its own to undo"
    );
}

// Why: dragging a numeric field sends a change on every frame; each one must not be its
// own undo step, or undoing a drag would take dozens of presses, exactly as for a drag on
// the canvas.
#[test]
fn the_edits_of_one_drag_of_a_field_are_one_undo_step() {
    let mut state = state_with_artists();
    let before = state.figure().clone();

    state.begin_edit_step();
    for max in [2.0, 3.0, 4.0] {
        state.try_record(&set(SOLID.0, "x.limits", Value::Limits(manual(-1.0, max))));
    }
    state.end_edit_step();

    assert_eq!(
        limits_of(state.figure(), SOLID.0, Dimension::X),
        manual(-1.0, 4.0)
    );
    assert!(state.undo());
    assert_eq!(state.figure(), &before, "one undo restores the whole drag");
    assert!(!state.can_undo());
}

// Why: the revert control takes back one property; reverting through the figure state
// must remove that entry, leave the others, and show the source value again at once.
#[test]
fn reverting_a_property_removes_its_entry_and_shows_the_source_again() {
    let mut state = state_with_artists();
    let colourmap = "kind.continuous.colourmap.name";
    state.try_record(&set(
        SCALE.0,
        colourmap,
        Value::ColourmapName(ColourmapName::Grey),
    ));
    state.try_record(&set(LINE.0, "visible", Value::Bool(false)));
    assert_eq!(
        state.overlay().entries().len(),
        2,
        "both changes are recorded"
    );

    assert!(state.revert(SCALE, &path(colourmap)));

    assert_eq!(
        scale_colourmap(state.figure()),
        ColourmapName::Viridis,
        "the source colourmap is shown again"
    );
    assert_eq!(state.overlay().entries().len(), 1, "the other entry stays");
    assert!(
        !state.revert(SCALE, &path(colourmap)),
        "there is no second entry to revert"
    );
}

// ---------------------------------------------------------------------------------
// The panel on screen
// ---------------------------------------------------------------------------------

struct PanelHarnessState {
    figure: FigureState,
    panel: PropertyPanel,
}

/// The size of the window the panel is driven in, which is that of a window a user would
/// work in rather than one just big enough for the panel. It is tall enough to show every
/// row of the inspector of a series, the node with the most rows, without scrolling.
const WINDOW: egui::Vec2 = egui::vec2(520.0, 1280.0);

fn panel_harness(figure: Figure, selected: Option<NodeId>) -> Harness<'static, PanelHarnessState> {
    let mut state = FigureState::new(figure);
    state.select(selected);
    sized_panel_harness(state, WINDOW)
}

/// The panel, open on `state`, in a window of `size`.
fn sized_panel_harness(
    state: FigureState,
    size: egui::Vec2,
) -> Harness<'static, PanelHarnessState> {
    let mut panel = PropertyPanel::default();
    panel.open = true;
    Harness::builder().with_size(size).build_ui_state(
        |ui, state: &mut PanelHarnessState| {
            property_panel(ui, &mut state.panel, &mut state.figure);
        },
        PanelHarnessState {
            figure: state,
            panel,
        },
    )
}

/// The checkbox of the boolean property named `name` of the selected node itself. The name
/// is drawn beside the checkbox, in the left column of the row, so the accessibility tree
/// holds it twice: as the label that is read and as the name of the control it names. A
/// part of the node, such as its line, may hold a property of the same name, so the
/// checkbox is the one that stands in the row of the node's own property.
fn checkbox<'t>(
    harness: &'t Harness<'_, PanelHarnessState>,
    name: &'t str,
) -> egui_kittest::Node<'t> {
    let row = name_rect(harness, name).center().y;
    harness
        .get_all_by_role_and_label(egui::accesskit::Role::CheckBox, name)
        .min_by(|a, b| {
            let distance = |node: &egui_kittest::Node<'_>| (node.rect().center().y - row).abs();
            distance(a).total_cmp(&distance(b))
        })
        .expect("a checkbox of that name is drawn")
}

fn app_harness(figure: Figure) -> Harness<'static, ironlab_viewer::ViewerApp> {
    Harness::builder()
        .with_size(egui::vec2(900.0, 600.0))
        .build_eframe(|_cc| {
            ironlab_viewer::ViewerApp::new(vec![("flat.fig".to_owned(), figure)], TEXT.clone())
        })
}

// Why: the panel takes space from the canvas, so a figure must open showing only the
// figure; the toolbar button is the promise that the editor is there when it is wanted.
#[test]
fn the_properties_panel_is_hidden_until_the_toolbar_button_is_clicked() {
    let mut harness = app_harness(figure_with_artists());
    harness.run();

    assert!(
        harness.query_by_label("Axes (Speed)").is_none(),
        "the object tree is not shown until the panel is opened"
    );

    harness.get_by_label("Properties").click();
    harness.run();

    assert!(
        harness.query_by_label("Axes (Speed)").is_some(),
        "the panel shows the object tree"
    );

    harness.get_by_label("Properties").click();
    harness.run();
    assert!(
        harness.query_by_label("Axes (Speed)").is_none(),
        "it closes again"
    );
}

/// A position inside the canvas of a 900 × 600 harness while the property editor takes
/// the right-hand side: the figure is scaled to fit what is left, so this point lies
/// inside the plot rectangle of the first axes.
const CANVAS_POINT: egui::Pos2 = egui::pos2(200.0, 340.0);

// Why: the panel must take space from the canvas without taking its input; a gesture that
// stopped working, or worked against the wrong part of the figure, whenever the editor was
// open would make the two unusable together.
#[test]
fn a_gesture_on_the_canvas_still_works_while_the_panel_is_open() {
    let mut harness = app_harness(figure_with_artists());
    harness.run();
    harness.get_by_label("Properties").click();
    harness.run();

    harness.drag_at(CANVAS_POINT);
    harness.run();
    harness.hover_at(CANVAS_POINT + egui::vec2(40.0, 0.0));
    harness.run();
    harness.drop_at(CANVAS_POINT + egui::vec2(40.0, 0.0));
    harness.run();

    let state = harness.state().figure_state(0).expect("one figure");
    assert!(
        state.can_undo(),
        "the drag panned an axes and is one step of the history"
    );
    assert!(
        state
            .overlay()
            .entries()
            .iter()
            .all(|entry| entry.path.to_string().ends_with("limits")),
        "the drag set limits: {:?}",
        state.overlay().entries()
    );
}

// Why: the tree and the inspector are one editor; clicking a node must be what decides
// which node's properties are shown, or the tree would be decoration.
#[test]
fn selecting_a_node_in_the_tree_shows_that_node_in_the_inspector() {
    let mut harness = panel_harness(figure_with_artists(), Some(FIGURE));
    harness.run();

    harness.get_by_label("Series (Measured)").click();
    harness.run();

    assert_eq!(harness.state().figure.selection(), Some(LINE));
    assert!(
        harness.query_by_label_contains("node 4").is_some(),
        "the inspector names the kind and the identifier of the selected node"
    );
}

// Why: this is the whole point of the editor: a change made in it must reach the overlay
// through the same path as a gesture, change what is drawn, and leave the figure the user
// opened alone so that it can still be restored.
#[test]
fn toggling_a_checkbox_records_one_change_in_the_overlay_and_leaves_the_source_alone() {
    let mut harness = panel_harness(figure_with_artists(), Some(LINE));
    harness.run();

    checkbox(&harness, "visible").click();
    harness.run();

    let state = &harness.state().figure;
    assert!(
        !state
            .figure()
            .artist(LINE)
            .expect("the line is in the figure")
            .1
            .visible(),
        "the displayed figure hides the line"
    );
    assert!(
        state
            .source()
            .artist(LINE)
            .expect("the line is in the source")
            .1
            .visible(),
        "the source is untouched"
    );
    assert_eq!(state.overlay().entries().len(), 1);
    assert!(state.can_undo());
}

// Why: a property the user has changed must be distinguishable from one the figure
// defines, and takeable back in one click; a revert control on an unchanged property
// would offer to undo nothing.
#[test]
fn a_revert_control_appears_only_for_a_changed_property_and_takes_it_back() {
    let mut harness = panel_harness(figure_with_artists(), Some(LINE));
    harness.run();
    assert!(
        harness.query_by_label("Revert visible").is_none(),
        "an unchanged property has nothing to revert"
    );

    checkbox(&harness, "visible").click();
    harness.run();
    harness.get_by_label("Revert visible").click();
    harness.run();

    let state = &harness.state().figure;
    assert!(
        state
            .figure()
            .artist(LINE)
            .expect("the line is in the figure")
            .1
            .visible(),
        "reverting shows the figure's own value again"
    );
    assert!(state.overlay().entries().is_empty());
}

// Why: parameters are how a figure is found again among hundreds; the editor must be
// able to create one, and must commit the map as a whole so that the change is one entry
// of the overlay and one step of the history.
#[test]
fn adding_a_parameter_records_one_set_of_the_whole_map() {
    let mut harness = panel_harness(figure_with_artists(), Some(FIGURE));
    harness.run();

    harness.get_by_label("Add parameter").click();
    harness.run();

    let state = &harness.state().figure;
    assert_eq!(
        state.overlay().entries().len(),
        1,
        "the whole map is one entry"
    );
    assert_eq!(state.overlay().entries()[0].path.to_string(), "parameters");
    assert_eq!(
        state.figure().parameters.len(),
        1,
        "the figure gains the parameter"
    );
    assert!(
        state.source().parameters.is_empty(),
        "the source is untouched"
    );
}

// Why: the inspector draws whatever the registry lists, so a property type it has no
// editor for, or a value it reads wrongly, shows up only when a node of that kind is
// selected; every kind of node and every kind of value must therefore be drawn at least
// once, and drawing must change nothing by itself.
#[test]
fn the_panel_draws_every_kind_of_node_without_changing_the_figure() {
    let figure = figure_with_every_artist();
    let expected = figure.clone();
    let rows = tree_rows(&figure);
    let kinds: std::collections::BTreeSet<NodeKind> = rows
        .iter()
        .filter(|row| row.node.is_some())
        .map(|row| row.kind)
        .collect();
    assert_eq!(
        kinds,
        NodeKind::ALL.into_iter().collect(),
        "the figure holds every kind of node"
    );
    let nodes: Vec<NodeId> = rows.iter().filter_map(|row| row.node).collect();

    for node in nodes {
        let mut harness = panel_harness(figure.clone(), Some(node));
        harness.run();
        let state = &harness.state().figure;
        assert_eq!(
            state.figure(),
            &expected,
            "drawing the properties of {node} changed the figure"
        );
        assert!(
            state.overlay().entries().is_empty(),
            "drawing the properties of {node} recorded a change"
        );
        assert!(
            !groups_of(state, node).is_empty(),
            "{node} has properties to show"
        );
    }
}

/// The widget of a given role that holds a given value, such as the text field of an
/// axes title or a combo box showing the choice it has; the run of text inside a widget
/// carries the same value, so the role tells them apart.
fn widget_showing<'t>(
    harness: &'t Harness<'_, PanelHarnessState>,
    role: egui::accesskit::Role,
    value: &'t str,
) -> egui_kittest::Node<'t> {
    use egui_kittest::kittest::NodeT;
    harness
        .get_all_by_value(value)
        .find(|node| node.accesskit_node().role() == role)
        .unwrap_or_else(|| panic!("no {role:?} shows {value:?}"))
}

/// The text field of the title of an axes, found by the text it holds.
fn title_field<'t>(
    harness: &'t Harness<'_, PanelHarnessState>,
    content: &'t str,
) -> egui_kittest::Node<'t> {
    widget_showing(harness, egui::accesskit::Role::TextInput, content)
}

// Why: a text field sends a change on every keystroke, and each one reaches the overlay;
// undoing a title typed in must take back the title, not the last letter. The step is
// held open while the field has the keyboard and must be closed when it is left, even
// when it is left by selecting another object, or every later change would join it.
#[test]
fn typing_into_a_text_field_is_one_undo_step_that_closes_when_the_field_is_left() {
    let mut harness = panel_harness(figure_with_artists(), Some(FLAT));
    harness.run();

    title_field(&harness, "Speed").focus();
    harness.run();
    title_field(&harness, "Speed").type_text("y");
    harness.run();
    title_field(&harness, "Speedy").type_text("!");
    harness.run();

    let title = |state: &FigureState| {
        state
            .figure()
            .axes(FLAT)
            .expect("the axes is in the figure")
            .title
            .clone()
            .map(|title| title.text.content)
    };
    assert_eq!(
        title(&harness.state().figure),
        Some("Speedy!".to_owned()),
        "every keystroke reached the figure"
    );
    assert_eq!(harness.state().figure.overlay().entries().len(), 1);
    assert!(
        !harness.state().figure.can_undo(),
        "the step is still open while the field has the keyboard"
    );

    // Selecting another object takes the field away, which must close the step.
    harness.get_by_label("Series (Measured)").click();
    harness.run();
    assert!(harness.state().figure.can_undo());

    assert!(harness.state_mut().figure.undo());
    assert_eq!(
        title(&harness.state().figure),
        Some("Speed".to_owned()),
        "one undo takes back the whole title"
    );
}

// Why: a combo box is the only way to change a colourmap, a scale or the kind of a value,
// and its entries come from the choices the IR offers; if picking one did not commit the
// value behind its label, every such property would be unreachable.
#[test]
fn choosing_from_a_combo_box_commits_the_value_behind_its_label() {
    let mut harness = panel_harness(figure_with_artists(), Some(SCALE));
    harness.run();

    widget_showing(&harness, egui::accesskit::Role::ComboBox, "Viridis").scroll_to_me();
    harness.run();
    widget_showing(&harness, egui::accesskit::Role::ComboBox, "Viridis").click();
    harness.run();
    harness.run();
    harness.get_by_label("Grey").click();
    harness.run();

    let state = &harness.state().figure;
    assert_eq!(scale_colourmap(state.figure()), ColourmapName::Grey);
    assert_eq!(state.overlay().entries().len(), 1);
    assert_eq!(
        state.overlay().entries()[0].path.to_string(),
        "kind.continuous.colourmap.name"
    );
    assert_eq!(
        scale_colourmap(state.source()),
        ColourmapName::Viridis,
        "the source keeps its colourmap"
    );
}

// Why: a choice the figure cannot act on is listed so that the user can see it exists and
// read what would make it available, which is worth nothing if clicking it changes the
// figure anyway. The entry must therefore be drawn disabled and must commit nothing.
#[test]
fn a_choice_that_cannot_be_taken_is_disabled_in_the_combo_box_and_commits_nothing() {
    let mut harness = panel_harness(figure_with_artists(), Some(LINE));
    harness.run();

    widget_showing(&harness, egui::accesskit::Role::ComboBox, "Automatic").scroll_to_me();
    harness.run();
    widget_showing(&harness, egui::accesskit::Role::ComboBox, "Automatic").click();
    harness.run();
    harness.run();

    {
        let colourmapped = harness.get_by_label("Colourmapped");
        assert!(
            colourmapped.accesskit_node().is_disabled(),
            "a line cannot be coloured by the colourmap, so the entry must be disabled"
        );
        assert!(
            !harness
                .get_by_label("Fixed colour")
                .accesskit_node()
                .is_disabled(),
            "a colour the line can take must stay live in the same list"
        );
        colourmapped.click();
    }
    harness.run();

    let state = &harness.state().figure;
    assert!(
        state.overlay().entries().is_empty(),
        "clicking a disabled choice changed the figure: {:?}",
        state.overlay().entries()
    );
    assert!(!state.can_undo(), "nothing was recorded to undo");
}

// ---------------------------------------------------------------------------------
// Properties that the panel shows but does not change
// ---------------------------------------------------------------------------------

/// The row of a group whose label is `label`, or a panic naming the labels there are.
fn row<'a>(groups: &'a [PropertyGroup], group_name: &str, label: &str) -> &'a PropertyRow {
    let found = group(groups, group_name);
    found
        .rows
        .iter()
        .find(|row| row.label == label)
        .unwrap_or_else(|| {
            let labels: Vec<&str> = found.rows.iter().map(|row| row.label.as_str()).collect();
            panic!("the group {group_name:?} has no row {label:?}; it has {labels:?}")
        })
}

/// The labels a property offers in its combo box, or a panic when it offers none.
fn offered(groups: &[PropertyGroup], group_name: &str, label: &str) -> Vec<&'static str> {
    match &row(groups, group_name, label).editor {
        Editor::Choice { offered } => offered.iter().map(|choice| choice.label).collect(),
        other => panic!("{group_name}.{label} is not chosen from a list: {other:?}"),
    }
}

/// One choice a property offers, found by its label, or a panic naming the choices there
/// are.
fn choice<'a>(
    groups: &'a [PropertyGroup],
    group_name: &str,
    label: &str,
    choice_label: &str,
) -> &'a Choice {
    match &row(groups, group_name, label).editor {
        Editor::Choice { offered } => offered
            .iter()
            .find(|choice| choice.label == choice_label)
            .unwrap_or_else(|| {
                let labels: Vec<&str> = offered.iter().map(|choice| choice.label).collect();
                panic!("{group_name}.{label} offers no {choice_label:?}; it offers {labels:?}")
            }),
        other => panic!("{group_name}.{label} is not chosen from a list: {other:?}"),
    }
}

// Why: a colourmapped colour promises that the plot is coloured by its data, and the scene
// compiler can keep that promise only where the IR gives it a value to look the colour up
// by. Removing the choice where it cannot be honoured would hide from the user that data
// colouring exists at all, so it is listed everywhere and marked where it cannot be taken;
// marking it where a surface face uses it would take away the reason a surface is drawn in
// colour. Bars with colour data colour their faces and outlines by it as a series colours
// its markers, while stairs have no colour data and so cannot be colourmapped.
#[test]
fn a_colourmapped_colour_is_listed_everywhere_and_available_only_where_it_colours_by_data() {
    let state = FigureState::new(figure_with_every_artist());
    let (line, markers, contour, quiver, surface) =
        (NodeId(3), NodeId(4), NodeId(5), NodeId(6), NodeId(7));
    let (bars, stairs) = (NodeId(15), NodeId(16));

    // A series without colour data, a quiver and stairs have no value to look a colour up by.
    for (node, group_name, label) in [
        (line, "line", "colour"),
        (line, "marker", "face.colour"),
        (line, "marker", "edge.colour"),
        (quiver, "line", "colour"),
        (stairs, "line", "colour"),
        (stairs, "fill", "colour"),
    ] {
        let labels = offered(&groups_of(&state, node), group_name, label);
        assert!(
            labels.contains(&"Colourmapped"),
            "{group_name}.{label} of node {node} hides a colour instead of disabling it: \
             {labels:?}"
        );
        assert!(
            labels.contains(&"Fixed colour") && labels.contains(&"Automatic"),
            "{group_name}.{label} of node {node} lost the colours it can use: {labels:?}"
        );
        let reason = choice(&groups_of(&state, node), group_name, label, "Colourmapped")
            .unavailable
            .unwrap_or_else(|| {
                panic!("{group_name}.{label} of node {node} offers a colour it cannot use")
            });
        assert!(
            reason.contains("colourmap") && reason.ends_with('.'),
            "{group_name}.{label} of node {node} gives no usable reason: {reason}"
        );
    }

    // A series with colour data colours its line and its markers by it (#19), and bars with
    // colour data their faces and outlines.
    for (node, group_name, label) in [
        (contour, "line", "colour"),
        (contour, "fill", "colour"),
        (surface, "face", "colour"),
        (surface, "edge", "colour"),
        (markers, "line", "colour"),
        (markers, "marker", "face.colour"),
        (markers, "marker", "edge.colour"),
        (bars, "face", "colour"),
        (bars, "edge", "colour"),
    ] {
        assert!(
            choice(&groups_of(&state, node), group_name, label, "Colourmapped").available(),
            "{group_name}.{label} of node {node} cannot be coloured by its data"
        );
    }

    // The bands of a contour take their colours from the colour scale alone, so a fixed
    // colour is listed there with the reason it cannot be taken, while the isolines, which
    // may be drawn in one colour, keep it.
    let reason = choice(
        &groups_of(&state, contour),
        "fill",
        "colour",
        "Fixed colour",
    )
    .unavailable
    .expect("the bands of a contour offer a fixed colour they cannot use");
    assert!(
        reason.contains("colour scale") && reason.ends_with('.'),
        "the fixed colour of the bands of a contour gives no usable reason: {reason}"
    );
    assert!(
        choice(
            &groups_of(&state, contour),
            "line",
            "colour",
            "Fixed colour"
        )
        .available(),
        "the isolines of a contour cannot be drawn in one colour"
    );
}

// Why: a series coloured by data names the arrays of its colours and sizes, which are data
// like its coordinates, so the inspector must list them, with the scale they are mapped
// through, as references the editor shows rather than changes; a series whose rows lost them
// would hide that it is coloured or sized by data at all.
#[test]
fn a_series_lists_its_colour_and_size_data_and_its_scale_as_references() {
    let state = FigureState::new(figure_with_every_artist());
    let groups = groups_of(&state, NodeId(4));
    for name in ["colour", "size_pt"] {
        let editor = &row(&groups, name, "").editor;
        assert_eq!(
            *editor,
            Editor::Data {
                shape: Some(vec![3])
            },
            "{name} of a series is shown as the array it names, not edited"
        );
    }
    let editor = &row(&groups, "colour_scale", "").editor;
    assert!(
        matches!(editor, Editor::ReadOnly { .. }),
        "the colour scale of a series is shown as a reference, not edited: {editor:?}"
    );
}

// Why: a binning record says how a histogram was made from its samples (its bins, range, normalisation and the
// samples it counted and left out), which only the program that binned the samples knows; the bars, steps or cells
// drawn are its result. The viewer views figures rather than building them, so the record of bars, of stairs and of
// cells must be shown, every row of it with the reason it cannot be changed, rather than offering a control that
// would change the description without rebinning the data it describes.
#[test]
fn the_binning_record_of_bars_stairs_and_cells_is_shown_read_only_and_says_why() {
    let state = FigureState::new(figure_with_every_artist());
    for (node, kind) in [
        (NodeId(15), NodeKind::Bar),
        (NodeId(16), NodeKind::Stairs),
        (NodeId(17), NodeKind::Cells),
    ] {
        let groups = groups_of(&state, node);
        let binning = group(&groups, "binning");
        let read_only: Vec<&PropertyRow> = binning
            .rows
            .iter()
            .filter(|row| matches!(row.editor, Editor::ReadOnly { .. }))
            .collect();
        assert!(
            !read_only.is_empty(),
            "{kind:?}: the record is shown, not hidden: {:?}",
            binning.rows
        );
        for row in &binning.rows {
            match row.editor {
                Editor::Group => {}
                Editor::ReadOnly { reason } => {
                    assert!(
                        !reason.is_empty() && reason.ends_with('.'),
                        "{kind:?}: binning.{} gives no usable reason: {reason:?}",
                        row.label
                    );
                    assert_eq!(
                        read_only_reason(kind, &row.path),
                        Some(reason),
                        "{kind:?}: the reason the panel shows is the one the inspector states"
                    );
                }
                ref other => panic!("{kind:?}: binning.{} can be edited: {other:?}", row.label),
            }
        }
    }
}

// Why: the tile layout is the frame the program placed its axes in, and the editor
// changes the properties of those axes rather than the structure around them. Showing a
// control that adds a row would offer a figure the panel cannot finish making.
#[test]
fn the_tile_layout_is_shown_read_only_and_says_why() {
    let state = state_with_artists();
    let groups = groups_of(&state, FIGURE);
    for label in ["rows", "cols"] {
        let row = row(&groups, "layout", label);
        let Editor::ReadOnly { reason } = row.editor else {
            panic!("layout.{label} is editable: {:?}", row.editor);
        };
        assert!(
            reason.contains("program that builds the figure"),
            "the reason must say where the layout comes from: {reason}"
        );
    }
    assert_eq!(
        read_only_reason(NodeKind::Figure, &path("layout.rows")),
        match row(&groups, "layout", "rows").editor {
            Editor::ReadOnly { reason } => Some(reason),
            _ => None,
        },
        "the reason the panel shows is the one the inspector states"
    );
}

// Why: where an axes sits in the tile layout is part of the structure of the figure, which
// the program that builds it defines, exactly as the rows and columns of the layout are.
// The viewer views figures rather than building them, so the cell is shown with the reason
// it cannot be changed rather than offering controls that would rearrange the figure.
#[test]
fn the_cell_of_an_axes_is_read_only_and_says_why() {
    let state = state_with_artists();
    for label in ["row", "col", "row_span", "col_span"] {
        let reason = read_only_reason(NodeKind::Axes, &path(&format!("cell.{label}")))
            .unwrap_or_else(|| panic!("cell.{label} must be read-only"));
        assert!(
            reason.contains("program that builds the figure"),
            "cell.{label} must say who does set it: {reason}"
        );
        assert_eq!(
            row(&groups_of(&state, FLAT), "cell", label).editor,
            Editor::ReadOnly { reason },
            "cell.{label} must be shown with the reason rather than a control"
        );
    }
}

// Why: the marker size of a series is the one size of its markers when it has no size data
// and the size of its legend key when it has some (#19), so it is never overridden and must
// keep its control on every series, sized by data or not; a locked row would remove the
// only way to set it.
#[test]
fn the_marker_size_of_every_series_is_editable() {
    let state = FigureState::new(figure_with_every_artist());
    let (line, sized) = (NodeId(3), NodeId(4));
    assert!(
        read_only_reason(NodeKind::Series, &path("marker.size_pt")).is_none(),
        "a series draws its markers, or its legend key, at the size of its marker style"
    );
    for node in [line, sized] {
        assert!(
            matches!(
                row(&groups_of(&state, node), "marker", "size_pt").editor,
                Editor::Number { .. }
            ),
            "the marker size of node {node} must keep its control"
        );
    }
}

// Why: a read-only row with nothing to say for itself looks like a control that is
// broken; the user must be able to find out why the value cannot be changed here.
#[test]
fn every_read_only_property_carries_a_reason() {
    let state = FigureState::new(figure_with_every_artist());
    let mut seen = 0;
    for node in (1..=13).map(NodeId) {
        for group in groups_of(&state, node) {
            for row in group.rows {
                if let Editor::ReadOnly { reason } = row.editor {
                    seen += 1;
                    assert!(
                        reason.len() > 40 && reason.ends_with('.'),
                        "the reason for {} is not a sentence: {reason:?}",
                        row.path
                    );
                }
            }
        }
    }
    assert!(seen > 0, "the figure has read-only properties to check");
}

// Why: an image is placed by a plane and two pixel ranges, a scalar image maps its numbers
// through a colour scale whose categories each hold a policy, and the inspector is where a
// user reads those off a figure. The kinds must be named as a user would say them; the
// placement and each range must be headings whose members are the rows beneath them, never
// a value printed through Debug; the plane must be chosen from the three planes; the pixels
// and values must be shown read-only with their shape like every other data reference; and
// clamping must be listed disabled at the non-finite category of a scale with its reason,
// as the IR marks it, and live at the others.
#[test]
fn the_inspector_shows_an_image_by_its_placement_headings_and_disables_clamping_where_it_means_nothing()
 {
    const IMAGE: NodeId = NodeId(8);
    const INDEXED_IMAGE: NodeId = NodeId(9);
    const MAPPED_IMAGE: NodeId = NodeId(10);
    const CONTINUOUS_SCALE: NodeId = NodeId(12);
    const INDEXED_SCALE: NodeId = NodeId(13);
    assert_eq!(kind_name(NodeKind::Image), "Image");
    assert_eq!(kind_name(NodeKind::ScalarImage), "Scalar image");
    assert_eq!(kind_name(NodeKind::ColourScale), "Colour scale");

    let figure = figure_with_every_artist();
    let labels: Vec<String> = tree_rows(&figure)
        .into_iter()
        .filter(|row| row.depth == 2 && row.kind != NodeKind::DataArray)
        .filter(|row| row.kind != NodeKind::Panel)
        .map(|row| row.label)
        .collect();
    assert_eq!(
        &labels[labels.len() - 6..],
        [
            "Image",
            "Scalar image",
            "Scalar image",
            "Bar",
            "Stairs",
            "Cells"
        ],
        "the images are the last three artists of the three-dimensional axes, which the \
         artists of the two-dimensional axes follow"
    );

    let state = FigureState::new(figure);
    for (node, data, shape) in [
        (IMAGE, "pixels", vec![2usize, 2, 4]),
        (INDEXED_IMAGE, "values", vec![3, 3]),
        (MAPPED_IMAGE, "values", vec![3, 3]),
    ] {
        let groups = groups_of(&state, node);
        let placement = group(&groups, "placement");
        let labels: Vec<&str> = placement
            .rows
            .iter()
            .map(|row| row.label.as_str())
            .collect();
        assert!(
            !labels.contains(&""),
            "the placement of {node} is a heading, not a row: {labels:?}"
        );
        for range in ["columns", "rows"] {
            assert!(
                !placement
                    .rows
                    .iter()
                    .any(|row| row.label == range && row.value != Value::Unset),
                "{range} of {node} is a heading, not a row: {labels:?}"
            );
            for centre in ["first", "last"] {
                let centre_row = row(&groups, "placement", &format!("{range}.{centre}"));
                assert_eq!(
                    centre_row.depth, 2,
                    "{range}.{centre} of {node} lies below {range}"
                );
                assert!(
                    matches!(centre_row.editor, Editor::Number { .. }),
                    "{range}.{centre} of {node} is a number: {:?}",
                    centre_row.editor
                );
            }
        }
        assert_eq!(
            offered(&groups, "placement", "plane"),
            ["Plane xy", "Plane xz", "Plane yz"],
            "the plane of {node} is chosen from the three planes"
        );
        match &row(&groups, data, "").editor {
            Editor::Data { shape: found } => assert_eq!(
                found.as_deref(),
                Some(shape.as_slice()),
                "the {data} of {node} carry their shape"
            ),
            other => panic!("the {data} of {node} are a data reference, not {other:?}"),
        }
        for word in painted_words(figure_with_every_artist(), node) {
            assert!(
                !word.contains('{') && !word.contains("Placement("),
                "the panel paints a value of {node} through Debug: {word:?}"
            );
        }
    }

    for (node, categories) in [
        (
            CONTINUOUS_SCALE,
            &[
                ("kind", "continuous.below.policy"),
                ("kind", "continuous.above.policy"),
                ("non_finite", "policy"),
            ][..],
        ),
        (
            INDEXED_SCALE,
            &[("kind", "indexed.outside.policy"), ("non_finite", "policy")][..],
        ),
    ] {
        let groups = groups_of(&state, node);
        for &(group_name, label) in categories {
            assert_eq!(
                offered(&groups, group_name, label),
                ["Strict", "Transparent", "Clamp", "Fixed colour"],
                "{group_name}.{label} of {node} offers every policy"
            );
            let clamp = choice(&groups, group_name, label, "Clamp");
            assert_eq!(
                clamp.available(),
                group_name != "non_finite",
                "{group_name}.{label} of {node} marks clamping wrongly: {:?}",
                clamp.unavailable
            );
        }
        let reason = choice(&groups, "non_finite", "policy", "Clamp")
            .unavailable
            .expect("clamping cannot be taken for non-finite values");
        assert!(
            reason.contains("non-finite") && reason.ends_with('.'),
            "the reason must say what a non-finite value lacks: {reason}"
        );
    }
}

// Why: the data a plot draws is read-only for the same reason the tile layout is, so it
// must be shown the same way and say so in the same words. The reason lives beside the
// others rather than in the panel, so that the rule has one statement rather than one per
// kind of row.
#[test]
fn a_data_reference_carries_the_same_kind_of_reason_as_every_other_read_only_row() {
    assert!(
        DATA_REASON.len() > 40 && DATA_REASON.ends_with('.'),
        "the reason a data reference cannot be changed is not a sentence: {DATA_REASON:?}"
    );
    assert!(
        DATA_REASON.contains("program that builds the figure"),
        "the reason must say where the data comes from: {DATA_REASON}"
    );
    let state = FigureState::new(figure_with_every_artist());
    let references = groups_of(&state, NodeId(3))
        .iter()
        .flat_map(|group| group.rows.iter())
        .filter(|row| matches!(row.editor, Editor::Data { .. }))
        .count();
    assert!(references > 0, "a line refers to the data it draws");
}

// ---------------------------------------------------------------------------------
// What the panel paints
// ---------------------------------------------------------------------------------

/// One run of text the panel paints.
#[derive(Clone, Debug)]
struct Painted {
    /// The characters painted.
    text: String,
    /// The colour they are painted in.
    colour: egui::Color32,
    /// Where they are painted.
    rect: egui::Rect,
}

/// Every run of text the panel paints for a node.
///
/// The panel is run through an egui context of its own rather than through the
/// accessibility harness, because what is asked of it here is what reaches the screen: the
/// characters themselves and the colour they are drawn in, neither of which the
/// accessibility tree carries.
fn painted_text(figure: Figure, node: NodeId) -> Vec<Painted> {
    let ctx = egui::Context::default();
    ironlab_viewer::style::apply(&ctx);
    ctx.set_theme(egui::Theme::Dark);
    let mut state = FigureState::new(figure);
    state.select(Some(node));
    let mut panel = PropertyPanel::default();
    panel.open = true;
    let input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, WINDOW)),
        ..egui::RawInput::default()
    };
    let mut runs = Vec::new();
    // egui lays a panel out over two passes; the second draws where the first decided, so
    // it is the pass whose text is read.
    for _ in 0..2 {
        let mut output = ctx.run_ui(input.clone(), |ui| {
            property_panel(ui, &mut panel, &mut state);
        });
        output.textures_delta.clear();
        runs.clear();
        for clipped in &output.shapes {
            collect_painted_text(&clipped.shape, &mut runs);
        }
    }
    runs
}

/// Adds every run of text in a shape, and in the shapes it holds, to `runs`.
fn collect_painted_text(shape: &egui::Shape, runs: &mut Vec<Painted>) {
    match shape {
        egui::Shape::Vec(shapes) => {
            for shape in shapes {
                collect_painted_text(shape, runs);
            }
        }
        egui::Shape::Text(text) => {
            let chosen = text.override_text_color.or_else(|| {
                text.galley
                    .job
                    .sections
                    .first()
                    .map(|section| section.format.color)
            });
            let colour = match chosen {
                Some(colour) if colour != egui::Color32::PLACEHOLDER => colour,
                _ => text.fallback_color,
            };
            runs.push(Painted {
                text: text.galley.text().to_owned(),
                colour,
                rect: egui::Rect::from_min_size(text.pos, text.galley.size()),
            });
        }
        _ => {}
    }
}

/// The words the panel paints, without their colours or positions.
fn painted_words(figure: Figure, node: NodeId) -> Vec<String> {
    painted_text(figure, node)
        .into_iter()
        .map(|painted| painted.text)
        .collect()
}

// Why: a value that is only a container of other values — the cell an axes occupies, the
// size of a figure, the style of a line, of a fill or of a marker — has nothing of its own to show,
// because what it holds is the rows beneath it. Writing the value beside the heading puts
// the field names of the IR on screen, which is what the reader saw as "Cell(Cell { row"
// where the panel should say "cell". The rule is asked of a container that is read-only
// and of containers that are not, because it is the container that decides, not what may
// be done to it.
#[test]
fn a_composite_property_is_a_heading_that_carries_its_name_alone() {
    for (node, name, members) in [
        (FLAT, "cell", &["col", "col_span", "row", "row_span"][..]),
        (FIGURE, "size", &["height_mm", "width_mm"][..]),
        (
            LINE,
            "line",
            &["colour", "dash", "opacity", "visible", "width_pt"][..],
        ),
        (LINE, "fill", &["colour", "opacity", "visible"][..]),
        (
            LINE,
            "marker",
            &[
                "edge.colour",
                "edge.dash",
                "edge.opacity",
                "edge.visible",
                "edge.width_pt",
                "face.colour",
                "face.opacity",
                "face.visible",
                "shape",
                "size_pt",
                "visible",
            ][..],
        ),
    ] {
        let groups = groups_of(&FigureState::new(figure_with_artists()), node);
        let group = group(&groups, name);
        let labels: Vec<&str> = group.rows.iter().map(|row| row.label.as_str()).collect();
        assert_eq!(
            labels, members,
            "{name} is a heading whose members are the rows beneath it"
        );
        assert!(
            group.rows.iter().all(|row| !row.label.is_empty()),
            "{name} keeps no row of its own, which is what would carry a value beside the \
             heading: {labels:?}"
        );
    }

    // The camera of a three-dimensional axes is a container nested inside a tagged value,
    // so it is reached through the projection rather than at the top level.
    let solid = groups_of(&FigureState::new(figure_with_artists()), SOLID);
    let projection = group(&solid, "projection");
    assert!(
        !projection
            .rows
            .iter()
            .any(|row| row.label == "view3d" && row.value != Value::Unset),
        "the camera is a heading, not a row: {:?}",
        row_paths(std::slice::from_ref(projection))
    );

    // Nothing the panel paints for an axes may be a value written through Debug, whose
    // braces and field names are what gave the fault away.
    for word in painted_words(figure_with_artists(), FLAT) {
        assert!(
            !word.contains('{') && !word.contains("Cell("),
            "the panel paints a value through Debug: {word:?}"
        );
    }
}

// Why: a read-only row is the panel's answer to "why can I not change this?", and the
// answer is the value as it stands, quietened so that it does not read as a control, with
// the reason on hover. Anything else in the row — a lock, a badge — adds no information,
// and the lock the row once carried was a character the fonts do not have, so it reached
// the screen as an empty box.
#[test]
fn a_read_only_property_is_its_value_dimmed_with_the_reason_on_hover() {
    const VALUE: &str = "no linked axes";
    let painted = painted_text(figure_with_artists(), FIGURE);
    let value = painted
        .iter()
        .find(|painted| painted.text == VALUE)
        .unwrap_or_else(|| {
            let words: Vec<&str> = painted.iter().map(|run| run.text.as_str()).collect();
            panic!("the groups of linked axes are not shown; the panel says {words:?}")
        });
    assert_eq!(
        value.colour,
        ironlab_viewer::style::WEAK_TEXT,
        "a read-only value is drawn in the colour of quiet text, not that of a control"
    );

    // The row holds the name of the property and its value, and nothing else. The runs
    // drawn across the row are what says so, because the lock that was removed was a run
    // of its own beside the value.
    let across: Vec<&str> = painted
        .iter()
        .filter(|run| {
            run.rect.center().y > value.rect.min.y && run.rect.center().y < value.rect.max.y
        })
        .map(|run| run.text.as_str())
        .collect();
    assert_eq!(
        across,
        ["links", VALUE],
        "a read-only row is its name and its value, with nothing beside them"
    );

    // Hovering the value says why the property cannot be changed here.
    let mut harness = panel_harness(figure_with_artists(), Some(FIGURE));
    harness.run();
    harness
        .get_by_role_and_label(egui::accesskit::Role::Label, VALUE)
        .hover();
    harness.run();
    harness.get_by_label_contains("program that builds the figure");
}

// Why: a character the loaded fonts do not have is drawn as an empty box, which tells the
// reader nothing and reads as a fault in the program. The panel is the densest part of the
// interface and the place the fault appeared, so every character it paints must be one the
// style has listed and the fonts are checked against.
#[test]
fn the_panel_paints_no_character_outside_the_listed_ones() {
    let listed = ironlab_viewer::style::INTERFACE_CHARACTERS;
    for node in [FIGURE, FLAT, SOLID, LINE, SCATTER, SURFACE] {
        for word in painted_words(figure_with_artists(), node) {
            for character in word.chars() {
                assert!(
                    character.is_ascii() || listed.contains(&character),
                    "the panel paints {character:?} in {word:?}, which is not in \
                     style::INTERFACE_CHARACTERS and is therefore not checked against the \
                     fonts"
                );
            }
        }
    }
}

// ---------------------------------------------------------------------------------
// The order the inspector is read in
// ---------------------------------------------------------------------------------

/// Whether names are in order, ignoring case.
fn ordered(names: &[&str]) -> bool {
    names
        .windows(2)
        .all(|pair| pair[0].to_lowercase() <= pair[1].to_lowercase())
}

// Why: a node has thirty-odd properties, and the reader arrives knowing the name of the
// one they want. Ordering by that name is what lets them find it without reading every
// row; the order the registry happens to list properties in is an accident of how the IR
// is written and tells the reader nothing. The headings and the properties that belong to
// no group are ordered together, because both are read at the left edge of the panel and
// the reader does not know which of the two the property they want will be.
#[test]
fn the_inspector_is_ordered_by_the_names_it_shows() {
    let state = state_with_artists();
    for node in [FIGURE, FLAT, SOLID, LINE] {
        let groups = groups_of(&state, node);
        assert!(
            groups.len() > 3,
            "this node must have several groups to order"
        );
        let names: Vec<&str> = groups.iter().map(|group| group.name.as_str()).collect();
        assert!(
            ordered(&names),
            "the headings and the ungrouped rows are one alphabetical list: {names:?}"
        );
        for group in &groups {
            let labels: Vec<&str> = group.rows.iter().map(|row| row.label.as_str()).collect();
            assert!(
                ordered(&labels),
                "the rows of {} are ordered among themselves: {labels:?}",
                group.name
            );
        }
    }

    // The three-dimensional axes is the node with the most groups, and mixes headings
    // (cell, frame, x, y, z) with properties that belong to no group (aspect_adjust, title).
    let names: Vec<String> = groups_of(&state, SOLID)
        .iter()
        .map(|group| group.name.clone())
        .collect();
    assert_eq!(
        names,
        [
            "aspect",
            "aspect_adjust",
            "cell",
            "colourbar",
            "frame",
            "legend",
            "projection",
            "title",
            "x",
            "y",
            "z"
        ],
        "the headings and the ungrouped rows of an axes are one alphabetical list"
    );
    assert_eq!(
        group(&groups_of(&state, SOLID), "cell")
            .rows
            .iter()
            .map(|row| row.label.as_str())
            .collect::<Vec<&str>>(),
        ["col", "col_span", "row", "row_span"],
        "the members of a group are ordered among themselves"
    );
}

// Why: the object tree is not a list to be searched by name but a picture of the figure:
// the axes are listed in the order they are drawn, and each plot in the order it is drawn
// over the one before. Sorting it would destroy the one thing it says that a list of names
// cannot, which is which plot is drawn on top of which.
#[test]
fn the_object_tree_keeps_drawing_order_rather_than_taking_the_inspectors() {
    let figure = figure_with_artists();
    let labels: Vec<String> = tree_rows(&figure)
        .into_iter()
        .map(|row| row.label)
        .collect();
    assert_eq!(
        labels,
        [
            "Figure",
            "Data arrays",
            "Data array (3)",
            "Data array (3)",
            "Data array (3)",
            "Data array (2)",
            "Data array (2 × 3)",
            "Colour scales",
            "Colour scale (continuous)",
            "Axes (Speed)",
            "Series (Measured)",
            "Series",
            "Axes (row 0, col 1)",
            "Surface",
        ],
        "the tree is in drawing order"
    );
    let mut alphabetical = labels.clone();
    alphabetical.sort_by_key(|label| label.to_lowercase());
    assert_ne!(
        labels, alphabetical,
        "this figure must be one whose drawing order differs from its alphabetical order, \
         or the test proves nothing"
    );
}

// ---------------------------------------------------------------------------------
// Taking back every change
// ---------------------------------------------------------------------------------

/// A state with one change of each kind the viewer records: a limit, a visibility and a
/// property edited in the panel.
fn state_with_three_changes() -> FigureState {
    let mut state = state_with_artists();
    record_limits(&mut state, FLAT.0, Dimension::X, manual(2.0, 3.0));
    state.try_record(&set(LINE.0, "visible", Value::Bool(false)));
    state.try_record(&set(
        SCALE.0,
        "kind.continuous.colourmap.name",
        Value::ColourmapName(ColourmapName::Grey),
    ));
    assert_eq!(state.change_count(), 3, "three changes of three kinds");
    state
}

// Why: the control discards changes of every kind, not only the view ones that Refit
// discards; a user who wants the figure back as its program defined it must get exactly
// that, with the program's own figure untouched.
#[test]
fn reverting_all_changes_discards_every_kind_of_change_and_leaves_the_source() {
    let mut state = state_with_three_changes();
    let source = state.source().clone();
    assert_ne!(state.figure(), &source, "precondition: the figure differs");

    assert!(state.revert_all());

    assert_eq!(state.change_count(), 0);
    assert_eq!(state.figure(), &source, "the figure its program defined");
    assert_eq!(state.source(), &source, "which was never touched");
    assert!(!state.revert_all(), "there is nothing left to discard");
}

// Why: these changes are how one user was looking at a figure rather than anything in the
// figure, so taking them all back is a clean slate: pressing undo straight afterwards must
// do nothing, because no action has been taken since.
#[test]
fn reverting_all_changes_leaves_nothing_to_undo_or_redo() {
    let mut state = state_with_three_changes();
    state.undo();
    assert!(
        state.can_undo() && state.can_redo(),
        "precondition: a history in both directions"
    );

    state.revert_all();

    assert!(!state.can_undo());
    assert!(!state.can_redo());
    assert!(!state.undo());
    assert!(!state.redo());
}

// Why: the control says how much it would throw away, so that a user knows what is at
// stake before clicking, and says nothing to throw away when there is none.
#[test]
fn the_revert_all_control_counts_the_changes_it_would_discard() {
    assert_eq!(revert_all_label(0), "Revert all changes");
    assert_eq!(revert_all_label(1), "Revert all changes (1)");
    assert_eq!(revert_all_label(7), "Revert all changes (7)");
}

// Why: a control that is enabled but does nothing teaches the user to distrust it; the
// panel must offer the control only when there is something for it to do, and must say
// how much that is.
#[test]
fn the_revert_all_control_is_disabled_until_there_is_a_change() {
    let mut harness = panel_harness(figure_with_artists(), Some(LINE));
    harness.run();
    assert!(
        harness
            .get_by_label(&revert_all_label(0))
            .accesskit_node()
            .is_disabled(),
        "nothing has been changed yet"
    );

    checkbox(&harness, "visible").click();
    harness.run();

    assert!(harness.query_by_label(&revert_all_label(0)).is_none());
    assert!(
        !harness
            .get_by_label(&revert_all_label(1))
            .accesskit_node()
            .is_disabled()
    );
}

// Why: the control is the user's way out of a session of experimenting; clicking it must
// restore the figure the program defined, in the panel as well as in the state.
#[test]
fn clicking_revert_all_in_the_panel_restores_the_figure_the_program_defined() {
    let mut harness = panel_harness(figure_with_artists(), Some(LINE));
    harness.run();
    checkbox(&harness, "visible").click();
    harness.run();
    let source = harness.state().figure.source().clone();
    assert_ne!(harness.state().figure.figure(), &source);

    harness.get_by_label(&revert_all_label(1)).click();
    harness.run();

    let state = &harness.state().figure;
    assert_eq!(state.figure(), &source);
    assert_eq!(state.change_count(), 0);
    assert!(!state.can_undo(), "the clean slate leaves nothing to undo");
}

// ---------------------------------------------------------------------------------
// The shape of the panel
// ---------------------------------------------------------------------------------

/// The rectangle egui gave a part of the panel in the last frame it drew.
fn part_rect(harness: &Harness<'_, PanelHarnessState>, id: &'static str) -> egui::Rect {
    egui::PanelState::load(&harness.ctx, egui::Id::new(id))
        .unwrap_or_else(|| panic!("the panel drew no part under {id:?}"))
        .outer_rect
}

/// Draws the panel for a few seconds of frames without touching it, as a user does while
/// reading it. A part of the panel that takes its size from the size it was given last
/// creeps by a little each frame, so a layout fault of that kind shows only after the
/// panel has been drawn many times.
fn settle(harness: &mut Harness<'_, PanelHarnessState>) {
    for _ in 0..200 {
        harness.run();
    }
}

/// The height the object tree is given when there is room for it, which a window too
/// short for it must take back.
const TREE_HEIGHT: f32 = 180.0;

/// The artist of [`figure_with_many_axes`] that the tests of the panel's shape select:
/// the first plot of its first axes, which is a line and so has a visibility to toggle.
const CROWDED_LINE: NodeId = NodeId(3);

/// The state of a figure with one node selected.
fn selected_state(figure: Figure, node: NodeId) -> FigureState {
    let mut state = FigureState::new(figure);
    state.select(Some(node));
    state
}

/// Renames every axes and every artist but `spared`, so that the foot of the panel counts
/// many changes, and returns how many it counts.
fn change_every_node_but(state: &mut FigureState, spared: NodeId) -> usize {
    for row in tree_rows(state.figure()) {
        // A data array takes its name from the program, and a group is not a node.
        let Some(node) = row.node.filter(|_| row.kind != NodeKind::DataArray) else {
            continue;
        };
        if node == spared || row.kind == NodeKind::Figure {
            continue;
        }
        let text = ironlab_ir::Text::plain(format!("Renamed {}", node.0));
        let (property, name) = if row.kind == NodeKind::Axes {
            ("title", Value::Title(Title::new(text)))
        } else {
            ("label", Value::Label(Label::new(text)))
        };
        assert!(
            state.try_record(&set(node.0, property, name)),
            "the figure accepts a new {property} for {}",
            node
        );
    }
    let changes = state.change_count();
    assert!(
        changes >= 10,
        "the foot must have a large count to show: {changes}"
    );
    changes
}

// Why: the foot holds the control that discards every change, and that control names how
// many changes there are. The foot is also all that stands between the inspector and the
// bottom of the panel, so a foot that takes its height from what it holds steals the
// inspector's room whenever the label, the count or the width it is given changes — and
// a foot laid out from the height it was given last grows every frame until the inspector
// has none at all. The foot must therefore occupy the same strip whatever it says, in a
// roomy window and in a cramped one, for as long as the panel is drawn.
#[test]
fn the_foot_of_the_panel_keeps_one_height_whatever_it_counts() {
    for size in [WINDOW, egui::vec2(300.0, 360.0)] {
        let mut empty =
            sized_panel_harness(selected_state(figure_with_many_axes(), CROWDED_LINE), size);
        let mut counted = {
            let mut state = selected_state(figure_with_many_axes(), CROWDED_LINE);
            change_every_node_but(&mut state, CROWDED_LINE);
            sized_panel_harness(state, size)
        };
        empty.run();
        counted.run();

        let height = part_rect(&empty, FOOTER_ID).height();
        assert!(height > 0.0, "the foot is drawn in a window of {size:?}");
        assert_eq!(
            part_rect(&counted, FOOTER_ID).height(),
            height,
            "the foot is the same strip whether it counts no changes or many, in a \
             window of {size:?}"
        );

        settle(&mut empty);
        settle(&mut counted);
        for harness in [&empty, &counted] {
            assert_eq!(
                part_rect(harness, FOOTER_ID).height(),
                height,
                "the foot is the same strip however long it is drawn, in a window of {size:?}"
            );
        }
    }
}

// Why: the inspector is what the panel is for, and the foot is drawn after it, so a foot
// that grows covers it. A row the user cannot see, or can see but not click because
// something is drawn over it, is a property that cannot be edited at all — which is what
// the panel does. Both must hold whether the user has changed nothing yet or a great
// deal.
#[test]
fn a_property_row_stays_uncovered_and_clickable_however_many_changes_there_are() {
    for many in [false, true] {
        let mut state = selected_state(figure_with_many_axes(), CROWDED_LINE);
        let changes = if many {
            change_every_node_but(&mut state, CROWDED_LINE)
        } else {
            0
        };
        let mut harness = sized_panel_harness(state, WINDOW);
        settle(&mut harness);

        let foot = part_rect(&harness, FOOTER_ID);
        // The first property of the series, which the inspector lists at the top.
        let row = checkbox(&harness, "clip").rect();
        assert!(
            row.height() > 0.0 && row.max.y <= foot.min.y,
            "the row of the line's clip is drawn whole, above the foot of the \
             panel: the row is {row:?} and the foot is {foot:?} (with {changes} changes)"
        );
        assert!(
            harness.query_by_label(&revert_all_label(changes)).is_some(),
            "the foot counts the {changes} changes while the row is reached"
        );

        checkbox(&harness, "clip").click();
        harness.run();

        let state = &harness.state().figure;
        assert_eq!(
            state.overlay().entries().len(),
            changes + 1,
            "clicking the row reached the checkbox and recorded one change (with \
             {changes} changes already made)"
        );
        let clipped = state
            .figure()
            .get(CROWDED_LINE, &path("clip"))
            .expect("the line has a clip");
        assert_eq!(clipped, Value::Bool(false), "the click released the clip");
    }
}

// Why: the object tree grows with the figure, and a figure of many axes and artists fills
// it. The tree and the inspector divide the height the foot leaves them, so a tree that
// took as much as its rows asked for would leave the inspector nothing and the properties
// of the node the user just selected in the tree would be unreachable. The tree must
// scroll within its share instead.
#[test]
fn a_figure_of_many_axes_still_leaves_the_inspector_its_room() {
    let figure = figure_with_many_axes();
    let rows = tree_rows(&figure).len();
    assert!(rows >= 30, "the tree of this figure is long: {rows} rows");
    let mut harness = sized_panel_harness(selected_state(figure, CROWDED_LINE), WINDOW);
    settle(&mut harness);

    let tree = part_rect(&harness, OBJECT_TREE_ID);
    let foot = part_rect(&harness, FOOTER_ID);
    let inspector = foot.min.y - tree.max.y;
    // The first property of the series, which the inspector lists at the top.
    let row = checkbox(&harness, "clip").rect();
    assert!(
        row.min.y >= tree.max.y && row.max.y <= foot.min.y,
        "a property of the selected artist is drawn between the tree and the foot: the \
         row is {row:?}, the tree ends at {} and the foot starts at {}",
        tree.max.y,
        foot.min.y
    );
    assert!(
        inspector >= 4.0 * row.height(),
        "the inspector keeps room for several properties: {inspector} points for rows \
         of {} points",
        row.height()
    );
    assert!(
        tree.height() <= 0.5 * (foot.max.y - tree.min.y),
        "the object tree takes at most half of the panel however many nodes there are: \
         {} points of {}",
        tree.height(),
        foot.max.y - tree.min.y
    );
}

// Why: a window can be too short for the tree's usual height and the inspector's room
// both, and the user is then reading the properties of the object just selected. The tree
// must be the part that gives way, because it scrolls and because the inspector below it
// is what the panel is for; a tree that kept its height would leave the properties a strip
// too thin to use.
#[test]
fn a_short_window_takes_the_room_from_the_object_tree_rather_than_the_inspector() {
    let short = egui::vec2(300.0, 260.0);
    let mut harness =
        sized_panel_harness(selected_state(figure_with_many_axes(), CROWDED_LINE), short);
    settle(&mut harness);

    let tree = part_rect(&harness, OBJECT_TREE_ID);
    let foot = part_rect(&harness, FOOTER_ID);
    // The first property of the series, which the inspector draws at the top of whatever
    // room it is left, so that what is measured is the room rather than how far the
    // inspector has been scrolled.
    let row = name_rect(&harness, "clip");
    assert!(
        tree.height() < TREE_HEIGHT,
        "the tree gave up part of its usual height: {} points",
        tree.height()
    );
    assert!(
        row.min.y >= tree.max.y && row.max.y <= foot.min.y,
        "a property row is still drawn between the tree and the foot: the row is \
         {row:?}, the tree ends at {} and the foot starts at {}",
        tree.max.y,
        foot.min.y
    );
    assert!(
        foot.min.y - tree.max.y >= 4.0 * row.height(),
        "the inspector still keeps room for several properties: {} points for rows of \
         {} points",
        foot.min.y - tree.max.y,
        row.height()
    );
}

// ---------------------------------------------------------------------------------
// The shape of a property row
// ---------------------------------------------------------------------------------

/// The rectangles of every widget the accessibility tree labels `label`, in the order it
/// lists them, or a panic when it labels none.
fn labelled_rects(harness: &Harness<'_, PanelHarnessState>, label: &str) -> Vec<egui::Rect> {
    harness
        .get_all_by_label(label)
        .map(|node| node.rect())
        .collect()
}

/// The rectangle of the name drawn in the left column of the row of a property of the
/// selected node itself, told apart by its role from the control of the same name that may
/// stand beside it, and by its indent from a property of the same name that a part of the
/// node holds, whose row is indented beneath the heading of the part.
fn name_rect(harness: &Harness<'_, PanelHarnessState>, label: &str) -> egui::Rect {
    harness
        .get_all_by_role_and_label(egui::accesskit::Role::Label, label)
        .map(|node| node.rect())
        .min_by(|a, b| a.min.x.total_cmp(&b.min.x))
        .expect("a name of that label is drawn")
}

// Why: a property row is read across three columns — what the property is called, what it
// is set to, and the control that takes back a change to it — and the panel is scanned
// down those columns rather than along one row. A name that begins wherever the row
// before it happened to end tells the reader nothing about what is nested under what, so
// every name of one depth must begin at one left edge, and a nested property must begin
// further right than the property it belongs to.
#[test]
fn every_property_name_of_one_depth_begins_at_the_same_left_edge() {
    let mut harness = panel_harness(figure_with_artists(), Some(SOLID));
    harness.run();

    // The x, y and z axes of the selected axes each hold a scale and manual limits, so
    // each of these names is drawn three times, once in each group.
    let shallow = labelled_rects(&harness, "scale");
    let deep = labelled_rects(&harness, "limits.min");
    assert_eq!(shallow.len(), 3, "the three axes each name their scale");
    assert_eq!(deep.len(), 3, "the three axes each name the lower bound");

    let left = shallow[0].min.x;
    for rect in &shallow {
        assert!(
            (rect.min.x - left).abs() < 0.5,
            "every property of one depth begins at one left edge: {shallow:?}"
        );
    }
    let nested = deep[0].min.x;
    for rect in &deep {
        assert!(
            (rect.min.x - nested).abs() < 0.5,
            "every nested property of one depth begins at one left edge: {deep:?}"
        );
    }
    assert!(
        nested > left + 8.0,
        "a property nested below another begins visibly further right: {nested} against \
         {left}"
    );
}

// Why: the headings gather thirty-odd properties into the values they belong to, which is
// the only structure the inspector has. A heading set apart from the rows — larger, in
// capitals, on a band — hides that structure rather than showing it, because it reads as
// a section of the panel instead of as a property that happens to hold others. A heading
// is therefore a row in the same text as every other name, beginning where a property
// that belongs to no group begins, and it shows what it gathers the way the object tree
// does: a triangle before its name, and the rows it gathers indented beneath it.
#[test]
fn a_group_heading_is_a_row_in_the_same_text_as_its_members_with_them_indented_beneath_it() {
    let painted = painted_text(figure_with_artists(), SOLID);
    let run = |words: &str| {
        painted
            .iter()
            .filter(|run| run.text == words)
            .min_by(|a, b| a.rect.min.x.total_cmp(&b.rect.min.x))
            .unwrap_or_else(|| panic!("the inspector paints {words:?}"))
            .clone()
    };
    // The cell of the axes gathers its column and row; the projection belongs to no group.
    let heading = run("cell");
    let alone = run("projection");
    let inside = run("col");

    assert!(
        (heading.rect.min.x - alone.rect.min.x).abs() < 0.5,
        "a heading begins where a property that belongs to no group begins: the heading \
         is {:?} and the property is {:?}",
        heading.rect,
        alone.rect
    );
    assert!(
        inside.rect.min.x > heading.rect.min.x + 8.0,
        "a property gathered under a heading is indented below it: {:?} under {:?}",
        inside.rect,
        heading.rect
    );
    assert!(
        (heading.rect.height() - alone.rect.height()).abs() < 0.5 && heading.colour == alone.colour,
        "a heading is set in the same text as every other name: {} points in {:?} against \
         {} points in {:?}",
        heading.rect.height(),
        heading.colour,
        alone.rect.height(),
        alone.colour
    );
}

// Why: a figure of many axes has a long inspector, and the rows a reader is not working
// on are in the way of the ones they are. A group can therefore be closed from its
// heading and opened again, as a node of the object tree can, and closing it must take
// its rows out of the panel altogether rather than leaving them to be tabbed into.
#[test]
fn a_group_is_closed_and_opened_again_from_its_heading() {
    let mut harness = panel_harness(figure_with_artists(), Some(SOLID));
    harness.run();
    assert!(
        harness.query_by_label("col_span").is_some(),
        "a group opens with its rows shown"
    );

    harness
        .get_by_role_and_label(egui::accesskit::Role::Button, "cell")
        .click();
    harness.run();
    assert!(
        harness.query_by_label("col_span").is_none(),
        "closing a group takes its rows out of the panel"
    );
    assert!(
        harness.query_by_label("projection").is_some(),
        "and leaves every other property where it was"
    );

    harness
        .get_by_role_and_label(egui::accesskit::Role::Button, "cell")
        .click();
    harness.run();
    assert!(
        harness.query_by_label("col_span").is_some(),
        "opening it again brings them back"
    );
}

// Why: the parameters are a table beneath the row that names them, and a table of many
// entries is in the way of every property below it. The row therefore gathers the table
// as a group gathers its rows, and closing it takes the table out of the panel.
#[test]
fn the_parameters_table_is_closed_and_opened_again_from_its_row() {
    let mut harness = panel_harness(figure_with_artists(), Some(FIGURE));
    harness.run();
    assert!(
        harness.query_by_label("Add parameter").is_some(),
        "the parameters open with their table shown"
    );

    harness
        .get_by_role_and_label(egui::accesskit::Role::Button, "parameters")
        .click();
    harness.run();
    assert!(
        harness.query_by_label("Add parameter").is_none(),
        "closing the parameters takes the table out of the panel"
    );

    harness
        .get_by_role_and_label(egui::accesskit::Role::Button, "parameters")
        .click();
    harness.run();
    assert!(
        harness.query_by_label("Add parameter").is_some(),
        "opening them again brings the table back"
    );
}

// Why: the controls are compared with one another down the panel — which axis is
// logarithmic, which plot is hidden — and a column of controls that begins at a different
// place on every row cannot be compared at a glance. Every control therefore begins at
// one left edge, beside the column of names, whatever it is; a checkbox that carried its
// own label would sit at the left of its row instead, breaking that column exactly where
// a property is easiest to change by mistake.
#[test]
fn every_control_of_a_node_begins_at_one_left_edge_including_a_checkbox() {
    let mut harness = panel_harness(figure_with_artists(), Some(LINE));
    harness.run();

    let control = checkbox(&harness, "visible").rect();
    let numbers: Vec<egui::Rect> = harness
        .get_all_by_role(egui::accesskit::Role::SpinButton)
        .map(|node| node.rect())
        .collect();
    assert!(
        !numbers.is_empty(),
        "the line has numeric properties to line the checkbox up with"
    );
    let left = numbers[0].min.x;
    for rect in &numbers {
        assert!(
            (rect.min.x - left).abs() < 0.5,
            "every number begins at one left edge: {numbers:?}"
        );
    }
    // A number is typed inside the padding of its field, so the words of a number begin
    // a little inside the edge the checkbox stands on.
    assert!(
        left >= control.min.x && left - control.min.x < 10.0,
        "the checkbox begins where the numeric controls begin: the checkbox is \
         {control:?} and the numbers begin at {left}"
    );
    assert!(
        control.min.x > name_rect(&harness, "visible").max.x,
        "the checkbox is drawn in the control column, to the right of its name"
    );
}

// Why: the control that takes back a change appears only on a row the user has changed.
// If it took its room from the row when it appeared, every control above and below would
// shift sideways the moment a property was edited, which is the moment the user is
// reading them most closely. The column it occupies is therefore reserved on every row,
// and the revert controls form a straight column of their own at the right.
#[test]
fn the_revert_column_is_reserved_so_a_control_stays_put_when_it_is_overridden() {
    let mut harness = panel_harness(figure_with_artists(), Some(LINE));
    harness.run();

    let before = checkbox(&harness, "visible").rect();
    assert!(
        harness.query_by_label("Revert visible").is_none(),
        "precondition: the property has not been changed yet"
    );

    checkbox(&harness, "visible").click();
    harness.run();

    let after = checkbox(&harness, "visible").rect();
    assert!(
        (after.min.x - before.min.x).abs() < 0.5 && (after.max.x - before.max.x).abs() < 0.5,
        "the control did not move when the property became overridden: {before:?} then \
         {after:?}"
    );
    let revert = harness.get_by_label("Revert visible").rect();
    assert!(
        revert.min.x >= after.max.x,
        "the revert control sits in its own column to the right of every control: \
         {revert:?} against {after:?}"
    );
}

// Why: the panel can be dragged narrow, and the names are what make the rows findable at
// all: a truncated name says nothing, while a control that has less room to draw itself
// in is still the same control. The room must therefore come out of the controls.
#[test]
fn a_narrow_panel_takes_the_room_from_the_controls_rather_than_the_names() {
    let mut wide = sized_panel_harness(selected_state(figure_with_artists(), LINE), WINDOW);
    let mut narrow = sized_panel_harness(
        selected_state(figure_with_artists(), LINE),
        egui::vec2(260.0, 700.0),
    );
    wide.run();
    narrow.run();

    let wide_name = name_rect(&wide, "visible");
    let narrow_name = name_rect(&narrow, "visible");
    // A combo box fills the column of controls, so its width is the column's.
    let wide_control = widget_showing(&wide, egui::accesskit::Role::ComboBox, "Automatic").rect();
    let narrow_control =
        widget_showing(&narrow, egui::accesskit::Role::ComboBox, "Automatic").rect();

    assert!(
        (narrow_name.width() - wide_name.width()).abs() < 0.5,
        "the name column keeps its width in a narrow panel: {narrow_name:?} against \
         {wide_name:?}"
    );
    assert!(
        narrow_control.width() < wide_control.width(),
        "the control column is what gives way: {} points against {} points",
        narrow_control.width(),
        wide_control.width()
    );
}

// ---------------------------------------------------------------------------------
// The tags of a figure
// ---------------------------------------------------------------------------------

// Why: tags are what the figure browser filters and groups by, so being able to give a
// figure one without going back to the code is the difference between the browser being
// useful on the figures at hand and only on figures built for it. They are edited as one
// field of comma-separated words because they are short and few, so what the field does
// with the spaces and the empty words between the commas is the whole of its behaviour.
#[test]
fn the_tags_of_a_figure_are_edited_as_one_field_of_comma_separated_words() {
    let mut figure = figure_with_artists();
    figure.tags = vec!["wake".to_owned()];
    let mut harness = panel_harness(figure, Some(FIGURE));
    harness.run();

    let field = title_field(&harness, "wake");
    field.focus();
    harness.run();
    // A trailing comma and the spaces around a word are what someone typing a list
    // actually produces part way through.
    title_field(&harness, "wake").type_text(", piv , ");
    harness.run();

    assert_eq!(
        harness.state().figure.figure().tags,
        ["wake", "piv"],
        "the words are trimmed, and the empty one after the trailing comma is dropped \
         rather than becoming a tag of nothing"
    );
}

// Why: a repeated tag says no more than it did the first time, so the figure refuses it.
// The refusal has to reach the problems list rather than happening silently, or the reader
// is left looking at a field whose contents the figure does not hold.
#[test]
fn a_tag_typed_twice_is_refused_and_reported() {
    let mut figure = figure_with_artists();
    figure.tags = vec!["wake".to_owned()];
    let mut harness = panel_harness(figure, Some(FIGURE));
    harness.run();
    assert!(
        harness.state().figure.problems().is_empty(),
        "the figure starts with nothing wrong with it"
    );

    title_field(&harness, "wake").focus();
    harness.run();
    title_field(&harness, "wake").type_text(", wake");
    harness.run();

    assert_eq!(
        harness.state().figure.figure().tags,
        ["wake"],
        "the figure keeps the tags it had"
    );
    let reported: Vec<&str> = harness
        .state()
        .figure
        .problems()
        .iter()
        .map(|problem| problem.detail.as_str())
        .collect();
    assert!(
        reported.iter().any(|detail| detail.contains("wake")),
        "and the refusal is reported, naming the tag: {reported:?}"
    );
}

// Why: whether a plot places its values as data or as fractions of the plot area decides what the values mean, as the
// data does, so the viewer, which views figures and does not build them, shows the coordinates without a control; but
// whether a plot is clipped to the plot area is how it looks, so clipping keeps its control on a series.
#[test]
fn coordinates_are_read_only_and_clipping_is_editable() {
    for kind in [NodeKind::Series] {
        for coords in ["x_coords", "y_coords"] {
            let reason = read_only_reason(kind, &path(coords))
                .unwrap_or_else(|| panic!("{kind:?} {coords} is editable"));
            assert!(
                reason.contains("program that builds the figure"),
                "the reason must say where the coordinates are set: {reason}"
            );
        }
        assert!(
            read_only_reason(kind, &path("clip")).is_none(),
            "{kind:?} clip must keep its control"
        );
    }
}

// Why: the opacity of every image and of every line and fill of an artist is adjusted in the
// property editor without regenerating data, so each opacity must be a number field held
// to the range the IR allows, 0 to 1 (so that a drag cannot leave the range and be
// refused), and the alpha arrays, which are data, must be listed like every other data
// reference rather than offered for typing.
#[test]
fn every_opacity_is_a_number_from_zero_to_one_and_every_alpha_a_data_reference() {
    let state = FigureState::new(figure_with_every_artist());
    let contour = NodeId(5);
    let surface = NodeId(7);
    let images = [NodeId(8), NodeId(9), NodeId(10)];
    let number_from_zero_to_one = |node: NodeId, name: &str| {
        let groups = groups_of(&state, node);
        match &row(&groups, name, "opacity").editor {
            Editor::Number { range, .. } => assert_eq!(
                *range,
                Some((0.0, 1.0)),
                "the {name} of {node} is held to [0, 1]"
            ),
            other => panic!("the {name} of {node} is a number field, not {other:?}"),
        }
    };
    number_from_zero_to_one(surface, "face");
    number_from_zero_to_one(surface, "edge");
    number_from_zero_to_one(contour, "line");
    number_from_zero_to_one(contour, "fill");
    for series in [NodeId(3), NodeId(4)] {
        number_from_zero_to_one(series, "line");
        number_from_zero_to_one(series, "fill");
    }
    number_from_zero_to_one(NodeId(6), "line");
    for image in images {
        let groups = groups_of(&state, image);
        match &row(&groups, "opacity", "").editor {
            Editor::Number { range, .. } => assert_eq!(
                *range,
                Some((0.0, 1.0)),
                "the opacity of {image} is held to [0, 1]"
            ),
            other => panic!("the opacity of {image} is a number field, not {other:?}"),
        }
    }

    let groups = groups_of(&state, surface);
    for name in ["face_alpha", "edge_alpha"] {
        let alpha = row(&groups, name, "");
        assert!(alpha.optional, "the {name} of a surface may be absent");
        assert_eq!(
            alpha.value,
            Value::Unset,
            "the fixture surface has no {name}"
        );
    }
    for image in [NodeId(9), NodeId(10)] {
        let groups = groups_of(&state, image);
        let alpha = row(&groups, "alpha", "");
        assert!(alpha.optional, "the alpha of {image} may be absent");
    }
}

// Why: a row that the inspector lists but the panel does not draw is a property the user
// cannot reach; with a surface selected the panel must show the opacity of its face and that
// of its edge.
#[test]
fn the_panel_shows_the_opacities_of_a_selected_surface() {
    let mut harness = panel_harness(figure_with_every_artist(), Some(NodeId(7)));
    harness.run();
    assert_eq!(
        harness
            .get_all_by_role_and_label(egui::accesskit::Role::Label, "opacity")
            .count(),
        2,
        "the panel shows an opacity beneath each of the two parts"
    );
}

// Why: as for a surface, a contour's opacities are reachable only if the panel draws
// them; with a contour selected the panel must show that of its line and that of its fill.
#[test]
fn the_panel_shows_the_opacities_of_a_selected_contour() {
    let mut harness = panel_harness(figure_with_every_artist(), Some(NodeId(5)));
    harness.run();
    assert_eq!(
        harness
            .get_all_by_role_and_label(egui::accesskit::Role::Label, "opacity")
            .count(),
        2,
        "the panel shows an opacity beneath each of the two parts"
    );
}

// ---------------------------------------------------------------------------------
// The entries of a palette (stage 6 of the colourbar epic)
// ---------------------------------------------------------------------------------
//
// The IR addresses each entry of a palette by its index (`kind.indexed.colours.3`,
// `kind.categorical.categories.1.label`, `kind.continuous.colourmap.colours.0`; see
// `crates/ironlab-ir/tests/palette_paths.rs`), and `property_groups` lists the properties
// of the node as it stands (`ironlab_ir::properties_of`) rather than the registry of its
// kind alone, so that every entry the node holds has a row. The list itself has no row
// that edits it: how many entries there are comes from the program that builds the figure.
// Rows of entries are ordered by index, not by the text of their labels, so that entry 10
// follows entry 9 rather than entry 1.

mod palette_entries {
    use super::*;
    use ironlab_ir::{
        CategoricalColourScale, Colour, ColourCategory, ColourScale, ColourScaleOutOfRange,
        IndexedColourScale, OutOfRange, Text,
    };

    const INDEXED_SCALE: NodeId = NodeId(13);
    const CONTINUOUS_SCALE: NodeId = NodeId(12);
    const CLASSES: NodeId = NodeId(30);

    /// [`figure_with_every_artist`] with its indexed scale grown to twelve entries, its
    /// continuous scale given a listed colourmap of three colours, and a categorical scale of
    /// the categories Water and Forest that no artist uses.
    fn figure_with_palettes() -> Figure {
        let mut figure = figure_with_every_artist();
        for scale in &mut figure.colour_scales {
            match &mut scale.kind {
                ColourScaleKind::Indexed(IndexedColourScale { colours, .. }) => {
                    *colours = (0..12u8)
                        .map(|k| Colour::rgb(f32::from(k) / 11.0, 0.5, 0.5))
                        .collect();
                }
                ColourScaleKind::Continuous(scale) => {
                    scale.colourmap = Colourmap::Listed {
                        colours: vec![
                            Colour::rgb(1.0, 0.0, 0.0),
                            Colour::rgb(0.5, 0.5, 0.5),
                            Colour::rgb(0.0, 0.0, 1.0),
                        ],
                    };
                }
                _ => {}
            }
        }
        figure.colour_scales.push(ColourScale {
            id: CLASSES,
            kind: ColourScaleKind::Categorical(CategoricalColourScale {
                categories: ["Water", "Forest"]
                    .into_iter()
                    .map(|label| ColourCategory {
                        colour: Colour::rgb(0.0, 0.5, 1.0),
                        label: Text::plain(label),
                    })
                    .collect(),
                outside: ColourScaleOutOfRange::new(OutOfRange::Strict),
            }),
            ..ColourScale::default()
        });
        figure
    }

    // Why: the colour of an entry is what a reader adjusts when two classes of an indexed
    // image are hard to tell apart, so every entry the palette holds has a colour row of its
    // own, showing the entry's colour; and a long palette is read down by index, so entry 10
    // comes after entry 9, never after entry 1 as it would in the order of the labels' text.
    #[test]
    fn every_entry_of_an_indexed_palette_has_a_colour_row_in_index_order() {
        let state = FigureState::new(figure_with_palettes());
        let groups = groups_of(&state, INDEXED_SCALE);
        for k in 0..12u8 {
            let entry = row(&groups, "kind", &format!("indexed.colours.{k}"));
            assert_eq!(
                entry.editor,
                Editor::Colour,
                "entry {k} takes a colour picker"
            );
            assert_eq!(
                entry.value,
                Value::Colour(Colour::rgb(f32::from(k) / 11.0, 0.5, 0.5)),
                "entry {k} shows its own colour"
            );
        }
        let labels: Vec<&str> = group(&groups, "kind")
            .rows
            .iter()
            .map(|row| row.label.as_str())
            .filter(|label| label.starts_with("indexed.colours."))
            .filter(|label| label.split('.').count() == 3)
            .collect();
        let expected: Vec<String> = (0..12).map(|k| format!("indexed.colours.{k}")).collect();
        assert_eq!(labels, expected, "the entries are listed in index order");
        assert!(
            !labels.iter().any(|label| label.ends_with(".12")),
            "no row for an entry the palette does not have"
        );
    }

    // Why: a category is a colour and a name, and both are what a reader may correct; the
    // name is text that may be typeset, so it takes the same editor as every other text.
    #[test]
    fn every_category_has_a_colour_row_and_a_label_row() {
        let state = FigureState::new(figure_with_palettes());
        let groups = groups_of(&state, CLASSES);
        for k in 0..2 {
            assert_eq!(
                row(
                    &groups,
                    "kind",
                    &format!("categorical.categories.{k}.colour")
                )
                .editor,
                Editor::Colour
            );
            assert_eq!(
                row(
                    &groups,
                    "kind",
                    &format!("categorical.categories.{k}.label")
                )
                .editor,
                Editor::RichText
            );
        }
        assert_eq!(
            row(&groups, "kind", "categorical.categories.1.label").value,
            Value::Text(Text::plain("Forest"))
        );
    }

    // Why: a listed colourmap is a palette the author typed, adjusted as an indexed palette is,
    // colour by colour.
    #[test]
    fn every_colour_of_a_listed_colourmap_has_a_colour_row() {
        let state = FigureState::new(figure_with_palettes());
        let groups = groups_of(&state, CONTINUOUS_SCALE);
        for k in 0..3 {
            assert_eq!(
                row(
                    &groups,
                    "kind",
                    &format!("continuous.colourmap.colours.{k}")
                )
                .editor,
                Editor::Colour
            );
        }
    }

    // Why: the viewer edits properties, not structure. The number of entries of a palette and
    // their order come from the program that builds the figure, so no row offers to change the
    // list itself: wherever the list appears, it is a heading over its entries or a read-only
    // row that says why, never a control.
    #[test]
    fn no_row_edits_the_list_of_entries_itself() {
        let state = FigureState::new(figure_with_palettes());
        for (node, list) in [
            (INDEXED_SCALE, "kind.indexed.colours"),
            (CLASSES, "kind.categorical.categories"),
            (CONTINUOUS_SCALE, "kind.continuous.colourmap.colours"),
        ] {
            for listed in groups_of(&state, node)
                .iter()
                .flat_map(|group| group.rows.iter())
                .filter(|row| row.path.to_string() == list)
            {
                assert!(
                    matches!(listed.editor, Editor::Group | Editor::ReadOnly { .. }),
                    "the list {list} is not a control: {:?}",
                    listed.editor
                );
            }
        }
    }

    // Why: changing the colour of one entry must commit exactly one set of that entry, which
    // the overlay records and the revert control takes back, as for any other property; the
    // other entries, and the palette the program defined, are left alone.
    #[test]
    fn editing_one_entry_records_one_set_that_can_be_reverted() {
        let mut state = FigureState::new(figure_with_palettes());
        let at = path("kind.indexed.colours.10");
        let grey = Colour::rgb(0.25, 0.25, 0.25);
        let transaction = commit(state.figure(), INDEXED_SCALE, &at, Value::Colour(grey));
        assert_eq!(
            transaction,
            set(
                INDEXED_SCALE.0,
                "kind.indexed.colours.10",
                Value::Colour(grey)
            )
        );

        assert!(state.try_record(&transaction));
        let colours = |figure: &Figure| match &figure.colour_scale(INDEXED_SCALE).unwrap().kind {
            ColourScaleKind::Indexed(scale) => scale.colours.clone(),
            other => panic!("{other:?}"),
        };
        let shown = colours(state.figure());
        let source = colours(state.source());
        assert_eq!(shown.len(), 12, "no entry is added or removed");
        assert_eq!(shown[10], grey);
        for k in (0..12).filter(|k| *k != 10) {
            assert_eq!(shown[k], source[k], "entry {k} keeps its colour");
        }

        let groups = groups_of(&state, INDEXED_SCALE);
        let overridden: Vec<&str> = group(&groups, "kind")
            .rows
            .iter()
            .filter(|row| row.overridden)
            .map(|row| row.label.as_str())
            .collect();
        // Rows below the entry, such as its components if they are listed, may be marked with it, but no other entry.
        assert!(
            overridden.contains(&"indexed.colours.10")
                && overridden.iter().all(|label| *label == "indexed.colours.10"
                    || label.starts_with("indexed.colours.10.")),
            "exactly the edited entry is marked: {overridden:?}"
        );

        assert!(state.revert(INDEXED_SCALE, &at));
        assert_eq!(
            colours(state.figure()),
            source,
            "the palette is the program's again"
        );

        let label = path("kind.categorical.categories.0.label");
        let renamed = commit(
            state.figure(),
            CLASSES,
            &label,
            Value::Text(Text::plain("Sea")),
        );
        assert!(state.try_record(&renamed));
        assert_eq!(
            state.figure().get(CLASSES, &label).unwrap(),
            Value::Text(Text::plain("Sea"))
        );
    }
}
