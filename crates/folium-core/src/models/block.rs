use serde::{Deserialize, Serialize};

/// Horizontal text alignment for block content.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TextAlign {
    #[default]
    Left,
    Center,
    Right,
    Justify,
}

/// A contiguous inline text run without overlapping formatting tags.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Span {
    pub text: String,

    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub font_family: Option<String>,

    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub bold: bool,

    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub italic: bool,

    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub underline: bool,

    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub strikethrough: bool,

    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,

    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub highlight: Option<String>,

    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub font_size: Option<u8>,

    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub link: Option<String>,
}

/// A single cell inside a [`Block::Table`], supporting inline formatting and alignment.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct TableCell {
    #[serde(default)]
    pub align: TextAlign,
    #[serde(default)]
    pub spans: Vec<Span>,
}

/// A structural content block within a note body.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Block {
    Paragraph {
        #[serde(default)]
        align: TextAlign,
        #[serde(default)]
        spans: Vec<Span>,
    },
    Heading {
        level: u8,
        #[serde(default)]
        align: TextAlign,
        #[serde(default)]
        spans: Vec<Span>,
    },
    BulletItem {
        #[serde(default)]
        spans: Vec<Span>,
    },
    NumberedItem {
        #[serde(default)]
        spans: Vec<Span>,
    },
    ChecklistItem {
        #[serde(default)]
        checked: bool,
        #[serde(default)]
        spans: Vec<Span>,
    },
    Quote {
        #[serde(default)]
        spans: Vec<Span>,
    },
    Code {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        language: Option<String>,
        code: String,
    },
    Divider,
    Table {
        #[serde(default)]
        align: TextAlign,
        #[serde(default)]
        has_header: bool,
        #[serde(default)]
        rows: Vec<Vec<TableCell>>,
    },
    /// Reserved for future media support (`assets/`).
    Image {
        path: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        alt: Option<String>,
    },
}
