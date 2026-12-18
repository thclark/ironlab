//! Titles and labels as parts: a hidden title or label draws nothing and reserves no space, so a figure that hides one
//! compiles to the scene of the figure that has none, on every kind of node; and an artist whose label is hidden
//! leaves every legend as an artist without a label does.

use ironlab_ir::{
    ColourScaleKind, ColourbarOrientation, ColourbarTitlePlacement, ContinuousColourScale,
    InsideColourbar, InsideLegend, Label, Legend, LegendEntries, LegendItem, Limits, NodeId, Panel,
    PanelColourbar, PanelContent, PanelLocation, PolarView, Projection, Text, Title, TitleAlign,
    View3d,
};
use ironlab_scene::Scene;

use crate::common::{Fx, cell, compile_figure, xy};
use crate::probe::{
    axes_hit, axes_legend_entries, entry_artist, leaves, panel_entries, panel_rect, text_bbox,
};

/// A title or a label of the fixture.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Part {
    FigureTitle,
    /// The title of the axes of the given index: 0 is two-dimensional, 1 three-dimensional and 2 polar.
    AxesTitle(usize),
    /// The label of the x, y or z axis (0, 1 or 2) of the axes of the given index.
    AxisLabel(usize, usize),
    LegendPanelTitle,
    ColourbarPanelTitle,
    ScaleTitle,
}

/// Whether a part of the fixture is absent, hidden or drawn.
#[derive(Clone, Copy, Debug, PartialEq)]
enum State {
    Absent,
    Hidden,
    Shown,
}

/// What every part of the fixture says.
const SAID: &str = "Heading (unit)";

/// A figure of three rows and two columns without any title or axis label: a two-dimensional axes that holds an image
/// through a continuous scale, a line listed in a legend panel and an inside colourbar; a three-dimensional axes; a
/// polar axes; a legend panel; and a standing colourbar panel of the scale. `part` is then given the state `state`,
/// with the right alignment where it is a title, and the title of the scale is placed as `placement` says on both
/// colourbars. Returns the figure, its axes, and its legend and colourbar panels.
fn fixture(
    part: Part,
    state: State,
    placement: ColourbarTitlePlacement,
) -> (Fx, [NodeId; 3], [NodeId; 2]) {
    let mut fx = Fx::new();
    fx.fig.layout.rows = 3;
    fx.fig.layout.cols = 2;
    let flat = fx.axes2d(0, 0);
    let solid = fx.axes3d(1, 0, View3d::default());
    let polar = fx.axes_in(
        cell(2, 0, 1, 1),
        Projection::Polar {
            polar: PolarView::default(),
        },
    );
    let scale = fx.colour_scale(ColourScaleKind::Continuous(ContinuousColourScale {
        limits: Limits::Manual {
            min: 0.0,
            max: 10.0,
        },
        ..ContinuousColourScale::default()
    }));
    fx.scalar_image(
        flat,
        vec![1, 2],
        vec![0.0, 10.0],
        Some(scale),
        xy(None, None),
        |_| {},
    );
    fx.named_line(flat, "run", |_| {});
    fx.line(solid, &[0.0, 1.0], &[0.0, 1.0], Some(&[0.0, 1.0]), |_| {});
    fx.line(polar, &[0.0, 1.0, 2.0], &[1.0, 2.0, 3.0], None, |_| {});
    fx.ax(flat).colourbar = Some(InsideColourbar {
        colour_scale: scale,
        title_placement: placement,
        ..InsideColourbar::default()
    });
    let key = fx.panel(cell(0, 1, 1, 1));
    fx.legend_in(flat, key);
    let bar = fx.node();
    fx.fig.panels.push(Panel {
        id: bar,
        cell: cell(1, 1, 2, 1),
        visible: true,
        location: PanelLocation::Centre,
        title: None,
        content: PanelContent::Colourbar(PanelColourbar {
            colour_scale: scale,
            orientation: ColourbarOrientation::Vertical,
            title_placement: placement,
            ..PanelColourbar::default()
        }),
    });

    let axes = [flat, solid, polar];
    let title = || match state {
        State::Absent => None,
        State::Hidden => Some(
            Title::new(Text::plain(SAID))
                .with_align(TitleAlign::Right)
                .hidden(),
        ),
        State::Shown => Some(Title::new(Text::plain(SAID)).with_align(TitleAlign::Right)),
    };
    let label = || match state {
        State::Absent => None,
        State::Hidden => Some(Label::new(Text::plain(SAID)).hidden()),
        State::Shown => Some(Label::new(Text::plain(SAID))),
    };
    match part {
        Part::FigureTitle => fx.fig.title = title(),
        Part::AxesTitle(i) => fx.ax(axes[i]).title = title(),
        Part::AxisLabel(i, 0) => fx.ax(axes[i]).x.label = label(),
        Part::AxisLabel(i, 1) => fx.ax(axes[i]).y.label = label(),
        Part::AxisLabel(i, _) => fx.ax(axes[i]).z.label = label(),
        Part::LegendPanelTitle => fx.panel_mut(key).title = title(),
        Part::ColourbarPanelTitle => fx.panel_mut(bar).title = title(),
        Part::ScaleTitle => fx.scale_mut(scale).title = title(),
    }
    (fx, axes, [key, bar])
}

