//! Frames, keys and the visibility of panels, inside legends and inside colourbars: a hidden frame removes the frame
//! and leaves what it surrounds; a hidden inside legend or inside colourbar compiles to the scene of an axes that
//! has none; a hidden panel draws nothing, keeps its tile in a weighted track and takes no room in a fitted one;
//! nothing hidden is in the hit map; and a hidden key keeps its label for when it is shown again.

use ironlab_ir::{
    ColourScaleKey, ColourScaleKind, ColourScaleOutOfRange, ColourbarOrientation,
    ContinuousColourScale, Figure, InsideColourbar, InsideColourbarSide, InsideLegend, Key, Legend,
    LegendLocation, Limits, NodeId, OutOfRange, Panel, PanelColourbar, PanelContent, PanelLocation,
    Text, Title, TrackSize,
};
use ironlab_scene::Scene;
use ironlab_scene::display::{ItemKind, Rect, Transform};
use ironlab_scene::hit::{ColourbarOwner, LegendOwner};

use crate::common::{Fx, cell, compile_figure, xy};
use crate::probe::{
    axes_hit, axes_legend_entries, from_source, leaves, outlines, panel_entries, panel_rect,
    text_bbox,
};

/// A continuous scale with manual limits from 0 to 10.
fn scale(fx: &mut Fx) -> NodeId {
    fx.colour_scale(ColourScaleKind::Continuous(ContinuousColourScale {
        limits: Limits::Manual {
            min: 0.0,
            max: 10.0,
        },
        ..ContinuousColourScale::default()
    }))
}

/// A two-dimensional axes that holds an image through a continuous scale and two named lines, the second of which
/// lies in the top-right corner of the plot area. Returns the fixture, the axes and the scale.
fn plot() -> (Fx, NodeId, NodeId) {
    let mut fx = Fx::new();
    let ax = fx.axes2d(0, 0);
    let scale = scale(&mut fx);
    fx.scalar_image(
        ax,
        vec![1, 2],
        vec![0.0, 10.0],
        Some(scale),
        xy(None, None),
        |_| {},
    );
    fx.named_line(ax, "first", |_| {});
    fx.line(ax, &[0.9, 1.0], &[0.9, 1.0], None, |l| {
        l.label = Some(ironlab_ir::Label::new(Text::plain("second")));
    });
    (fx, ax, scale)
}

/// Returns what a scene draws that is not a path (its glyphs, markers and images, which no frame is made of), each
/// with its source and where it lies.
fn unframed(scene: &Scene) -> Vec<(Option<NodeId>, ItemKind, Transform, Option<Rect>)> {
    leaves(scene)
        .into_iter()
        .filter(|leaf| leaf.path().is_none())
        .map(|leaf| (leaf.source, leaf.kind, leaf.transform, leaf.clip))
        .collect()
}

/// Asserts that two scenes are the same in everything: what is drawn, what can be hit and what is warned of.
#[track_caller]
fn assert_same_scene(actual: &Scene, expected: &Scene, what: &str) {
    assert!(
        actual.display_list == expected.display_list,
        "{what}: the drawing differs"
    );
    assert!(
        actual.hit_map == expected.hit_map,
        "{what}: the hit map differs"
    );
    assert_eq!(actual.warnings, expected.warnings, "{what}");
}

// ---------------------------------------------------------------------------------------------------------------
// Frames
// ---------------------------------------------------------------------------------------------------------------

// Why: the frame of an axes is its outline alone. Hiding it must leave the plot area where it is, every tick label
// and artist as drawn, and take away the closed outline of the plot box, as turning the box off did.
#[test]
fn a_hidden_axes_frame_removes_the_outline_and_nothing_else() {
    let (framed, ax, _) = plot();
    let mut bare = Fx::new();
    bare.fig = framed.fig.clone();
    bare.ax(ax).frame.visible = false;
    let (framed, bare) = (
        compile_figure(&framed.build()),
        compile_figure(&bare.build()),
    );
    let plot = axes_hit(&framed, ax).plot_rect;
    let boxes = |scene: &Scene| {
        outlines(scene, ax)
            .into_iter()
            .filter(|leaf| leaf.bbox() == Some(plot))
            .count()
    };
    assert_eq!(boxes(&framed), 1, "a visible frame outlines the plot box");
    assert_eq!(boxes(&bare), 0, "a hidden frame draws no outline");
    assert!(framed.hit_map == bare.hit_map, "nothing moves");
    assert!(unframed(&framed) == unframed(&bare), "nothing else changes");
}

