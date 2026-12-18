//! Panels: preparing, measuring and drawing the content of every panel of the figure.
//!
//! Everything a panel shares with every other panel, whatever it holds, is written once: `layout` fits the fitted
//! rows and columns to the panels in them and places each panel in its cells, inset by the aligned margins of the plot
//! areas beside it, and this module prepares the content of each panel, records the area of each panel in the hit map
//! and places a block of content within the area by the panel's alignment. A kind of content supplies only its size
//! along a track ([`Content::size`]) and its drawing ([`Content::draw`]), each one arm of a match, together with the
//! arm of [`prepare`] that measures it before the layout, and, where it needs one, the margin above its area that its
//! heading takes ([`Content::top_margin`]). The title of a panel heads its content whatever the content is, so it is
//! measured here, once, and each kind of content places it above what it draws.

use ironlab_ir::{Legend, NodeId, Panel, PanelContent, PanelLocation, Title, TitleAlign};

use crate::display::{Item, Rect};
use crate::hit::{HitMap, PanelHit};

use super::Ctx;
use super::colourbar::{self, Colourbar};
use super::layout::{self, Along, Fits};
use super::legend::{self, Candidate, PanelListing};
use super::style::ColourScales;
use super::text::{TextBlock, measure};

/// The content of a panel with the panel's title, measured at the base font size, as a scale's title is.
pub(super) struct Prepared<'a> {
    heading: Option<TextBlock>,
    content: Content<'a>,
}

/// The content of a panel, prepared and measured before the layout because a fitted row or column takes its size
/// from it.
pub(super) enum Content<'a> {
    /// A legend, with its entries chosen and measured.
    Legend(PanelListing<'a>),
    /// A colourbar, with its scale resolved, or `None` when it names no colour scale of the figure, which leaves the
    /// panel empty.
    Colourbar(Option<Colourbar<'a>>),
    /// Nothing, which is the content of a hidden panel: it has no size, needs no margin and draws nothing, and
    /// preparing it measures nothing, so that it warns of nothing.
    Hidden,
}

/// Prepares the content of every panel of the figure, in the order the figure lists them.
///
/// `candidates` holds the legend candidates of every axes of the figure, in the order the figure lists them. When
/// two panels share an identifier, only the first is named by the axes that name that identifier; the later ones are
/// prepared as if no axes named them. A hidden panel is prepared as [`Content::Hidden`] without a heading, and still
/// counts as the first panel of its identifier.
pub(super) fn prepare<'a, 's>(
    ctx: &mut Ctx<'a>,
    candidates: &'s [Vec<Candidate<'a>>],
    scales: &'s ColourScales<'a>,
) -> Vec<Prepared<'s>> {
    let figure = ctx.figure;
    // Why: a panel gathers what the axes naming it contribute in the reading order of their cells, by the row and
    // then the column of their top-left tiles, so that the order follows the page rather than the order of the axes
    // in the figure, which breaks ties.
    let mut order: Vec<usize> = (0..figure.axes.len()).collect();
    order.sort_by_key(|&i| {
        let (row, col, _, _) = layout::clamp_cell(&figure.layout, figure.axes[i].cell);
        (row, col)
    });
    let mut seen: Vec<NodeId> = Vec::new();
    figure
        .panels
        .iter()
        .map(|panel| {
            let first = !seen.contains(&panel.id);
            seen.push(panel.id);
            if !panel.visible {
                return Prepared {
                    heading: None,
                    content: Content::Hidden,
                };
            }
            let naming = order
                .iter()
                .copied()
                .filter(|&i| first && figure.axes[i].legend == Some(Legend::Panel(panel.id)));
            let content = match &panel.content {
                PanelContent::Legend(content) => {
                    let gathered: Vec<&Candidate> = naming.flat_map(|i| &candidates[i]).collect();
                    Content::Legend(PanelListing::new(
                        ctx, panel.id, content, &gathered, candidates, scales,
                    ))
                }
                PanelContent::Colourbar(content) => {
                    Content::Colourbar(colourbar::prepare_panel(ctx, panel, content, scales))
                }
            };
            let fs = ctx.font_size;
            let heading = panel
                .title
                .as_ref()
                .and_then(Title::shown_text)
                .map(|title| measure(ctx, title, fs, panel.id));
            Prepared { heading, content }
        })
        .collect()
}

