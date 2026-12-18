//! Ticks and the measured text of axes decorations: tick labels, common exponents, axis labels and titles.

use ironlab_ir::{
    AngleUnits, Axes, Axis, NodeId, Projection, TickLabelText, Ticks, Title, TitleAlign,
};

use crate::maths::ticks;

use super::Ctx;
use super::limits::{Range, axes_axis, is_3d, is_polar, x_length_estimate};
use super::text::{self, TextBlock, measure_str};
use crate::display::Rect;

/// Tick labels are this fraction of the base font size.
pub(super) const TICK_SCALE: f64 = 0.9;
/// The largest number of ticks a regular step may place on one axis; a finer step falls back to automatic ticks.
const MAX_STEPPED_TICKS: usize = 500;
/// The fewest labelled ticks that automatic ticks give the x axis of a 2D axes whose limits hold them at a round step.
/// Two are the fewest from which a value can be read, and the labels of an x axis must also fit along it. A colourbar
/// takes as few, for the same reason.
pub(super) const MIN_X_TICKS: usize = 2;
/// The fewest labelled ticks that automatic ticks give any other axis whose limits hold them at a round step.
const MIN_TICKS: usize = 3;
/// How many more intervals than its target an axis may be given to reach its fewest ticks.
const MAX_EXTRA_INTERVALS: usize = 20;
/// Axes titles are this multiple of the base font size.
pub(super) const TITLE_SCALE: f64 = 1.1;

/// The ticks of one axis with their measured labels.
pub(crate) struct AxisTicks {
    /// Major tick positions inside the limits, in data units.
    pub major: Vec<f64>,
    /// Minor tick positions inside the limits, in data units (drawn on log axes only).
    pub minor: Vec<f64>,
    /// One label per major tick.
    pub labels: Vec<TextBlock>,
    /// The common exponent label `×10^k`, when the labels show mantissas.
    pub exponent: Option<TextBlock>,
}

impl AxisTicks {
    /// The widest label, in points.
    pub fn max_width(&self) -> f64 {
        self.labels.iter().map(TextBlock::width).fold(0.0, f64::max)
    }

    /// The largest extent of any label above its baseline.
    pub fn max_height(&self) -> f64 {
        self.labels
            .iter()
            .map(TextBlock::height)
            .fold(0.0, f64::max)
    }

    /// The largest extent of any label below its baseline.
    pub fn max_depth(&self) -> f64 {
        self.labels.iter().map(TextBlock::depth).fold(0.0, f64::max)
    }
}

/// The measured decorations of one axes.
pub(crate) struct Decor {
    /// Ticks of the x, y and z axes; the z ticks of a 2D axes are empty.
    pub ticks: [AxisTicks; 3],
    /// Labels of the x, y and z axes.
    pub labels: [Option<TextBlock>; 3],
    /// The title, when the axes has one that is visible.
    pub title: Option<TextBlock>,
    /// How the title is aligned with the plot area.
    pub title_align: TitleAlign,
    /// The angle of the tick labels of the x and y axes of a 2D axes, in degrees anticlockwise from horizontal and
    /// normalised by [`normalised_angle`]; 0 for level labels, and always 0 for a 3D axes, which ignores the angle.
    pub angles: [f64; 2],
}

/// Returns an angle in degrees reduced to the interval (−180, 180], with −0 and any angle that is not finite (which
/// validation reports) taken as 0, so that angles differing by whole turns turn labels alike and the sign of an angle
/// can be tested safely.
pub(super) fn normalised_angle(degrees: f64) -> f64 {
    if !degrees.is_finite() {
        return 0.0;
    }
    let turned = degrees.rem_euclid(360.0);
    let angle = if turned > 180.0 {
        turned - 360.0
    } else {
        turned
    };
    if angle == 0.0 { 0.0 } else { angle }
}

