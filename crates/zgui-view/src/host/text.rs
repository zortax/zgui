//! Positions in an element's laid-out text.

/// Which of the two places one text offset can be drawn at a position means.
///
/// One offset has two places at a soft line break (the end of one line and the start of the next)
/// and at a direction boundary. The affinity tells them apart.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum TextAffinity {
    /// The position belongs to the text before the offset.
    #[default]
    Upstream,
    /// The position belongs to the text after the offset.
    Downstream,
}

/// One position in an element's text.
///
/// The offset counts the bytes of the text runs of the element's first inline formatting context,
/// in document order. Text inside an inline block (an `image`, a `vector`, a `box` styled
/// `inline-block`) is laid out in a context of its own and is not counted.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct TextPosition {
    /// The byte offset.
    pub offset: usize,
    /// Which of the offset's places is meant.
    pub affinity: TextAffinity,
}

impl TextPosition {
    /// A position at `offset` with `affinity`.
    pub const fn new(offset: usize, affinity: TextAffinity) -> Self {
        Self { offset, affinity }
    }
}