/// Returns how the content of a panel and its heading are aligned with each other: as the visible title of the panel
/// says, and as a new title of a panel is when it has none.
pub(super) fn heading_align(panel: &Panel) -> TitleAlign {
    panel
        .title
        .as_ref()
        .filter(|title| title.visible)
        .map_or(Panel::TITLE_ALIGN, |title| title.align)
}

impl Prepared<'_> {
    /// Returns the height (along [`Along::Rows`]) or width (along [`Along::Cols`]) of the area that the content and
    /// the panel's title need when the other dimension of the area is `cross` (see [`Content::size`]).
    pub(super) fn size(&self, ctx: &Ctx, along: Along, cross: f64) -> f64 {
        self.content.size(ctx, along, cross, self.heading.as_ref())
    }

    /// Returns the margin the content and the panel's title need above the area of the panel (see
    /// [`Content::top_margin`]).
    pub(super) fn top_margin(&self, ctx: &Ctx) -> f64 {
        self.content.top_margin(ctx, self.heading.as_ref())
    }
}

impl Content<'_> {
    /// Returns the height (along [`Along::Rows`]) or width (along [`Along::Cols`]) of the area that the content,
    /// headed by the panel's title `heading`, needs when the other dimension of the area is `cross`, which is infinite
    /// when that dimension is fitted too.
    fn size(&self, ctx: &Ctx, along: Along, cross: f64, heading: Option<&TextBlock>) -> f64 {
        match self {
            Content::Legend(legend) => legend.size(ctx.font_size, along, cross, heading),
            Content::Colourbar(bar) => bar
                .as_ref()
                .map_or(0.0, |b| b.size(ctx, along, cross, heading)),
            Content::Hidden => 0.0,
        }
    }

    /// Returns the margin the content needs above the area of its panel, which widens the top margin of the first row
    /// the panel spans: the headings of a colourbar that stands along its rows (the scale's title placed above it and
    /// the panel's title `heading`), and nothing for any other content, whose heading lies inside its area.
    fn top_margin(&self, ctx: &Ctx, heading: Option<&TextBlock>) -> f64 {
        match self {
            Content::Colourbar(Some(bar)) => bar.top_margin(ctx, heading),
            Content::Legend(_) | Content::Colourbar(None) | Content::Hidden => 0.0,
        }
    }

    /// Draws the content of `panel` in its `area`. `fitted_rows` says whether the panel lies in fitted rows alone, so
    /// that the height of its area follows its content rather than the other way round. `plots` holds the drawn plot
    /// box of each axes, in the order the figure lists them, to which a colourbar fits its length.
    #[allow(clippy::too_many_arguments)]
    fn draw(
        &self,
        ctx: &mut Ctx,
        panel: &Panel,
        heading: Option<&TextBlock>,
        area: Rect,
        plots: &[Rect],
        fitted_rows: bool,
        out: &mut Vec<Item>,
        hits: &mut HitMap,
    ) {
        match self {
            Content::Legend(content) => {
                let fill = if fitted_rows {
                    legend::Fill::Width
                } else {
                    legend::Fill::Height
                };
                legend::draw_panel(ctx, panel, content, heading, area, fill, out, hits);
            }
            Content::Colourbar(bar) => {
                if let Some(bar) = bar {
                    let area = fit_to_plots(ctx, panel, area, plots, bar.vertical());
                    bar.draw_panel(ctx, panel, heading, area, out, hits);
                }
            }
            Content::Hidden => {}
        }
    }
}

