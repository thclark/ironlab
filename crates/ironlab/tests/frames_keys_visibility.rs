//! Frames, keys and the visibility of panels, inside legends and inside colourbars in the facade: the setters that
//! existed keep their names and their results, and each part that can now be hidden while it keeps what it holds has
//! a setter that hides it and shows it again.

mod common;

use common::axes;
use ironlab::ir::{ColourScaleKind, InsideColourbar, Key, PanelContent};
use ironlab::prelude::*;
use ironlab::{Frame, InsideLegend, Label, Legend, TickLabels, Title};

// WHY: `box_on`, `legend_boxed` and the `boxed` of a panel legend are how every existing program turns a frame off,
// so each must set the visibility of its own frame, and nothing else, under its old name.
#[test]
fn the_box_setters_set_the_visibility_of_their_frames() {
    let mut fig = Figure::new().tiles(1, 2);
    let ax = fig.axes(0, 0).id();
    assert_eq!(axes(&fig, ax).frame, Frame { visible: true });
    fig.axes(0, 0)
        .box_on(false)
        .legend(LegendLocation::NorthWest)
        .legend_boxed(false);
    let panel = fig.panel(0, 1).legend().boxed(false).id();

    assert_eq!(axes(&fig, ax).frame, Frame { visible: false });
    assert_eq!(
        axes(&fig, ax).legend,
        Some(Legend::Inside(InsideLegend {
            location: LegendLocation::NorthWest,
            frame: Frame { visible: false },
            ..InsideLegend::default()
        }))
    );
    let PanelContent::Legend(legend) = &fig.ir().panel(panel).unwrap().content else {
        panic!("the panel holds a legend");
    };
    assert_eq!(legend.frame, Frame { visible: false });

    fig.axes(0, 0).box_on(true).legend_boxed(true);
    assert!(axes(&fig, ax).frame.visible);
    assert_eq!(
        axes(&fig, ax).legend,
        Some(Legend::Inside(InsideLegend {
            location: LegendLocation::NorthWest,
            ..InsideLegend::default()
        }))
    );
}

// WHY: `legend_off` removes a legend with everything set on it. Hiding is the other choice the model now offers,
// and a part that the facade could not reach could be hidden only by editing the figure by hand: hiding must keep
// the location, the frame, the layout and the entries, and showing must bring them back.
#[test]
fn an_inside_legend_is_hidden_and_shown_and_keeps_what_was_set_on_it() {
    let mut fig = Figure::new();
    let mut ax = fig.axes(0, 0);
    let line = ax.plot([0.0, 1.0], [0.0, 1.0]).label("Linear").id();
    let id = ax
        .legend(LegendLocation::SouthWest)
        .legend_columns(LegendEntryColumns::Count(2))
        .legend_entries(LegendEntries::Explicit(vec![LegendItem::artist(line)]))
        .legend_visible(false)
        .id();
    let Some(Legend::Inside(hidden)) = axes(&fig, id).legend.clone() else {
        panic!("the axes keeps its legend");
    };
    assert!(!hidden.visible);
    assert_eq!(hidden.location, LegendLocation::SouthWest);
    assert_eq!(hidden.layout.columns, LegendEntryColumns::Count(2));
    assert_eq!(
        hidden.entries,
        LegendEntries::Explicit(vec![LegendItem::artist(line)])
    );
    assert!(fig.validate().is_valid(), "{:?}", fig.validate());

    fig.axes(0, 0).legend_visible(true);
    assert_eq!(
        axes(&fig, id).legend,
        Some(Legend::Inside(InsideLegend {
            visible: true,
            ..hidden
        }))
    );
    fig.axes(0, 0).legend_off();
    assert_eq!(axes(&fig, id).legend, None);
}

// WHY: the visibility belongs to a legend inside the plot area. An axes that has no legend, or lists its entries in
// a panel, has nothing of its own to show or hide, so the setter must not create a legend or take the axes out of
// its panel.
#[test]
fn legend_visible_leaves_an_axes_without_an_inside_legend_as_it_is() {
    let mut fig = Figure::new().tiles(1, 2);
    let key = fig.panel(0, 1).id();
    let bare = fig.axes(0, 0).legend_visible(true).id();
    assert_eq!(axes(&fig, bare).legend, None);
    fig.axes(0, 0).legend_in(key).legend_visible(false);
    assert_eq!(axes(&fig, bare).legend, Some(Legend::Panel(key)));
    fig.axes(0, 0).colourbar_visible(false);
    assert_eq!(axes(&fig, bare).colourbar, None);
}

