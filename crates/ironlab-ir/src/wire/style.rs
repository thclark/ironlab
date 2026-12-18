//! Wire types of `ironlab/ir/v0/style.proto`.

proto_file! {
    /// An sRGB colour with straight (non-premultiplied) alpha, each component from 0
    /// to 1.
    message Colour {
        /// The red component.
        float r = 1;
        /// The green component.
        float g = 2;
        /// The blue component.
        float b = 3;
        /// The opacity, from 0 (transparent) to 1 (opaque).
        float a = 4;
    }

    /// How the colour of a line, fill or marker is chosen.
    message ColourSpec {
        /// The kind of colour; unset means the default of the context.
        oneof kind: ColourSpecKind {
            /// The renderer chooses the colour.
            Auto(ColourSpecAuto) automatic = 1;
            /// A fixed colour.
            Rgba(ColourSpecRgba) rgba = 2;
            /// The colour is mapped through the colour scale of the artist.
            Colourmapped(ColourSpecColourmapped) colourmapped = 4;
        }
        /// The number and name of the colour that drew nothing, which the `visible`
        /// property of each part replaced.
        reserved 3, none;
    }

    /// The renderer chooses the colour: for series the next colour of the axes colour
    /// order, and inside a marker of a series the colour of the series' line.
    message ColourSpecAuto {}

    /// A fixed colour.
    message ColourSpecRgba {
        /// The colour to use.
        message Colour colour = 1;
    }

    /// The colour is mapped from the data value through the colour scale that the
    /// artist names.
    message ColourSpecColourmapped {}

    /// A stroked line.
    message LineStyle {
        /// Whether the line is drawn; absent means the default of the context.
        optional bool visible = 4;
        /// The colour of the line.
        message ColourSpec colour = 1;
        /// The width of the line in points.
        optional double width_pt = 2;
        /// The dash pattern of the line.
        enum DashStyle dash = 3;
        /// The opacity of the line, from 0 to 1; absent means the default of the context.
        optional double opacity = 5;
    }

    /// A filled area.
    message FillStyle {
        /// Whether the fill is drawn; absent means the default of the context.
        optional bool visible = 1;
        /// The colour of the fill.
        message ColourSpec colour = 2;
        /// The opacity of the fill, from 0 to 1; absent means the default of the context.
        optional double opacity = 3;
    }

    /// The frame of an axes or a legend.
    message Frame {
        /// Whether the frame is drawn; absent means visible.
        optional bool visible = 1;
    }

    /// The dash pattern of a stroked line.
    enum DashStyle {
        /// A continuous line.
        Solid = 1;
        /// A line of dashes.
        Dashed = 2;
        /// A line of dots.
        Dotted = 3;
        /// A line of alternating dashes and dots.
        DashDot = 4;
        /// The number and name of the dash pattern that drew no line, which the
        /// `visible` property of a line replaced.
        reserved 5, None;
        /// A line of dashes, each followed by two dots.
        DashDotDot = 6;
        /// A line of long dashes.
        LongDash = 7;
    }

    /// The markers drawn at data points.
    message MarkerStyle {
        /// Whether the markers are drawn; absent means the default of the context.
        optional bool visible = 5;
        /// The shape of the markers.
        enum MarkerShape shape = 1;
        /// The size of the markers in points, measured as the width of a marker.
        optional double size_pt = 2;
        /// The numbers of the colours of the interior and the outline, which the face
        /// and the edge replaced.
        reserved 3, 4;
        /// The interior of the markers.
        message FillStyle face = 6;
        /// The outline of the markers.
        message LineStyle edge = 7;
    }

    /// The shape of a marker.
    enum MarkerShape {
        /// The number and name of the shape that drew no marker, which the `visible`
        /// property of the markers replaced.
        reserved 1, None;
        /// A circle.
        Circle = 2;
        /// An axis-aligned square.
        Square = 3;
        /// A square rotated by 45 degrees.
        Diamond = 4;
        /// A triangle pointing upwards.
        TriangleUp = 5;
        /// A triangle pointing downwards.
        TriangleDown = 6;
        /// A plus sign.
        Plus = 7;
        /// A diagonal cross.
        Cross = 8;
        /// A small filled dot.
        Point = 9;
        /// A vertical tick.
        VLine = 10;
        /// A horizontal tick.
        HLine = 11;
    }
}
