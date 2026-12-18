//! Titles and labels as parts in the facade: the setters that show and hide the title of a figure, an axes, a panel
//! and a colour scale and the label of an axis and of an artist, and the alignment of a title, which may be set
//! before or after its text.

mod common;

use common::{artist, axes};
use ironlab::ir::{Label, Title};
use ironlab::prelude::*;

/// A hidden title that says `text` with the given alignment.
fn hidden(text: &str, align: TitleAlign) -> Option<Title> {
    Some(Title::new(text).with_align(align).hidden())
}

// WHY: a title or a label is a part of the figure model with a visibility of its own, and a part that the facade
// could not reach could be hidden only by editing the figure by hand. Each setter must hide its own part, keep what
// the part says, and leave the figure valid.
#[test]
fn every_title_and_axis_label_is_hidden_through_the_facade_and_keeps_its_text() {
    let mut fig = Figure::new()
        .tiles(1, 2)
        .title("Family")
        .title_visible(false);
    let ax = fig
        .axes3(0, 0)
        .title("Section")
        .xlabel("x")
        .ylabel("y")
        .zlabel("z")
        .title_visible(false)
        .xlabel_visible(false)
        .ylabel_visible(false)
        .zlabel_visible(false)
        .id();
    let panel = fig.panel(0, 1).title("Key").title_visible(false).id();
    let scale = fig.colour_scale().title("Speed").title_visible(false).id();

    assert_eq!(fig.ir().title, hidden("Family", TitleAlign::Centre));
    let a = axes(&fig, ax);
    assert_eq!(a.title, hidden("Section", TitleAlign::Centre));
    for (axis, text) in [(&a.x, "x"), (&a.y, "y"), (&a.z, "z")] {
        assert_eq!(axis.label, Some(Label::new(text).hidden()));
    }
    assert_eq!(
        fig.ir().panel(panel).unwrap().title,
        hidden("Key", TitleAlign::Left)
    );
    assert_eq!(
        scale_title(&fig, scale),
        hidden("Speed", TitleAlign::Centre)
    );
    assert!(fig.validate().is_valid(), "{:?}", fig.validate());

    fig.axes(0, 0).title_visible(true).xlabel_visible(true);
    let a = axes(&fig, ax);
    assert_eq!(a.title, Some(Title::new("Section")));
    assert_eq!(a.x.label, Some(Label::new("x")));
    assert_eq!(a.y.label, Some(Label::new("y").hidden()));
}

// WHY: showing or hiding says nothing about what a part says, so it must not invent a title or a label on a node
// that has none; an empty heading that appeared from a visibility setter would be a part nobody wrote.
#[test]
fn a_visibility_setter_leaves_a_node_without_the_part_as_it_is() {
    let mut fig = Figure::new().title_visible(true);
    let ax = fig
        .axes(0, 0)
        .title_visible(true)
        .xlabel_visible(false)
        .id();
    let line = fig
        .axes(0, 0)
        .plot([0.0, 1.0], [0.0, 1.0])
        .label_visible(true)
        .id();
    assert_eq!(fig.ir().title, None);
    assert_eq!(axes(&fig, ax).title, None);
    assert_eq!(axes(&fig, ax).x.label, None);
    assert_eq!(artist(&fig, line).label(), None);
}

// WHY: every kind of artist has a label, so every handle must be able to hide it, or the artists of some kind could
// leave a legend only by losing their names. The text stays as the name of the artist, and setting the label again
// shows it, because writing a label is asking for it to be read.
#[test]
fn every_artist_handle_hides_its_label_and_keeps_the_text_as_its_name() {
    let x = linspace(0.0, 1.0, 4);
    let y = linspace(0.0, 1.0, 3);
    let z = Matrix::from_fn(3, 4, |row, col| (row + col) as f64);
    let pixels = Pixels::from_rgba8(1, 1, &[255, 0, 0, 255]).unwrap();
    let mut fig = Figure::new().tiles(1, 2);
    let mut ax = fig.axes(0, 0);
    let mut ids = vec![
        ax.plot(&x, &x).label("named").label_visible(false).id(),
        ax.scatter(&x, &x).label("named").label_visible(false).id(),
        ax.contour(&x, &y, &z)
            .label("named")
            .label_visible(false)
            .id(),
        ax.quiver(&x, &x, &x, &x)
            .label("named")
            .label_visible(false)
            .id(),
        ax.image(&pixels).label("named").label_visible(false).id(),
        ax.scalar_image(&z).label("named").label_visible(false).id(),
        ax.bar(&x, &x).label("named").label_visible(false).id(),
        ax.stairs(&x, &y).label("named").label_visible(false).id(),
        ax.cells(&z).label("named").label_visible(false).id(),
        ax.hist(&x).label("named").label_visible(false).id(),
        ax.hist2d(&x, &x).label("named").label_visible(false).id(),
    ];
    ids.push(
        fig.axes3(0, 1)
            .surf(&x, &y, &z)
            .label("named")
            .label_visible(false)
            .id(),
    );
    for &id in &ids {
        let artist = artist(&fig, id);
        assert_eq!(artist.label(), Some(&Label::new("named").hidden()), "{id}");
        assert_eq!(artist.label_text(), Some(&Text::new("named")), "{id}");
        assert_eq!(artist.shown_label(), None, "{id}");
    }

    let line = fig
        .axes(0, 0)
        .plot(&x, &x)
        .label("a")
        .label_visible(false)
        .label("b")
        .id();
    assert_eq!(artist(&fig, line).shown_label(), Some(&Text::new("b")));
}