/// Computes the ticks of every axis of an axes and measures all of its decoration text.
pub(super) fn measure(
    ctx: &mut Ctx,
    axes: &Axes,
    ranges: &[Range; 3],
    targets: &[usize; 3],
) -> Decor {
    let fs = ctx.font_size;
    let dims = if is_3d(axes) { 3 } else { 2 };
    let ticks = std::array::from_fn(|dim| {
        if dim < dims {
            let axis = axes_axis(axes, dim);
            let fewest = if dims == 2 && dim == 0 {
                MIN_X_TICKS
            } else {
                MIN_TICKS
            };
            let name = ["x", "y", "z"][dim];
            let angle = |sweep: Sweep, units: AngleUnits| (sweep, units);
            let angular = match (axes.projection, dim) {
                (Projection::Polar { polar } | Projection::Cylindrical { polar, .. }, 0) => {
                    Some(angle(Sweep::Turn, polar.angle_units))
                }
                (Projection::Spherical { spherical, .. }, 0) => {
                    Some(angle(Sweep::Turn, spherical.angle_units))
                }
                (Projection::Spherical { spherical, .. }, 1) => {
                    Some(angle(Sweep::HalfTurn, spherical.angle_units))
                }
                _ => None,
            };
            let mut ticks = match angular {
                Some((sweep, units)) => {
                    angular_ticks(ctx, axes.id, axis, ranges[dim], targets[dim], units, sweep)
                }
                None => axis_ticks(ctx, axes.id, axis, name, ranges[dim], targets[dim], fewest),
            };
            // A hidden axis keeps its ticks, which place its grid lines, but draws no tick labels or exponent, so
            // that no space is reserved for them.
            if !axis.visible {
                ticks.labels.clear();
                ticks.exponent = None;
            }
            ticks
        } else {
            AxisTicks {
                major: Vec::new(),
                minor: Vec::new(),
                labels: Vec::new(),
                exponent: None,
            }
        }
    });
    let labels = std::array::from_fn(|dim| {
        let axis = axes_axis(axes, dim);
        let label = axis.label.as_ref()?.shown_text().filter(|_| axis.visible)?;
        (dim < dims).then(|| text::measure(ctx, label, fs, axes.id))
    });
    let angles = std::array::from_fn(|dim| {
        // The angular labels of a polar axes are placed about the rim, level, whatever their angle.
        if dims == 2 && !(dim == 0 && is_polar(axes)) {
            normalised_angle(axes_axis(axes, dim).tick_labels.angle_deg)
        } else {
            0.0
        }
    });
    let title = axes
        .title
        .as_ref()
        .and_then(Title::shown_text)
        .map(|t| text::measure(ctx, t, TITLE_SCALE * fs, axes.id));
    Decor {
        ticks,
        labels,
        title,
        title_align: axes
            .title
            .as_ref()
            .map(|title| title.align)
            .unwrap_or_default(),
        angles,
    }
}

/// The smallest clear gap between neighbouring x tick labels of a 2D axes, in font sizes.
const X_LABEL_GAP: f64 = 1.5;

/// Returns the x tick target of a 2D axes reduced, when necessary, so that its tick labels fit along the axis.
///
/// The labels fit when the distance between neighbouring major ticks along the estimated axis length is at least the
/// widest label plus [`X_LABEL_GAP`] font sizes. When they do not fit, the target becomes the number of such
/// distances that the axis length holds, and always decreases, so that repeatedly fitting and recomputing the limits
/// terminates. A logarithmic x axis, a 3D axes, an x axis whose ticks are not automatic or whose labels are hidden,
/// and a target of two are returned unchanged.
pub(super) fn fit_x_target(
    ctx: &mut Ctx,
    axes: &Axes,
    range: Range,
    target: usize,
    outer: Rect,
) -> usize {
    let automatic = axes.x.ticks == Ticks::Auto && axes.x.tick_labels.visible && axes.x.visible;
    if is_3d(axes) || is_polar(axes) || range.log || target <= 2 || !automatic {
        return target;
    }
    let ticks = axis_ticks(ctx, axes.id, &axes.x, "x", range, target, MIN_X_TICKS);
    let [a, b, ..] = ticks.major[..] else {
        return target;
    };
    let length = x_length_estimate(outer);
    let spacing = length * (b - a) / (range.max - range.min);
    let needed = along_axis_need(&ticks, normalised_angle(axes.x.tick_labels.angle_deg))
        + X_LABEL_GAP * ctx.font_size;
    if !(spacing.is_finite() && needed.is_finite()) || spacing >= needed {
        return target;
    }
    let fit = (length / needed).floor();
    let fit = if fit.is_finite() && fit >= 2.0 {
        fit as usize
    } else {
        2
    };
    fit.min(target - 1).max(2)
}