/// Draws every visible panel of the figure in its area, after every axes, and records the area of each in the hit
/// map. A hidden panel draws nothing and is not recorded, so that it cannot be hit.
///
/// `areas` and `contents` hold the area and the prepared content of each panel, in the order the figure lists them, and
/// `plots` the drawn plot box of each axes, in the order the figure lists them.
pub(super) fn draw(
    ctx: &mut Ctx,
    fits: &Fits,
    areas: Vec<Rect>,
    plots: &[Rect],
    contents: &[Prepared],
    out: &mut Vec<Item>,
    hits: &mut HitMap,
) {
    let figure = ctx.figure;
    for ((panel, area), content) in figure.panels.iter().zip(areas).zip(contents) {
        if !panel.visible {
            continue;
        }
        hits.panels.push(PanelHit {
            id: panel.id,
            rect: area,
        });
        let fitted_rows = layout::in_fitted_rows(fits, &figure.layout, panel.cell);
        let heading = content.heading.as_ref();
        content
            .content
            .draw(ctx, panel, heading, area, plots, fitted_rows, out, hits);
    }
}

/// Returns the area in which a panel colourbar is drawn: `area` along its width, and along its length the span from
/// the near edge of the first drawn plot box to the far edge of the last, among the axes in the rows (when `vertical`)
/// or the columns it spans. A fixed aspect can shrink a plot box within its plot area, and the bar then still matches
/// the boxes beside it. Only the part of each plot box within `area` counts, so that an axes spanning more rows or
/// columns than the panel never stretches the bar over a neighbouring panel. When the spanned rows or columns hold no
/// axes, or none of their plot boxes overlaps `area`, the area is returned as it is.
fn fit_to_plots(ctx: &Ctx, panel: &Panel, area: Rect, plots: &[Rect], vertical: bool) -> Rect {
    let figure = ctx.figure;
    let (r, c, re, ce) = layout::clamp_cell(&figure.layout, panel.cell);
    let (first, end) = if vertical { (r, re) } else { (c, ce) };
    let spanned = figure.axes.iter().zip(plots).filter_map(|(axes, plot)| {
        let (ar, ac, are, ace) = layout::clamp_cell(&figure.layout, axes.cell);
        let (a, ae) = if vertical { (ar, are) } else { (ac, ace) };
        (a < end && first < ae).then_some(*plot)
    });
    let (start, stop) = if vertical {
        (area.y, area.bottom())
    } else {
        (area.x, area.right())
    };
    let span = spanned.fold(None, |span: Option<(f64, f64)>, plot| {
        let (lo, hi) = if vertical {
            (plot.y, plot.bottom())
        } else {
            (plot.x, plot.right())
        };
        let (lo, hi) = (lo.max(start), hi.min(stop));
        if hi <= lo {
            return span;
        }
        Some(span.map_or((lo, hi), |(a, b)| (a.min(lo), b.max(hi))))
    });
    match span {
        Some((lo, hi)) if vertical => Rect::new(area.x, lo, area.width, hi - lo),
        Some((lo, hi)) => Rect::new(lo, area.y, hi - lo, area.height),
        None => area,
    }
}

/// Returns the rectangle of a block of content of the given width and height, placed in `area` at `align` and kept
/// `inset` from the edges of the area at which it is placed.
pub(super) fn place(area: Rect, width: f64, height: f64, align: PanelLocation, inset: f64) -> Rect {
    let left = area.x + inset;
    let right = area.right() - inset - width;
    let top = area.y + inset;
    let bottom = area.bottom() - inset - height;
    let cx = area.x + (area.width - width) / 2.0;
    let cy = area.y + (area.height - height) / 2.0;
    let (x, y) = match align {
        PanelLocation::NorthEast => (right, top),
        PanelLocation::NorthWest => (left, top),
        PanelLocation::SouthEast => (right, bottom),
        PanelLocation::SouthWest => (left, bottom),
        PanelLocation::North => (cx, top),
        PanelLocation::South => (cx, bottom),
        PanelLocation::East => (right, cy),
        PanelLocation::West => (left, cy),
        PanelLocation::Centre => (cx, cy),
    };
    Rect::new(x, y, width, height)
}