// Why: the frame of an inside legend is its background and outline. Hiding it must leave every entry where it is
// and draw no backdrop behind them, as an unboxed legend did.
#[test]
fn a_hidden_inside_legend_frame_removes_the_backdrop_and_keeps_the_entries() {
    let build = |frame: bool| {
        let (mut fx, ax, _) = plot();
        let mut legend = InsideLegend::default();
        legend.frame.visible = frame;
        fx.ax(ax).legend = Some(Legend::Inside(legend));
        (compile_figure(&fx.build()), ax)
    };
    let (framed, ax) = build(true);
    let (bare, _) = build(false);
    let entries = axes_legend_entries(&framed, ax);
    assert_eq!(entries.len(), 2);
    assert_eq!(axes_legend_entries(&bare, ax), entries);
    assert!(unframed(&framed) == unframed(&bare), "the entries stay");
    // The backdrop is the one filled rectangle that covers every entry.
    let backdrops = |scene: &Scene| {
        from_source(&leaves(scene), ax)
            .into_iter()
            .filter(|leaf| {
                leaf.path().is_some_and(|path| path.fill.is_some())
                    && leaf.bbox().is_some_and(|b| {
                        entries
                            .iter()
                            .all(|e| crate::probe::inside(e.rect, b, 1e-6))
                            && b.width < axes_hit(scene, ax).plot_rect.width / 2.0
                    })
            })
            .count()
    };
    assert_eq!(backdrops(&framed), 1);
    assert_eq!(backdrops(&bare), 0);
}

// Why: the frame of a panel legend is the border around the panel's area. Hiding it must draw no border and still
// list every entry, as an unboxed panel did.
#[test]
fn a_hidden_panel_legend_frame_removes_the_border_and_keeps_the_entries() {
    let build = |frame: bool| {
        let mut fx = Fx::new();
        fx.fig.layout.cols = 2;
        let ax = fx.axes2d(0, 0);
        let panel = fx.panel(cell(0, 1, 1, 1));
        fx.named_line(ax, "first", |_| {});
        fx.legend_in(ax, panel);
        fx.legend_mut(panel).frame.visible = frame;
        (compile_figure(&fx.build()), panel)
    };
    let (framed, panel) = build(true);
    let (bare, _) = build(false);
    assert_eq!(outlines(&framed, panel).len(), 1);
    assert_eq!(outlines(&bare, panel).len(), 0);
    assert_eq!(panel_entries(&bare, panel).len(), 1);
    assert_eq!(panel_rect(&bare, panel), panel_rect(&framed, panel));
    assert!(text_bbox(&leaves(&bare), "first").is_some());
}

// ---------------------------------------------------------------------------------------------------------------
// Inside legends and inside colourbars
// ---------------------------------------------------------------------------------------------------------------

// Why: a hidden legend must be exactly an absent one to the reader of the page: nothing drawn, nothing to click,
// nothing warned of and nothing moved, wherever the legend would have been placed. `best` is placed by the data,
// so it is covered too. The comparison would prove nothing if the visible legend drew nothing, so that is checked.
#[test]
fn a_hidden_inside_legend_compiles_to_the_scene_of_an_axes_without_a_legend() {
    for location in [
        LegendLocation::NorthEast,
        LegendLocation::Best,
        LegendLocation::Centre,
    ] {
        let build = |legend: Option<InsideLegend>| {
            let (mut fx, ax, _) = plot();
            fx.ax(ax).legend = legend.map(Legend::Inside);
            (compile_figure(&fx.build()), ax)
        };
        let shown = InsideLegend {
            location,
            ..InsideLegend::default()
        };
        let hidden = InsideLegend {
            visible: false,
            ..shown.clone()
        };
        let (absent, ax) = build(None);
        let (hidden, _) = build(Some(hidden));
        let (shown, _) = build(Some(shown));
        assert_same_scene(&hidden, &absent, &format!("{location:?}"));
        assert!(axes_legend_entries(&hidden, ax).is_empty());
        assert_eq!(axes_legend_entries(&shown, ax).len(), 2, "{location:?}");
        assert!(shown.display_list != absent.display_list);
    }
}

