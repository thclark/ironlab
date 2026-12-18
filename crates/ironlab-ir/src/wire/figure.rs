//! Wire types of `ironlab/ir/v0/figure.proto`.

proto_file! {
    /// A figure: the root of the retained IR, holding data arrays, colour scales, axes,
    /// panels and axis links.
    message Figure {
        /// The version of the figure schema that the message conforms to, as
        /// `major.minor.patch`. This is field 1 in every version of the schema, so
        /// that a reader can check compatibility before decoding the other fields.
        string schema_version = 1;
        /// The node identifier of the figure, unique within the figure.
        optional uint64 id = 2;
        /// The number of the title that was a text of its own.
        reserved 3;
        /// The physical size of the figure.
        message FigureSize size = 4;
        /// The font set used for all text.
        enum FontSetId font_set = 5;
        /// The base font size in points; titles and tick labels are scaled from it.
        optional double font_size_pt = 6;
        /// The colour of the figure background.
        message Colour background = 7;
        /// The grid of cells in which axes and panels are placed.
        message TileLayout layout = 8;
        /// The data arrays of the figure, which artists refer to by node identifier.
        repeated message DataArray data = 9;
        /// The axes of the figure, in drawing order.
        repeated message Axes axes = 10;
        /// The groups of axes whose limits are linked along a dimension.
        repeated message AxisLink links = 11;
        /// A record of the software that produced the figure.
        message Provenance provenance = 12;
        /// Named values that describe the figure, used to sort, filter and search
        /// collections of figures, keyed by name and written in ascending order of the
        /// UTF-8 bytes of the name.
        map<string, message Parameter> parameters = 13;
        /// Free words that describe the figure, used to filter and group collections of
        /// figures, written in the order they were given. A tag is never empty, and no
        /// tag occurs twice in one figure.
        repeated string tags = 14;
        /// The panels of the figure, which occupy cells of the tile layout and are drawn
        /// after every axes.
        repeated message Panel panels = 15;
        /// The colour scales of the figure, which colour-mapped artists refer to by node
        /// identifier.
        repeated message ColourScale colour_scales = 16;
        /// How much heavier than designed the figure is drawn; unspecified means regular.
        enum Embolden embolden = 17;
        /// The title drawn above all axes; absent when there is no title.
        message Title title = 18;
    }

    /// The physical size of a figure.
    message FigureSize {
        /// The width in millimetres.
        optional double width_mm = 1;
        /// The height in millimetres.
        optional double height_mm = 2;
    }

    /// The identifier of a bundled font set.
    enum FontSetId {
        /// STIX Two Text for text and STIX Two Math for mathematics.
        StixTwo = 1;
    }

    /// How much heavier than designed a figure is drawn.
    enum Embolden {
        /// Drawn as designed.
        Regular = 1;
        /// Text drawn as heavy as STIX Two Text Medium, and lines and edges thickened in
        /// proportion.
        Medium = 2;
        /// Text drawn as heavy as STIX Two Text SemiBold, and lines and edges thickened in
        /// proportion.
        Semibold = 3;
    }

    /// A record of the software that produced a figure.
    message Provenance {
        /// The version of IronLAB that wrote the figure.
        string ironlab_version = 1;
        /// The name of the mathematics typesetter.
        string typesetter = 2;
        /// The names of the fonts used for text.
        repeated string fonts = 3;
        /// The version of the mathematics typesetter.
        string typesetter_version = 4;
    }

    /// A named value that describes a figure.
    message Parameter {
        /// The kind of value; it must be set.
        oneof kind: ParameterKind {
            /// A boolean.
            Bool(ParameterBool) bool_value = 1;
            /// A signed 64-bit integer.
            Integer(ParameterInteger) integer_value = 2;
            /// A double-precision floating-point number.
            Number(ParameterNumber) number_value = 3;
            /// A string of Unicode text.
            String(ParameterString) string_value = 4;
        }
    }

    /// A boolean parameter.
    message ParameterBool {
        /// The value; it must be present.
        optional bool value = 1;
    }

    /// A signed 64-bit integer parameter.
    message ParameterInteger {
        /// The value; it must be present.
        optional int64 value = 1;
    }

    /// A double-precision floating-point number parameter.
    message ParameterNumber {
        /// The value, which must be present and, in a valid figure, finite.
        optional double value = 1;
    }

    /// A string parameter.
    message ParameterString {
        /// The value, which may be empty.
        string value = 1;
    }
}
