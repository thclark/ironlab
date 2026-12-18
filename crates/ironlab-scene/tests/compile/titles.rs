//! The alignment of axes titles with their plot areas, and the warning raised for text that extends beyond the page.

use ironlab_ir::{
    Aspect, AspectAdjust, FigureSize, Label, NodeId, Text, TickLabelText, Ticks, TileLayout, Title,
    TitleAlign,
};
use ironlab_scene::{Scene, SceneWarningKind};

use crate::common::{Fx, compile_figure, linspace, text};
use crate::probe::{assert_close, axes_hit, centre, leaves, text_bbox};

/// How far, in points, the ink of a title may lie from the edge it is aligned with: the side bearing of its first or
/// last glyph.
const BEARING: f64 = 1.0;

/// A 1 × 2 layout whose left axes has a long title, wide y tick labels and a y label, so that its plot area starts
/// well to the right of its tile.
fn titled(align: TitleAlign) -> (Fx, NodeId) {
    let mut fx = Fx::new();
    fx.fig.layout = TileLayout::new(1, 2);
    let ax = fx.axes2d(0, 0);
    let x = linspace(0.0, 1.0, 11);
    let y: Vec<f64> = x.iter().map(|v| 12_345.0 * v).collect();
    fx.line(ax, &x, &y, None, |_| {});
    fx.ax(ax).y.label = text("Lift per unit span").map(Label::new);
    fx.ax(ax).title = Some(Title::new(Text::plain("Thickness t (m = 0.04)")).with_align(align));
    let other = fx.axes2d(0, 1);
    fx.line(other, &x, &x, None, |_| {});
    (fx, ax)
}

fn title_box(scene: &Scene) -> ironlab_scene::display::Rect {
    text_bbox(&leaves(scene), "Thickness t (m = 0.04)").expect("the title is drawn")
}

// Why: a family sheet names the varied and the fixed parameters in long titles that read from the left edge of the
// plot, as matplotlib's `loc="left"` does; aligning with the tile instead would push the title over the tick labels.
#[test]
fn a_left_aligned_title_starts_at_the_left_edge_of_the_plot_area() {
    let (fx, ax) = titled(TitleAlign::Left);
    let scene = compile_figure(&fx.fig);
    let plot = axes_hit(&scene, ax).plot_rect;
    let title = title_box(&scene);
    assert_close(title.x, plot.x, BEARING);
    assert!(title.bottom() <= plot.y, "the title stays above the plot");
}

// Why: a right-aligned title ends at the right edge of the plot area, not of the tile.
#[test]
fn a_right_aligned_title_ends_at_the_right_edge_of_the_plot_area() {
    let (fx, ax) = titled(TitleAlign::Right);
    let scene = compile_figure(&fx.fig);
    let plot = axes_hit(&scene, ax).plot_rect;
    assert_close(title_box(&scene).right(), plot.right(), BEARING);
}

// Why: the default stays as it was, the title centred over the plot area, so existing figures do not move.
#[test]
fn a_centred_title_is_centred_over_the_plot_area() {
    let (fx, ax) = titled(TitleAlign::Centre);
    let scene = compile_figure(&fx.fig);
    let plot = axes_hit(&scene, ax).plot_rect;
    assert_close(centre(title_box(&scene)).x, centre(plot).x, BEARING);
}

// Why: a plot area that the aspect shrinks is still the plot area; a left-aligned title must follow its left edge,
// which moves right as the box narrows, and sit just above its top edge.
#[test]
fn a_left_aligned_title_follows_a_plot_area_shrunk_by_the_aspect() {
    let (mut fx, ax) = titled(TitleAlign::Left);
    let free = axes_hit(&compile_figure(&fx.fig), ax).plot_rect;
    fx.ax(ax).aspect = Aspect::Equal;
    fx.ax(ax).aspect_adjust = AspectAdjust::Box;
    fx.ax(ax).y.limits = ironlab_ir::Limits::Manual { min: 0.0, max: 3.0 };
    let scene = compile_figure(&fx.fig);
    let plot = axes_hit(&scene, ax).plot_rect;
    assert!(
        plot.x > free.x + 10.0,
        "the box narrows: {plot:?} in {free:?}"
    );
    let title = title_box(&scene);
    assert_close(title.x, plot.x, BEARING);
    assert!(title.bottom() <= plot.y && title.bottom() > plot.y - 20.0);
}

// -------------------------------------------------------------------------------------------------------------------
// Text beyond the page
// -------------------------------------------------------------------------------------------------------------------