// Why: a hidden colourbar must be exactly an absent one: no bar, no backdrop, no labels, nothing to drag and no
// warning, on every edge of the plot area.
#[test]
fn a_hidden_inside_colourbar_compiles_to_the_scene_of_an_axes_without_a_colourbar() {
    for side in [
        InsideColourbarSide::South,
        InsideColourbarSide::North,
        InsideColourbarSide::East,
        InsideColourbarSide::West,
    ] {
        let build = |visible: Option<bool>| {
            let (mut fx, ax, scale) = plot();
            fx.scale_mut(scale).title = Some(Title::new(Text::plain("Depth (m)")));
            fx.ax(ax).colourbar = visible.map(|visible| InsideColourbar {
                visible,
                colour_scale: scale,
                side,
                ..InsideColourbar::default()
            });
            (compile_figure(&fx.build()), ax)
        };
        let (absent, ax) = build(None);
        let (hidden, _) = build(Some(false));
        let (shown, _) = build(Some(true));
        assert_same_scene(&hidden, &absent, &format!("{side:?}"));
        assert!(hidden.hit_map.colourbars.is_empty(), "{side:?}");
        assert!(text_bbox(&leaves(&hidden), "Depth (m)").is_none());
        assert_eq!(
            shown
                .hit_map
                .colourbars
                .iter()
                .filter(|bar| bar.owner == ColourbarOwner::Axes(ax))
                .count(),
            1,
            "{side:?}"
        );
    }
}

// Why: a hidden colourbar that names a scale the figure does not have draws nothing, so the compiler must say
// nothing of it either; validation reports the reference, which is where the author is told.
#[test]
fn a_hidden_inside_colourbar_of_an_unknown_scale_compiles_without_a_warning() {
    let build = |colourbar: Option<InsideColourbar>| {
        let (mut fx, ax, _) = plot();
        fx.ax(ax).colourbar = colourbar;
        compile_figure(&fx.build())
    };
    let hidden = build(Some(InsideColourbar {
        visible: false,
        colour_scale: NodeId(9_999),
        ..InsideColourbar::default()
    }));
    assert_same_scene(&hidden, &build(None), "an unknown scale");
}

// Why: an axes lists its entries either inside its plot area or in a panel. Hiding an inside legend must not send
// the entries of its axes anywhere else, and must not disturb the panel that other axes name.
#[test]
fn hiding_an_inside_legend_leaves_every_panel_listing_as_it_was() {
    let build = |legend: Option<InsideLegend>| {
        let mut fx = Fx::new();
        fx.fig.layout.rows = 2;
        fx.fig.layout.cols = 2;
        let left = fx.axes2d(0, 0);
        let right = fx.axes2d(0, 1);
        let panel = fx.panel(cell(1, 0, 1, 2));
        fx.named_line(left, "Sensor A", |_| {});
        fx.named_line(right, "Sensor B", |_| {});
        fx.legend_in(left, panel);
        fx.ax(right).legend = legend.map(Legend::Inside);
        (compile_figure(&fx.build()), panel)
    };
    let (absent, panel) = build(None);
    let (shown, _) = build(Some(InsideLegend::default()));
    let (hidden, _) = build(Some(InsideLegend {
        visible: false,
        ..InsideLegend::default()
    }));
    assert_same_scene(&hidden, &absent, "a hidden inside legend beside a panel");
    let listed = |scene: &Scene| panel_entries(scene, panel);
    assert_eq!(listed(&hidden).len(), 1, "the panel lists the left axes");
    assert_eq!(listed(&hidden), listed(&shown));
}

// ---------------------------------------------------------------------------------------------------------------
// Panels
// ---------------------------------------------------------------------------------------------------------------

/// The content a panel of [`beside`] holds.
#[derive(Clone, Copy, Debug)]
enum Holds {
    /// A legend that the axes names.
    Legend,
    /// A standing colourbar of the scale of the image.
    Colourbar,
}