// WHY: `colourbar_off` removes an inside colourbar with its length and the placement of its title. Hiding must keep
// them, and naming a scale again through `colourbar` must show the bar, because that call is how a program asks for
// a colourbar.
#[test]
fn an_inside_colourbar_is_hidden_and_shown_and_keeps_what_was_set_on_it() {
    let mut fig = Figure::new();
    let mut ax = fig.axes(0, 0);
    ax.scalar_image(Matrix::from_fn(4, 4, |row, col| (row + col) as f64));
    let scale = ax.colour_scale().id();
    ax.colourbar(scale, InsideColourbarSide::East)
        .length(0.5)
        .title_placement(ColourbarTitlePlacement::Above);
    let id = ax.colourbar_visible(false).id();
    let hidden = InsideColourbar {
        visible: false,
        colour_scale: scale,
        side: InsideColourbarSide::East,
        length: 0.5,
        title_placement: ColourbarTitlePlacement::Above,
    };
    assert_eq!(axes(&fig, id).colourbar, Some(hidden));
    assert!(fig.validate().is_valid(), "{:?}", fig.validate());

    fig.axes(0, 0).colourbar_visible(true);
    let shown = InsideColourbar {
        visible: true,
        ..hidden
    };
    assert_eq!(axes(&fig, id).colourbar, Some(shown));

    fig.axes(0, 0).colourbar_visible(false);
    fig.axes(0, 0).colourbar(scale, InsideColourbarSide::West);
    assert_eq!(
        axes(&fig, id).colourbar,
        Some(InsideColourbar {
            side: InsideColourbarSide::West,
            ..shown
        })
    );
    fig.axes(0, 0).colourbar_off();
    assert_eq!(axes(&fig, id).colourbar, None);
}

// WHY: a panel is hidden as a whole, title and content together, and keeps both, its location and its cells, so
// that the axes that list their entries in it stay valid and showing it restores the page. `align` keeps its name
// and sets the location.
#[test]
fn a_panel_is_hidden_and_shown_and_keeps_its_title_its_content_and_its_cells() {
    let mut fig = Figure::new().tiles(1, 2).fit_col(1);
    let panel = fig
        .panel(0, 1)
        .title("Key")
        .align(PanelLocation::NorthWest)
        .visible(false)
        .id();
    let mut ax = fig.axes(0, 0);
    ax.plot([0.0, 1.0], [0.0, 1.0]).label("Linear");
    ax.legend_in(panel);

    let hidden = fig.ir().panel(panel).unwrap().clone();
    assert!(!hidden.visible);
    assert_eq!(hidden.location, PanelLocation::NorthWest);
    assert_eq!(
        hidden.title,
        Some(Title::new("Key").with_align(TitleAlign::Left))
    );
    assert_eq!((hidden.cell.row, hidden.cell.col), (0, 1));
    assert!(matches!(hidden.content, PanelContent::Legend(_)));
    let report = fig.validate();
    assert!(report.is_valid(), "{report:?}");
    assert!(report.warnings.is_empty(), "{report:?}");

    fig.panel(0, 1).visible(true);
    let mut shown = hidden;
    shown.visible = true;
    assert_eq!(fig.ir().panel(panel).unwrap(), &shown);
}

// WHY: once `show_key` or `key_label` has shown a key there was no way back short of rebuilding the scale. Hiding a
// key must keep its label and the policy of its category, so that showing it again writes the same text, and a key
// that the kind of the scale does not have must leave the scale as it is, as the other key setters do.
#[test]
fn a_key_is_hidden_and_shown_and_keeps_its_label() {
    let mut fig = Figure::new();
    let mut ax = fig.axes(0, 0);
    ax.scalar_image(Matrix::from_fn(2, 2, |row, col| (row + col) as f64));
    let s = ax
        .colour_scale()
        .limits(0.0, 1.0)
        .key_label(ColourScaleKey::Above, "too hot")
        .show_key(ColourScaleKey::Below)
        .key_visible(ColourScaleKey::Above, false)
        .key_visible(ColourScaleKey::Outside, true)
        .id();
    let above = |fig: &Figure| {
        let scale = fig.ir().colour_scale(s).unwrap();
        let ColourScaleKind::Continuous(kind) = &scale.kind else {
            panic!("the scale is continuous");
        };
        (kind.above.key.clone(), kind.below.key.clone())
    };
    assert_eq!(
        above(&fig),
        (
            Key {
                visible: false,
                label: Some(Text::from("too hot"))
            },
            Key {
                visible: true,
                label: None
            }
        )
    );
    fig.axes(0, 0)
        .colour_scale()
        .key_visible(ColourScaleKey::Above, true);
    assert_eq!(
        above(&fig).0,
        Key {
            visible: true,
            label: Some(Text::from("too hot"))
        }
    );
}

// WHY: a program that builds a title, a label or a frame of the model by hand names its type, so the types must be
// reachable from the root of the crate beside the other parts that the facade exports.
#[test]
fn the_part_types_are_exported_from_the_root_of_the_crate() {
    assert_eq!(Title::new("a").text, Text::from("a"));
    assert_eq!(Label::new("b").text, Text::from("b"));
    assert!(Frame::default().visible);
    assert!(TickLabels::default().visible);
}
