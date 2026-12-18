//! Conversion of colour arguments into colour specifications, and how the setters of a part show and hide it.

use ironlab_ir::{Colour, ColourSpec, DashStyle, LineStyle};

/// A value that can be passed wherever a colour is set.
///
/// A [`Colour`] sets a fixed colour, and a [`ColourSpec`] is used as given, which allows
/// the automatic colour ([`ColourSpec::Auto`]) or a colour mapped through the colour scale
/// ([`ColourSpec::Colourmapped`]) to be chosen. `None` (an `Option<Colour>`) hides the part
/// whose colour is set, like MATLAB's `'none'`; the part keeps the rest of its style, and a
/// colour set later shows it again.
///
/// ```
/// use ironlab::prelude::*;
///
/// let x = [0.0, 1.0, 2.0];
/// let z = Matrix::from_fn(3, 3, |row, col| (row + col) as f64);
/// let mut fig = Figure::new();
/// let mut ax = fig.axes(0, 0);
/// ax.plot(x, x).colour(Colour::rgb(0.8, 0.1, 0.1));
/// ax.surf(x, x, &z).edge_colour(None).face_colour(ColourSpec::Colourmapped);
/// ```
pub trait IntoColourSpec {
    /// Converts the value into a colour specification, or `None` to hide the part.
    fn into_colour_spec(self) -> Option<ColourSpec>;
}

impl IntoColourSpec for ColourSpec {
    fn into_colour_spec(self) -> Option<ColourSpec> {
        Some(self)
    }
}

impl IntoColourSpec for Colour {
    fn into_colour_spec(self) -> Option<ColourSpec> {
        Some(ColourSpec::Rgba { colour: self })
    }
}

impl IntoColourSpec for Option<Colour> {
    fn into_colour_spec(self) -> Option<ColourSpec> {
        self.and_then(Colour::into_colour_spec)
    }
}

/// Sets the colour of a line or a fill and shows it, or hides it and keeps its colour when there is none.
pub(crate) fn paint(visible: &mut bool, part: &mut ColourSpec, colour: Option<ColourSpec>) {
    *visible = colour.is_some();
    if let Some(colour) = colour {
        *part = colour;
    }
}

/// Returns the width of the edges of the markers of a series whose line is `line`, in points: the width of the line
/// held between 0.5 and 1.5 points when the line is drawn, and 0.5 points otherwise.
pub(crate) fn marker_edge_width_pt(line: &LineStyle) -> f64 {
    if !line.visible {
        return 0.5;
    }
    let width_pt = if line.width_pt.is_finite() && line.width_pt >= 0.0 {
        line.width_pt
    } else {
        LineStyle::default().width_pt
    };
    width_pt.clamp(0.5, 1.5)
}

/// Sets the dash pattern of a line and shows it, or hides it and keeps its pattern when there is none.
pub(crate) fn set_dash(line: &mut LineStyle, dash: Option<DashStyle>) {
    line.visible = dash.is_some();
    if let Some(dash) = dash {
        line.dash = dash;
    }
}