/// A figure of one row and three columns, the last two sized as `side` says: an axes that holds an image and a named
/// line, then a titled panel that holds `holds`, then a second axes. `panel` says whether the panel exists and, if
/// so, whether it is visible. Returns the figure, its two axes and the identifier the panel has or would have.
fn beside(side: TrackSize, holds: Holds, panel: Option<bool>) -> (Figure, [NodeId; 2], NodeId) {
    let mut fx = Fx::new();
    fx.fig.layout.cols = 3;
    fx.fig.layout.col_weights = vec![TrackSize::Weight(2.0), side, TrackSize::Weight(1.0)];
    let ax = fx.axes2d(0, 0);
    let other = fx.axes2d(0, 2);
    let scale = scale(&mut fx);
    fx.scalar_image(
        ax,
        vec![1, 2],
        vec![0.0, 10.0],
        Some(scale),
        xy(None, None),
        |_| {},
    );
    fx.named_line(ax, "A rather long entry", |_| {});
    fx.named_line(other, "other", |_| {});
    let id = fx.node();
    if let Some(visible) = panel {
        fx.fig.panels.push(Panel {
            id,
            cell: cell(0, 1, 1, 1),
            visible,
            location: PanelLocation::Centre,
            title: Some(Title::new(Text::plain("Key heading"))),
            content: match holds {
                Holds::Legend => PanelContent::Legend(ironlab_ir::PanelLegend::default()),
                Holds::Colourbar => PanelContent::Colourbar(PanelColourbar {
                    colour_scale: scale,
                    orientation: ColourbarOrientation::Vertical,
                    ..PanelColourbar::default()
                }),
            },
        });
    }
    if matches!(holds, Holds::Legend) {
        // Why: the axes names the panel whether or not the figure has it, so that the three figures differ in the
        // panel alone; an axes that names a panel the figure lacks lists its entries nowhere.
        fx.legend_in(ax, id);
    }
    (fx.build(), [ax, other], id)
}

// Why: a hidden panel must draw nothing, be nowhere in the hit map and warn of nothing, whatever it holds and
// however its track is sized: it compiles to the scene of the figure that has no such panel. In a fitted track that
// is the statement that the panel takes no room, so the track collapses as an empty fitted track does; in a
// weighted track the track keeps its share whether or not anything is in it.
#[test]
fn a_hidden_panel_compiles_to_the_scene_of_the_figure_without_the_panel() {
    for side in [TrackSize::Weight(1.0), TrackSize::Fit] {
        for holds in [Holds::Legend, Holds::Colourbar] {
            let what = format!("{side:?}, {holds:?}");
            let (absent, _, _) = beside(side, holds, None);
            let (hidden, _, panel) = beside(side, holds, Some(false));
            let (shown, _, _) = beside(side, holds, Some(true));
            let (absent, hidden, shown) = (
                compile_figure(&absent),
                compile_figure(&hidden),
                compile_figure(&shown),
            );
            assert_same_scene(&hidden, &absent, &what);
            assert!(from_source(&leaves(&hidden), panel).is_empty(), "{what}");
            assert!(text_bbox(&leaves(&hidden), "Key heading").is_none());
            assert!(
                text_bbox(&leaves(&shown), "Key heading").is_some(),
                "{what}: the visible panel is drawn"
            );
        }
    }
}

// Why: hiding a panel in a weighted track is how an author blanks a tile without the page reflowing, so every other
// tile must stay exactly where it was while the panel was visible.
#[test]
fn a_hidden_panel_in_a_weighted_track_leaves_the_other_tiles_where_they_were() {
    let side = TrackSize::Weight(1.0);
    let (shown, axes, _) = beside(side, Holds::Legend, Some(true));
    let (hidden, _, _) = beside(side, Holds::Legend, Some(false));
    let (shown, hidden) = (compile_figure(&shown), compile_figure(&hidden));
    for ax in axes {
        assert_eq!(
            axes_hit(&hidden, ax).plot_rect,
            axes_hit(&shown, ax).plot_rect
        );
    }
}

// Why: a fitted track takes the room its panels need, so a hidden panel must give its room back: the plot areas
// beside it grow to where they are when the track is empty, and they are smaller while the panel is visible.
#[test]
fn a_hidden_panel_in_a_fitted_track_takes_no_room() {
    for holds in [Holds::Legend, Holds::Colourbar] {
        let width = |panel: Option<bool>| {
            let (fig, axes, _) = beside(TrackSize::Fit, holds, panel);
            let scene = compile_figure(&fig);
            axes.map(|ax| axes_hit(&scene, ax).plot_rect.width)
        };
        let (absent, hidden, shown) = (width(None), width(Some(false)), width(Some(true)));
        assert_eq!(hidden, absent, "{holds:?}");
        assert!(
            shown[0] < hidden[0] - 1.0 && shown[1] < hidden[1] - 1.0,
            "{holds:?}: the visible panel takes room: {shown:?} against {hidden:?}"
        );
    }
}