/// Returns the source texts that the scene reports as extending beyond the page, with the nodes named.
fn off_page(scene: &Scene) -> Vec<(Option<NodeId>, String)> {
    scene
        .warnings
        .iter()
        .filter_map(|w| match &w.kind {
            SceneWarningKind::TextOutsidePage { text } => Some((w.node, text.clone())),
            _ => None,
        })
        .collect()
}

/// A narrow figure of one axes.
fn narrow() -> (Fx, NodeId) {
    let mut fx = Fx::new();
    fx.fig.size = FigureSize {
        width_mm: 50.0,
        height_mm: 40.0,
    };
    let ax = fx.axes2d(0, 0);
    fx.line(ax, &[0.0, 1.0], &[0.0, 1.0], None, |_| {});
    (fx, ax)
}

const LONG: &str = "Position of maximum camber p with m = 0.04 and t = 0.12 held fixed";

// Why: a title too long for its figure used to be clipped by the page edge without a word, and four titles of the
// yFoil family sheets were reworded only after a reader noticed; the scene must say which text left the page.
#[test]
fn an_axes_title_beyond_the_page_is_reported_against_its_axes() {
    let (mut fx, ax) = narrow();
    fx.ax(ax).title = Some(Title::new(Text::plain(LONG)));
    let scene = compile_figure(&fx.fig);
    assert_eq!(off_page(&scene), vec![(Some(ax), LONG.to_owned())]);
}

// Why: a left-aligned title runs only to the right, so it leaves the page at the right edge, and is reported there
// too.
#[test]
fn a_left_aligned_title_beyond_the_right_edge_is_reported() {
    let (mut fx, ax) = narrow();
    fx.ax(ax).title = Some(Title::new(Text::plain(LONG)).with_align(TitleAlign::Left));
    let scene = compile_figure(&fx.fig);
    assert_eq!(off_page(&scene), vec![(Some(ax), LONG.to_owned())]);
}

// Why: the warning covers every title and label, not only axes titles: the figure title names the figure, and an
// axis label names its axes.
#[test]
fn a_figure_title_and_an_axis_label_beyond_the_page_are_reported() {
    let (mut fx, ax) = narrow();
    fx.fig.title = Some(Title::new(Text::plain(LONG)));
    fx.ax(ax).x.label = Some(Label::new(Text::plain(
        "A horizontal axis label far longer than the page is wide",
    )));
    let scene = compile_figure(&fx.fig);
    let reported = off_page(&scene);
    assert!(
        reported.contains(&(Some(fx.fig.id), LONG.to_owned())),
        "{reported:?}"
    );
    assert!(
        reported.contains(&(
            Some(ax),
            "A horizontal axis label far longer than the page is wide".to_owned()
        )),
        "{reported:?}"
    );
}

// Why: explicit tick labels are author text like a title, and one too long for the page is lost the same way.
#[test]
fn a_tick_label_beyond_the_page_is_reported() {
    let (mut fx, ax) = narrow();
    let label = "an extremely long name for the last category of the strip chart";
    fx.ax(ax).x.ticks = Ticks::Values(vec![0.0, 1.0]);
    fx.ax(ax).x.tick_labels.text = TickLabelText::Custom {
        labels: vec![Text::plain("first"), Text::plain(label)],
    };
    let scene = compile_figure(&fx.fig);
    assert!(
        off_page(&scene).contains(&(Some(ax), label.to_owned())),
        "{:?}",
        off_page(&scene)
    );
}

// Why: a centred title wider than its plot area but inside the page is drawn whole, so it must not be reported.
#[test]
fn a_title_wider_than_its_plot_but_inside_the_page_raises_no_warning() {
    let mut fx = Fx::new();
    fx.fig.layout = TileLayout::new(1, 3);
    let ax = fx.axes2d(0, 1);
    fx.line(ax, &[0.0, 1.0], &[0.0, 1.0], None, |_| {});
    fx.ax(ax).title = Some(Title::new(Text::plain(
        "A centred title rather wider than its own narrow plot area",
    )));
    let scene = compile_figure(&fx.fig);
    let plot = axes_hit(&scene, ax).plot_rect;
    assert!(
        text_bbox(
            &leaves(&scene),
            "A centred title rather wider than its own narrow plot area"
        )
        .unwrap()
        .width
            > plot.width
    );
    assert!(off_page(&scene).is_empty(), "{:?}", off_page(&scene));
}