/// Returns the distance along an x axis that neighbouring tick labels turned `angle` degrees need between their ticks,
/// before the clear gap is added.
///
/// Level labels need their width. Turned labels are parallel strips as thick as the text, which clear each other
/// when their distance across the strips, the tick spacing times the sine of the angle, exceeds the thickness, or
/// when their distance along the strips, the spacing times the cosine, exceeds the length; the smaller of the two
/// spacings suffices.
fn along_axis_need(ticks: &AxisTicks, angle: f64) -> f64 {
    let width = ticks.max_width();
    if angle == 0.0 {
        return width;
    }
    let thickness = ticks.max_height() + ticks.max_depth();
    let (s, c) = angle.to_radians().sin_cos();
    (thickness / s.abs()).min(width / c.abs())
}

/// Computes the ticks of one axis and typesets their labels.
///
/// The ticks are those the axis asks for: automatic ticks, every multiple of a regular step from its origin, or the
/// explicit values, each kept only where it lies within the limits. Automatic ticks on a linear axis are given more
/// intervals than `target` when that is what it takes for at least `fewest` of them to lie within the limits, which
/// matters only for manual limits narrower than the round step the target gives. A regular step that would place more
/// than [`MAX_STEPPED_TICKS`] ticks falls back to automatic ticks with a warning naming `owner`, which calls the axis
/// `name`. A colourbar draws its ticks through an axis built from its scale, so that its ticks and an axis's agree.
///
/// The labels are what the axis asks for: none when they are hidden, the explicit texts beside the values they name,
/// or the formatted values. Explicit texts that do not name explicit values one by one, which validation reports, are
/// replaced by the formatted values, so that the figure is still drawn.
pub(super) fn axis_ticks(
    ctx: &mut Ctx,
    owner: NodeId,
    axis: &Axis,
    name: &str,
    range: Range,
    target: usize,
    fewest: usize,
) -> AxisTicks {
    let size = TICK_SCALE * ctx.font_size;
    let inside = |v: &f64| {
        let tol = 1e-9 * (range.max - range.min).abs();
        v.is_finite() && *v >= range.min - tol && *v <= range.max + tol && (!range.log || *v > 0.0)
    };
    let explicit = match &axis.ticks {
        Ticks::Auto => None,
        Ticks::Step { step, origin } => {
            match ticks::stepped_ticks(range.min, range.max, *step, *origin, MAX_STEPPED_TICKS) {
                Some(values) => Some(values.into_iter().map(|v| (v, None)).collect::<Vec<_>>()),
                None => {
                    ctx.warn(
                        Some(owner),
                        format!(
                            "The {name} tick step {step} from {origin} is too fine for the limits [{}, {}] or \
                             cannot be placed, so automatic ticks are used.",
                            range.min,
                            range.max
                        ),
                    );
                    None
                }
            }
        }
        Ticks::Values(values) => {
            let texts = match &axis.tick_labels.text {
                TickLabelText::Custom { labels } if labels.len() == values.len() => Some(labels),
                TickLabelText::Custom { .. } | TickLabelText::Auto => None,
            };
            Some(
                values
                    .iter()
                    .enumerate()
                    .map(|(k, v)| (*v, texts.map(|t| &t[k])))
                    .collect(),
            )
        }
    };
    let hidden = !axis.tick_labels.visible;
    let Some(explicit) = explicit else {
        let mut auto = automatic_ticks(ctx, owner, range, target, fewest);
        if hidden {
            auto.labels.clear();
            auto.exponent = None;
        }
        return auto;
    };
    let (major, texts): (Vec<f64>, Vec<_>) =
        explicit.into_iter().filter(|(v, _)| inside(v)).unzip();
    if hidden {
        return AxisTicks {
            major,
            minor: Vec::new(),
            labels: Vec::new(),
            exponent: None,
        };
    }
    if let Some(texts) = texts.iter().copied().collect::<Option<Vec<_>>>() {
        let labels = texts
            .into_iter()
            .map(|t| text::measure(ctx, t, size, owner))
            .collect();
        return AxisTicks {
            major,
            minor: Vec::new(),
            labels,
            exponent: None,
        };
    }
    if range.log {
        let labels = major
            .iter()
            .map(|v| {
                let label = ticks::format_log(*v);
                let math = label.starts_with('$');
                measure_str(ctx, &label, math, size, owner)
            })
            .collect();
        return AxisTicks {
            major,
            minor: Vec::new(),
            labels,
            exponent: None,
        };
    }
    let k = ticks::common_exponent(&major);
    let factor = 10f64.powi(k);
    let scaled: Vec<f64> = major.iter().map(|v| v / factor).collect();
    let decimals = ticks::decimals_for(&scaled);
    let labels = scaled
        .iter()
        .map(|v| measure_str(ctx, &ticks::format_fixed(*v, decimals), false, size, owner))
        .collect();
    let exponent =
        (k != 0).then(|| measure_str(ctx, &format!("$\\times 10^{{{k}}}$"), true, size, owner));
    AxisTicks {
        major,
        minor: Vec::new(),
        labels,
        exponent,
    }
}