// Why: a fitted track is as large as the largest panel in it, so a hidden panel that shares a fitted track with a
// visible one must not count: the track is sized by the visible panel alone.
#[test]
fn a_fitted_track_is_sized_by_its_visible_panels_alone() {
    let build = |wide: Option<bool>| {
        let mut fx = Fx::new();
        fx.fig.layout.rows = 2;
        fx.fig.layout.cols = 2;
        fx.fig.layout.col_weights = vec![TrackSize::Weight(1.0), TrackSize::Fit];
        let top = fx.axes2d(0, 0);
        let bottom = fx.axes2d(1, 0);
        fx.named_line(top, "a", |_| {});
        fx.named_line(bottom, "An entry that is a great deal wider", |_| {});
        let narrow = fx.panel(cell(0, 1, 1, 1));
        fx.legend_in(top, narrow);
        let id = fx.node();
        if let Some(visible) = wide {
            let wide = fx.panel(cell(1, 1, 1, 1));
            assert_eq!(wide.0, id.0 + 1);
            fx.panel_mut(wide).visible = visible;
            fx.legend_in(bottom, wide);
        }
        let scene = compile_figure(&fx.build());
        (panel_rect(&scene, narrow), axes_hit(&scene, top).plot_rect)
    };
    let (absent, hidden, shown) = (build(None), build(Some(false)), build(Some(true)));
    assert_eq!(hidden, absent);
    assert!(
        shown.0.width > hidden.0.width + 1.0,
        "the wide panel widens the column while it is visible"
    );
}

// Why: the viewer hits, hovers and drags through the hit map alone, so a hidden panel, legend or colourbar is out
// of reach of the pointer exactly when the hit map holds nothing of it, while everything visible is still there.
#[test]
fn nothing_hidden_is_in_the_hit_map() {
    let build = |visible: bool| {
        let (mut fx, ax, scale) = plot();
        fx.fig.layout.cols = 3;
        fx.ax(ax).legend = Some(Legend::Inside(InsideLegend {
            visible,
            ..InsideLegend::default()
        }));
        fx.ax(ax).colourbar = Some(InsideColourbar {
            visible,
            colour_scale: scale,
            ..InsideColourbar::default()
        });
        let other = fx.axes2d(0, 1);
        fx.named_line(other, "listed", |_| {});
        let key = fx.panel(cell(0, 2, 1, 1));
        fx.panel_mut(key).visible = visible;
        fx.legend_in(other, key);
        (compile_figure(&fx.build()), ax, key)
    };
    let (shown, ax, key) = build(true);
    assert!(shown.hit_map.panels.iter().any(|p| p.id == key));
    assert_eq!(shown.hit_map.colourbars.len(), 1);
    assert_eq!(axes_legend_entries(&shown, ax).len(), 2);
    assert_eq!(panel_entries(&shown, key).len(), 1);

    let (hidden, ax, key) = build(false);
    assert!(hidden.hit_map.panels.is_empty());
    assert!(hidden.hit_map.colourbars.is_empty());
    assert!(hidden.hit_map.legend_entries.is_empty());
    assert!(
        hidden
            .hit_map
            .legend_entries
            .iter()
            .all(|e| e.legend != LegendOwner::Panel(key) && e.legend != LegendOwner::Axes(ax))
    );
    assert_eq!(hidden.hit_map.axes.len(), 2, "the axes are still hit");
}

// ---------------------------------------------------------------------------------------------------------------
// Keys
// ---------------------------------------------------------------------------------------------------------------

// Why: a key is hidden by default, and hiding a key that has a label must draw exactly what a key that was never
// shown draws, while keeping the label so that showing the key again writes it.
#[test]
fn a_hidden_key_draws_nothing_and_keeps_its_label_for_when_it_is_shown() {
    let build = |key: Key| {
        let (mut fx, ax, scale) = plot();
        let ColourScaleKind::Continuous(kind) = &mut fx.scale_mut(scale).kind else {
            unreachable!()
        };
        kind.above = ColourScaleOutOfRange {
            policy: OutOfRange::Clamp,
            key,
        };
        fx.ax(ax).colourbar = Some(InsideColourbar {
            colour_scale: scale,
            ..InsideColourbar::default()
        });
        compile_figure(&fx.build())
    };
    let label = Some(Text::plain("too hot"));
    let never = build(Key::default());
    let hidden = build(Key {
        visible: false,
        label: label.clone(),
    });
    let shown = build(Key {
        visible: true,
        label,
    });
    assert_same_scene(&hidden, &never, "a hidden key with a label");
    assert!(never.hit_map.colourbars[0].keys.is_empty());
    assert!(text_bbox(&leaves(&hidden), "too hot").is_none());
    let keys = &shown.hit_map.colourbars[0].keys;
    assert_eq!(keys.len(), 1);
    assert_eq!(keys[0].key, ColourScaleKey::Above);
    assert_eq!(keys[0].label, "too hot");
    assert!(text_bbox(&leaves(&shown), "too hot").is_some());
}