// Why: a right-aligned title runs only to the left, so on the right-hand tile a title too long for the page leaves
// it at the left edge, and is reported there.
#[test]
fn a_right_aligned_title_beyond_the_left_edge_is_reported() {
    let mut fx = Fx::new();
    fx.fig.size = FigureSize {
        width_mm: 80.0,
        height_mm: 40.0,
    };
    fx.fig.layout = TileLayout::new(1, 2);
    let ax = fx.axes2d(0, 1);
    fx.line(ax, &[0.0, 1.0], &[0.0, 1.0], None, |_| {});
    fx.ax(ax).title = Some(Title::new(Text::plain(LONG)).with_align(TitleAlign::Right));
    let scene = compile_figure(&fx.fig);
    let title = text_bbox(&leaves(&scene), LONG).unwrap();
    assert!(title.x < 0.0, "the title runs off the left edge: {title:?}");
    assert_eq!(off_page(&scene), vec![(Some(ax), LONG.to_owned())]);
}

// Why: the warning must not cry wolf: an ordinary figure whose text fits reports nothing, or authors learn to ignore
// it.
#[test]
fn text_that_fits_the_page_raises_no_warning() {
    let (fx, _) = titled(TitleAlign::Left);
    let scene = compile_figure(&fx.fig);
    assert!(off_page(&scene).is_empty(), "{:?}", off_page(&scene));
}

// ---------------------------------------------------------------------------------------------------------------------
// The alignment of the figure title
// ---------------------------------------------------------------------------------------------------------------------

/// What the figure title of [`headed`] says.
const HEADING: &str = "Family of sections";

/// Compiles a figure of one axes whose figure title has the given alignment, and returns the scene with the axes.
fn headed(align: TitleAlign) -> (Scene, NodeId) {
    let mut fx = Fx::new();
    let ax = fx.axes2d(0, 0);
    fx.line(ax, &[0.0, 1.0], &[0.0, 1.0], None, |_| {});
    fx.fig.title = Some(Title::new(Text::plain(HEADING)).with_align(align));
    (compile_figure(&fx.fig), ax)
}

/// Returns the box of the figure title of [`headed`].
fn heading_box(scene: &Scene) -> ironlab_scene::display::Rect {
    text_bbox(&leaves(scene), HEADING).expect("the figure title is drawn")
}

// Why: every figure title drawn so far is centred on the page, so the alignment of a new title must draw it there,
// or every existing figure would move.
#[test]
fn a_centred_figure_title_is_centred_on_the_page() {
    let (scene, _) = headed(TitleAlign::Centre);
    let title = heading_box(&scene);
    assert_close(centre(title).x, scene.display_list.width_pt / 2.0, BEARING);
    assert_eq!(Title::new(HEADING).align, TitleAlign::Centre);
}

// Why: a report that sets its headings flush left needs the figure title to start at the left edge of the page's
// content and one set flush right needs it to end at the right edge; the title keeps the padding of the page, so
// it lies as far from the left edge when aligned left as from the right edge when aligned right, and never against
// the edge of the page itself.
#[test]
fn a_left_or_right_aligned_figure_title_keeps_the_padding_of_the_page() {
    let (centred, _) = headed(TitleAlign::Centre);
    let (left, _) = headed(TitleAlign::Left);
    let (right, _) = headed(TitleAlign::Right);
    let width = left.display_list.width_pt;
    let (c, l, r) = (
        heading_box(&centred),
        heading_box(&left),
        heading_box(&right),
    );
    assert!(l.x > BEARING, "the title keeps a padding: {l:?}");
    assert!(l.x < c.x && c.x < r.x, "{l:?}, {c:?}, {r:?}");
    assert_close(width - r.right(), l.x, BEARING);
    assert_close(l.width, c.width, 1e-9);
    assert_close(r.width, c.width, 1e-9);
}

// Why: the alignment moves the title along its line and nothing else: the room the title takes above the tiles is
// that of its line whatever its alignment, so the plot area must not move.
#[test]
fn the_alignment_of_the_figure_title_does_not_move_the_plot_area() {
    let (centred, ax) = headed(TitleAlign::Centre);
    let plot = axes_hit(&centred, ax).plot_rect;
    let top = heading_box(&centred).y;
    for align in [TitleAlign::Left, TitleAlign::Right] {
        let (scene, ax) = headed(align);
        assert_eq!(axes_hit(&scene, ax).plot_rect, plot, "{align:?}");
        assert_close(heading_box(&scene).y, top, 1e-9);
    }
}