// WHY: an author hides the label of a line to keep it out of the key, so the legend of its axes must list the other
// lines and not that one, as it lists no line without a label.
#[test]
fn a_line_whose_label_is_hidden_is_not_listed_in_the_legend() {
    let mut fig = Figure::new();
    let mut ax = fig.axes(0, 0);
    let kept = ax.plot([0.0, 1.0], [0.0, 1.0]).label("kept").id();
    ax.plot([0.0, 1.0], [1.0, 0.0])
        .label("left out")
        .label_visible(false);
    ax.legend(LegendLocation::Best);
    let scene = common::compile(&fig);
    let listed: Vec<NodeId> = scene
        .hit_map
        .legend_entries
        .iter()
        .flat_map(|entry| entry.targets.iter().map(|target| target.1))
        .collect();
    assert_eq!(listed, [kept]);
}

// WHY: the alignment of a title was a property of its node, which a program could set before the title; it now
// belongs to the title, and a program must not have to know that. The two setters give the same title in either
// order, on every node that has one, and setting the text again keeps the alignment.
#[test]
fn the_alignment_of_a_title_may_be_set_before_or_after_its_text() {
    let wanted = Some(Title::new("Heading").with_align(TitleAlign::Right));

    let after = Figure::new()
        .title("Heading")
        .title_align(TitleAlign::Right);
    let before = Figure::new()
        .title_align(TitleAlign::Right)
        .title("Heading");
    assert_eq!(after.ir().title, wanted);
    assert_eq!(before.ir().title, wanted);

    let mut fig = Figure::new().tiles(2, 2);
    let a = fig
        .axes(0, 0)
        .title("Heading")
        .title_align(TitleAlign::Right)
        .id();
    let b = fig
        .axes(0, 1)
        .title_align(TitleAlign::Right)
        .title("Heading")
        .id();
    assert_eq!(axes(&fig, a).title, wanted);
    assert_eq!(axes(&fig, b).title, wanted);

    let a = fig
        .panel(1, 0)
        .title("Heading")
        .title_align(TitleAlign::Right)
        .id();
    let b = fig
        .panel(1, 1)
        .title_align(TitleAlign::Right)
        .title("Heading")
        .id();
    assert_eq!(fig.ir().panel(a).unwrap().title, wanted);
    assert_eq!(fig.ir().panel(b).unwrap().title, wanted);

    let a = fig
        .colour_scale()
        .title("Heading")
        .title_align(TitleAlign::Right)
        .id();
    let b = fig
        .colour_scale()
        .title_align(TitleAlign::Right)
        .title("Heading")
        .id();
    assert_eq!(scale_title(&fig, a), wanted);
    assert_eq!(scale_title(&fig, b), wanted);

    fig.axes(0, 0).title("Renamed");
    let renamed = Some(Title::new("Renamed").with_align(TitleAlign::Right));
    assert_eq!(fig.ir().axes[0].title, renamed);
}

/// Returns the title of the colour scale with the given identifier.
#[track_caller]
fn scale_title(fig: &Figure, id: NodeId) -> Option<Title> {
    let scale = fig.ir().colour_scales.iter().find(|scale| scale.id == id);
    scale.expect("the figure holds the scale").title.clone()
}

// WHY: an alignment set on a node that never receives a title must draw nothing and take no room, as the alignment
// of an untitled node never did: the figure is laid out exactly as one that set no alignment.
#[test]
fn an_alignment_without_a_title_draws_nothing_and_leaves_the_figure_valid() {
    let build = |aligned: bool| {
        let mut fig = Figure::new();
        if aligned {
            fig = fig.title_align(TitleAlign::Left);
        }
        let mut ax = fig.axes(0, 0);
        ax.plot([0.0, 1.0], [0.0, 1.0]).label("run");
        if aligned {
            ax.title_align(TitleAlign::Right);
        }
        ax.legend(LegendLocation::Best);
        fig
    };
    let aligned = build(true);
    assert!(aligned.validate().is_valid(), "{:?}", aligned.validate());
    assert!(common::compile(&aligned) == common::compile(&build(false)));
}