/// Compiles [`fixture`].
fn compiled(part: Part, state: State, placement: ColourbarTitlePlacement) -> Scene {
    compile_figure(&fixture(part, state, placement).0.build())
}

/// Every part of the fixture: each title, and each axis label that its projection draws.
fn parts() -> Vec<Part> {
    let mut parts = vec![
        Part::FigureTitle,
        Part::LegendPanelTitle,
        Part::ColourbarPanelTitle,
        Part::ScaleTitle,
    ];
    parts.extend((0..3).map(Part::AxesTitle));
    parts.extend(
        [(0, 0), (0, 1), (1, 0), (1, 1), (1, 2), (2, 0), (2, 1)]
            .map(|(a, d)| Part::AxisLabel(a, d)),
    );
    parts
}

// Why: a hidden title or label must reserve no space, or hiding one would leave a gap that an author could remove
// only by deleting the text. The whole scene is compared with that of the figure without the part, which holds the
// plot rectangle of every axes and the rectangle of every panel as well as everything drawn, so nothing may move, on
// any kind of node, in any projection, and wherever a colourbar puts the title of its scale. The alignment of the
// hidden title differs from the one a node without a title uses, so that a hidden title is shown to align nothing.
#[test]
fn a_hidden_title_or_label_compiles_to_the_scene_of_a_figure_without_it() {
    for placement in [
        ColourbarTitlePlacement::Along,
        ColourbarTitlePlacement::Above,
    ] {
        for part in parts() {
            let absent = compiled(part, State::Absent, placement);
            let hidden = compiled(part, State::Hidden, placement);
            assert!(
                absent.display_list == hidden.display_list,
                "{part:?}, {placement:?}: the hidden part changed what is drawn"
            );
            assert!(
                absent.hit_map == hidden.hit_map,
                "{part:?}, {placement:?}: the hidden part moved something"
            );
            assert_eq!(absent.warnings, hidden.warnings, "{part:?}, {placement:?}");
            assert!(
                text_bbox(&leaves(&hidden), SAID).is_none(),
                "{part:?}: a hidden part draws no text"
            );
        }
    }
}

// Why: the comparison above proves nothing about a part that the fixture would not draw anyway, so every part must
// be drawn when it is visible; then hiding it is what removed it.
#[test]
fn every_part_of_the_fixture_is_drawn_when_it_is_visible() {
    for part in parts() {
        let shown = compiled(part, State::Shown, ColourbarTitlePlacement::Along);
        assert!(
            text_bbox(&leaves(&shown), SAID).is_some(),
            "{part:?} is drawn"
        );
    }
}

// Why: the room a visible title or label takes is the room a hidden one must give back, so the plot rectangle and
// the panel rectangles that a visible part moves must return to where they are without it. A figure title lowers
// every tile, and the x label of an axes raises the bottom of its plot area.
#[test]
fn hiding_a_title_or_label_returns_the_room_it_took() {
    let placement = ColourbarTitlePlacement::Along;
    for (part, moved_axes) in [
        (Part::FigureTitle, 0),
        (Part::AxesTitle(0), 0),
        (Part::AxisLabel(0, 0), 0),
        (Part::AxisLabel(0, 1), 0),
    ] {
        let rects = |state: State| {
            let (fx, axes, panels) = fixture(part, state, placement);
            let scene = compile_figure(&fx.build());
            (
                axes_hit(&scene, axes[moved_axes]).plot_rect,
                panels.map(|panel| panel_rect(&scene, panel)),
            )
        };
        let (absent, hidden, shown) = (
            rects(State::Absent),
            rects(State::Hidden),
            rects(State::Shown),
        );
        assert_eq!(hidden, absent, "{part:?}");
        assert_ne!(shown.0, absent.0, "{part:?}: the visible part takes room");
    }
}

