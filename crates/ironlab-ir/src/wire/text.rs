//! Wire types of `ironlab/ir/v0/text.proto`.

proto_file! {
    /// A piece of text, stored as its source so that renderers typeset it lazily.
    message Text {
        /// The source text. With the LaTeX interpreter, segments delimited by `$…$`
        /// are typeset as mathematics and the remainder as plain text.
        string content = 1;
        /// How the source text is interpreted; unspecified means LaTeX.
        enum Interpreter interpreter = 2;
    }

    /// A title of a figure, an axes, a panel or a colour scale.
    message Title {
        /// Whether the title is drawn; absent means visible.
        optional bool visible = 1;
        /// What the title says; it must be present.
        message Text text = 2;
        /// How the title is aligned with what it heads; unspecified means the alignment
        /// of a new title of the node: left for a panel and centre for every other node.
        enum TitleAlign align = 3;
    }

    /// How a title is aligned with what it heads.
    enum TitleAlign {
        /// The title is centred on what it heads.
        Centre = 1;
        /// The left edge of the title is on the left edge of what it heads.
        Left = 2;
        /// The right edge of the title is on the right edge of what it heads.
        Right = 3;
    }

    /// A label of an axis or an artist.
    message Label {
        /// Whether the label is drawn; absent means visible.
        optional bool visible = 1;
        /// What the label says; it must be present.
        message Text text = 2;
    }

    /// How the source of a text is interpreted.
    enum Interpreter {
        /// Mixed plain text and `$…$` LaTeX mathematics.
        Latex = 1;
        /// Plain text, rendered literally, including any dollar signs.
        None = 2;
    }
}