/// The whole range of an angle: a full turn for an angle about an axis, half a turn for the polar angle of spherical
/// axes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Sweep {
    /// A periodic angle, whose whole range is a turn and whose ends coincide.
    Turn,
    /// The polar angle of spherical axes, whose whole range is half a turn from pole to pole.
    HalfTurn,
}

/// Computes the ticks of an axis that carries an angle and typesets their labels.
///
/// Automatic ticks of a whole range in degrees or radians are its equal divisions: eighths of a full turn, and sixths
/// of the half turn of a polar angle (every 30°); every other angular axis takes the ticks [`axis_ticks`] gives a
/// linear axis. When the limits span a full turn, a tick at the upper limit is dropped, because it lies on the tick at
/// the lower limit. Formatted labels are written in the units of the angle: a number of degrees with a degree sign, a
/// number of radians as a multiple of π, and any other unit as a plain number; explicit texts are kept.
pub(super) fn angular_ticks(
    ctx: &mut Ctx,
    owner: NodeId,
    axis: &Axis,
    range: Range,
    target: usize,
    units: AngleUnits,
    sweep: Sweep,
) -> AxisTicks {
    let size = TICK_SCALE * ctx.font_size;
    let turn = units.turn();
    let (whole, divisions) = match sweep {
        Sweep::Turn => (turn, 8.0),
        Sweep::HalfTurn => (turn / 2.0, 6.0),
    };
    let span = range.max - range.min;
    let full_range = turn.is_finite() && turn > 0.0 && (span - whole).abs() <= 1e-9 * turn;
    let full = full_range && sweep == Sweep::Turn;
    let eighths = full_range
        && axis.ticks == Ticks::Auto
        && matches!(units, AngleUnits::Degrees | AngleUnits::Radians);
    let mut ticks = if eighths {
        let step = whole / divisions;
        let first = (range.min / step).ceil() as i64;
        let major: Vec<f64> = (first..first + divisions as i64 + 1)
            .map(|k| k as f64 * step)
            .filter(|v| *v <= range.max + 1e-9 * turn)
            .collect();
        AxisTicks {
            major,
            minor: Vec::new(),
            labels: Vec::new(),
            exponent: None,
        }
    } else {
        axis_ticks(ctx, owner, axis, "x", range, target, MIN_TICKS)
    };
    let numbered = axis.tick_labels.visible && axis.tick_labels.text == TickLabelText::Auto;
    if full {
        let keep: Vec<bool> = ticks
            .major
            .iter()
            .map(|v| (v - range.max).abs() > 1e-9 * turn)
            .collect();
        let labelled = ticks.labels.len() == ticks.major.len();
        let mut k = 0;
        ticks.major.retain(|_| {
            k += 1;
            keep[k - 1]
        });
        if labelled {
            let mut k = 0;
            ticks.labels.retain(|_| {
                k += 1;
                keep[k - 1]
            });
        }
    }
    let relabel =
        numbered && (eighths || matches!(units, AngleUnits::Degrees | AngleUnits::Radians));
    if relabel {
        let step = ticks
            .major
            .windows(2)
            .map(|pair| (pair[1] - pair[0]).abs())
            .fold(f64::INFINITY, f64::min);
        let step = if step.is_finite() && step > 0.0 {
            step
        } else {
            1.0
        };
        ticks.labels = ticks
            .major
            .iter()
            .map(|&v| {
                let label = match units {
                    AngleUnits::Radians => {
                        pi_label(v).unwrap_or_else(|| ticks::format_linear(v, step))
                    }
                    _ => format!("{}°", ticks::format_linear(v, step)),
                };
                measure_str(ctx, &label, false, size, owner)
            })
            .collect();
        ticks.exponent = None;
    }
    ticks
}