/// A two-dimensional axes with a legend inside its plot area and two lines, the second of which has the given label.
fn two_lines(second: Option<Label>) -> (Fx, NodeId, [NodeId; 2]) {
    let mut fx = Fx::new();
    let ax = fx.axes2d(0, 0);
    let first = fx.named_line(ax, "first", |_| {});
    let other = fx.line(ax, &[0.0, 1.0], &[1.0, 0.0], None, |l| l.label = second);
    fx.ax(ax).legend = Some(Legend::Inside(InsideLegend::default()));
    (fx, ax, [first, other])
}

// Why: an author hides the label of an artist to take it out of the key without losing its name, so an automatic
// legend must list the artist no more than it lists one without a label, and draw exactly what it draws then.
#[test]
fn an_automatic_legend_does_not_list_an_artist_whose_label_is_hidden() {
    let (shown, ax, [first, other]) = two_lines(Some(Label::new(Text::plain("second"))));
    let scene = compile_figure(&shown.build());
    let listed: Vec<NodeId> = axes_legend_entries(&scene, ax)
        .iter()
        .map(entry_artist)
        .collect();
    assert_eq!(listed, [first, other]);

    let (hidden, ax, [first, _]) = two_lines(Some(Label::new(Text::plain("second")).hidden()));
    let hidden = compile_figure(&hidden.build());
    let listed: Vec<NodeId> = axes_legend_entries(&hidden, ax)
        .iter()
        .map(entry_artist)
        .collect();
    assert_eq!(listed, [first]);
    assert!(text_bbox(&leaves(&hidden), "second").is_none());
    let (absent, _, _) = two_lines(None);
    assert!(hidden == compile_figure(&absent.build()));
}

// Why: a panel merges the entries of the same name and look into one that stands for every such artist; an artist
// whose label is hidden gives the panel no name to merge by, so the entry must stand for the other artist alone, and
// clicking it must not hide an artist that the key does not show.
#[test]
fn a_panel_legend_does_not_merge_an_artist_whose_label_is_hidden() {
    let build = |label: Option<Label>| {
        let mut fx = Fx::new();
        fx.fig.layout.rows = 2;
        fx.fig.layout.cols = 2;
        let left = fx.axes2d(0, 0);
        let right = fx.axes2d(0, 1);
        let panel = fx.panel(cell(1, 0, 1, 2));
        let a = fx.named_line(left, "Sensor A", |_| {});
        let b = fx.line(right, &[0.0, 1.0], &[0.0, 1.0], None, |l| l.label = label);
        fx.legend_in(left, panel);
        fx.legend_in(right, panel);
        (compile_figure(&fx.build()), panel, [(left, a), (right, b)])
    };
    let (merged, panel, both) = build(Some(Label::new(Text::new("Sensor A"))));
    let targets = |scene: &Scene| -> Vec<Vec<(NodeId, NodeId)>> {
        panel_entries(scene, panel)
            .into_iter()
            .map(|entry| entry.targets)
            .collect()
    };
    assert_eq!(targets(&merged), [both.to_vec()]);
    let (hidden, _, _) = build(Some(Label::new(Text::new("Sensor A")).hidden()));
    assert_eq!(targets(&hidden), [vec![both[0]]]);
    let (absent, _, _) = build(None);
    assert!(hidden == absent);
}

// Why: an explicit item that names an artist writes the artist's label beside its sample. An artist whose label is
// hidden gives the item the same nothing to write as an artist without a label, so the two must compile to the same
// scene, warnings included, rather than the item bringing back a text that its author hid.
#[test]
fn an_explicit_item_naming_an_artist_with_a_hidden_label_is_drawn_as_for_no_label() {
    let build = |label: Option<Label>| {
        let (mut fx, ax, [first, other]) = two_lines(label);
        fx.ax(ax).legend = Some(Legend::Inside(InsideLegend {
            entries: LegendEntries::Explicit(vec![
                LegendItem::artist(other),
                LegendItem::artist(first),
            ]),
            ..InsideLegend::default()
        }));
        compile_figure(&fx.build())
    };
    let shown = build(Some(Label::new(Text::plain("second"))));
    let hidden = build(Some(Label::new(Text::plain("second")).hidden()));
    let absent = build(None);
    assert!(text_bbox(&leaves(&shown), "second").is_some());
    assert!(text_bbox(&leaves(&hidden), "second").is_none());
    assert!(text_bbox(&leaves(&hidden), "first").is_some());
    assert!(hidden == absent);
}
