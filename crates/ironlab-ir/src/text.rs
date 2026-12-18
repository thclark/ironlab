//! Text stored as source, and the titles and labels that draw it.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::style::{is_shown, shown};

/// A piece of text, stored as its source so that renderers typeset it lazily.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Text {
    /// The source text. With the LaTeX interpreter, segments delimited by `$…$`
    /// are typeset as mathematics and the remainder as plain text.
    pub content: String,
    /// How the source text is interpreted.
    pub interpreter: Interpreter,
}

/// How the source of a [`Text`] is interpreted.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Interpreter {
    /// Mixed plain text and `$…$` LaTeX mathematics.
    #[default]
    Latex,
    /// Plain text, rendered literally, including any dollar signs.
    None,
}

impl Text {
    /// Creates text with the default (LaTeX) interpreter.
    pub fn new(content: impl Into<String>) -> Self {
        Self {
            content: content.into(),
            interpreter: Interpreter::Latex,
        }
    }

    /// Creates text that is rendered literally, without interpreting mathematics.
    pub fn plain(content: impl Into<String>) -> Self {
        Self {
            content: content.into(),
            interpreter: Interpreter::None,
        }
    }
}

impl From<&str> for Text {
    fn from(content: &str) -> Self {
        Self::new(content)
    }
}

impl From<String> for Text {
    fn from(content: String) -> Self {
        Self::new(content)
    }
}

/// A title: the heading drawn above a figure, an axes or the content of a panel, or with
/// a colour scale beside every colourbar that shows it.
///
/// A node holds its title as an optional value. `None` means that the node has no title;
/// a hidden title exists, keeps its text and its alignment, draws nothing and reserves no
/// space, so the node is laid out exactly as it is without a title.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Title {
    /// Whether the title is drawn.
    ///
    /// The property is omitted from JSON when it is true, and is true when JSON omits it.
    #[serde(default = "shown", skip_serializing_if = "is_shown")]
    pub visible: bool,
    /// What the title says.
    pub text: Text,
    /// How the title is aligned with what it heads. JSON always writes the property,
    /// because the alignment of a new title differs between kinds of node: the title of a
    /// panel starts on the left, and every other title starts centred.
    pub align: TitleAlign,
}

impl Default for Title {
    /// A visible, centred title without text.
    fn default() -> Self {
        Self::new(Text::default())
    }
}

impl Title {
    /// Creates a visible, centred title.
    pub fn new(text: impl Into<Text>) -> Self {
        Self {
            visible: true,
            text: text.into(),
            align: TitleAlign::Centre,
        }
    }

    /// Returns the title with the given alignment.
    #[must_use]
    pub fn with_align(mut self, align: TitleAlign) -> Self {
        self.align = align;
        self
    }

    /// Returns the title hidden, with its text and its alignment kept.
    #[must_use]
    pub fn hidden(mut self) -> Self {
        self.visible = false;
        self
    }

    /// Returns the text that is drawn: the text of a visible title, and `None` for a
    /// hidden one.
    #[must_use]
    pub fn shown_text(&self) -> Option<&Text> {
        self.visible.then_some(&self.text)
    }
}

/// How a title is aligned with what it heads.
///
/// - The title of a figure is aligned with the page inside its padding.
/// - The title of an axes is aligned with the plot area.
/// - The title of a panel is aligned with the panel's content.
/// - The title of a colour scale is aligned with each colourbar that draws it. Along the
///   bar, and as a heading above a lying bar, it is aligned with the ends of the bar in
///   the direction in which the title reads, so that `Left` is the bottom end of a
///   standing bar, whose title reads upwards. As a heading above a standing bar it is
///   centred over the bar, or has its left edge on the left edge of the bar and its tick
///   labels, or its right edge on their right edge.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum TitleAlign {
    /// The title is centred on what it heads.
    #[default]
    Centre,
    /// The left edge of the title is on the left edge of what it heads.
    Left,
    /// The right edge of the title is on the right edge of what it heads.
    Right,
}

/// A label: the text drawn beside an axis, or beside the sample of an artist in a legend.
///
/// A node holds its label as an optional value. `None` means that the node has no label;
/// a hidden label exists, keeps its text, draws nothing and reserves no space. An artist
/// whose label is hidden is listed in no legend, as an artist without a label is, while
/// tools such as the viewer still name the artist by the text.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Label {
    /// Whether the label is drawn.
    ///
    /// The property is omitted from JSON when it is true, and is true when JSON omits it.
    #[serde(default = "shown", skip_serializing_if = "is_shown")]
    pub visible: bool,
    /// What the label says.
    pub text: Text,
}

impl Default for Label {
    /// A visible label without text.
    fn default() -> Self {
        Self::new(Text::default())
    }
}

impl Label {
    /// Creates a visible label.
    pub fn new(text: impl Into<Text>) -> Self {
        Self {
            visible: true,
            text: text.into(),
        }
    }

    /// Returns the label hidden, with its text kept.
    #[must_use]
    pub fn hidden(mut self) -> Self {
        self.visible = false;
        self
    }

    /// Returns the text that is drawn: the text of a visible label, and `None` for a
    /// hidden one.
    #[must_use]
    pub fn shown_text(&self) -> Option<&Text> {
        self.visible.then_some(&self.text)
    }
}