/// Returns an angle in radians written as a multiple of π with a small denominator (`0`, `π/4`, `3π/4`, `π`,
/// `−π/2`), or `None` when it is no such multiple.
fn pi_label(value: f64) -> Option<String> {
    let q = value / std::f64::consts::PI;
    for den in [1i64, 2, 3, 4, 6, 8, 12] {
        let num = (q * den as f64).round();
        if (q * den as f64 - num).abs() > 1e-9 {
            continue;
        }
        let num = num as i64;
        if num == 0 {
            return Some("0".to_owned());
        }
        let sign = if num < 0 { "\u{2212}" } else { "" };
        let n = num.abs();
        let numerator = if n == 1 {
            "π".to_owned()
        } else {
            format!("{n}π")
        };
        return Some(if den == 1 {
            format!("{sign}{numerator}")
        } else {
            format!("{sign}{numerator}/{den}")
        });
    }
    None
}

/// Computes automatic ticks for one axis and typesets their labels, giving a linear axis more intervals than `target`
/// where that is needed for at least `fewest` ticks to lie within its limits.
fn automatic_ticks(
    ctx: &mut Ctx,
    owner: NodeId,
    range: Range,
    target: usize,
    fewest: usize,
) -> AxisTicks {
    let size = TICK_SCALE * ctx.font_size;
    let inside = |v: &f64| {
        let tol = 1e-9 * (range.max - range.min).abs();
        v.is_finite() && *v >= range.min - tol && *v <= range.max + tol
    };
    if range.log {
        let t = ticks::log_ticks(range.min, range.max, target);
        let major: Vec<f64> = t.major.into_iter().filter(inside).collect();
        let labels = major
            .iter()
            .map(|v| {
                let label = ticks::format_log(*v);
                let math = label.starts_with('$');
                measure_str(ctx, &label, math, size, owner)
            })
            .collect();
        return AxisTicks {
            major,
            minor: t.minor.into_iter().filter(inside).collect(),
            labels,
            exponent: None,
        };
    }
    let linear = |target: usize| {
        let t = ticks::linear_ticks(range.min, range.max, target);
        let major: Vec<f64> = t.major.iter().copied().filter(inside).collect();
        (t, major)
    };
    let (mut t, mut major) = linear(target);
    // Each added interval can only make the step finer, and a step of a fifth of the span places at least four ticks,
    // so a few more intervals suffice; the bound only guarantees that the search ends.
    for more in target + 1..=target + MAX_EXTRA_INTERVALS {
        if major.len() >= fewest {
            break;
        }
        (t, major) = linear(more);
    }
    let k = ticks::common_exponent(&major);
    let factor = 10f64.powi(k);
    let labels = major
        .iter()
        .map(|v| {
            let label = ticks::format_linear(v / factor, t.step / factor);
            measure_str(ctx, &label, false, size, owner)
        })
        .collect();
    let exponent =
        (k != 0).then(|| measure_str(ctx, &format!("$\\times 10^{{{k}}}$"), true, size, owner));
    AxisTicks {
        major,
        minor: Vec::new(),
        labels,
        exponent,
    }
}
