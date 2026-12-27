//! AST definitions for `.demen` documents with lossless byte spans.
use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::format::FormatSpec;

/// Byte range `[start, end)` into the original UTF-8 `.demen` source string.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Span {
    pub start: usize,
    pub end: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum ParamValue {
    Number(f64),
    Bool(bool),
    Text(String),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Frontmatter {
    pub version: u32,
    pub title: Option<String>,
    pub author: Option<String>,
    pub locale: Option<String>,
    pub storage: Option<String>,
    pub params: BTreeMap<String, ParamValue>,
    pub references: BTreeMap<String, String>,
    pub extra: BTreeMap<String, String>,
    pub span: Option<Span>,
}

impl Default for Frontmatter {
    fn default() -> Self {
        Self {
            version: 1,
            title: None,
            author: None,
            locale: None,
            storage: None,
            params: BTreeMap::new(),
            references: BTreeMap::new(),
            extra: BTreeMap::new(),
            span: None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MathSyntax {
    Latex,
    Typst,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum RefKind {
    Table,
    Figure,
    Equation,
    Section,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Inline {
    Text(String),
    Code(String),
    Expr {
        raw: String,
        expr: String,
        format: Option<FormatSpec>,
        span: Span,
    },
    MathInline {
        body: String,
        span: Span,
    },
    CrossRef {
        kind: RefKind,
        id: String,
        span: Span,
    },
    Citation {
        key: String,
        span: Span,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SheetCell {
    /// 1-based row coordinate (`1` = header row, `2..` = data rows).
    pub row: usize,
    /// 0-based column coordinate (`0` = column `A`).
    pub col: usize,
    /// Raw trimmed cell text with escaped `\|` restored to `|`.
    pub raw: String,
    /// Exact byte range between `|` delimiters in the original source.
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SheetBlock {
    pub id: String,
    pub title: Option<String>,
    pub column_formats: BTreeMap<String, FormatSpec>,
    pub headers: Vec<SheetCell>,
    pub rows: Vec<Vec<SheetCell>>,
    pub span: Span,
}

impl SheetBlock {
    /// Looks up a cell by 1-based row and 0-based column.
    pub fn cell(&self, row_1based: usize, col_0based: usize) -> Option<&SheetCell> {
        if row_1based == 0 {
            return None;
        }
        if row_1based == 1 {
            return self.headers.get(col_0based);
        }
        self.rows
            .get(row_1based - 2)
            .and_then(|row| row.get(col_0based))
    }

    /// Total row count including the header row (`1 + data rows`).
    pub fn row_count(&self) -> usize {
        1 + self.rows.len()
    }

    /// Maximum column count across header and data rows.
    pub fn col_count(&self) -> usize {
        let max_data = self.rows.iter().map(Vec::len).max().unwrap_or(0);
        self.headers.len().max(max_data)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChartBlock {
    pub id: String,
    pub title: Option<String>,
    pub chart_type: String,
    pub source: Option<String>,
    pub x: Option<String>,
    pub y: Vec<String>,
    pub options: BTreeMap<String, String>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlotBlock {
    pub id: String,
    pub title: Option<String>,
    pub expressions: Vec<String>,
    pub domain: Option<(f64, f64)>,
    pub options: BTreeMap<String, String>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiagramBlock {
    pub id: String,
    pub title: Option<String>,
    pub diagram_type: String,
    pub body: String,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SlideBlock {
    pub id: String,
    pub layout: String,
    pub title: Option<String>,
    pub blocks: Vec<Block>,
    pub notes: Option<String>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReferencesBlock {
    pub id: String,
    pub title: Option<String>,
    /// Ordered `(key, formatted_citation_text)` pairs declared in this bibliography block.
    pub entries: Vec<(String, String)>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Block {
    Heading {
        level: u8,
        text: String,
        inlines: Vec<Inline>,
        id: Option<String>,
        slide_marker: bool,
        span: Span,
    },
    Paragraph {
        raw: String,
        inlines: Vec<Inline>,
        span: Span,
    },
    Sheet(SheetBlock),
    Chart(ChartBlock),
    Plot(PlotBlock),
    Diagram(DiagramBlock),
    MathDisplay {
        syntax: MathSyntax,
        body: String,
        id: Option<String>,
        span: Span,
    },
    Slide(SlideBlock),
    References(ReferencesBlock),
    CodeBlock {
        lang: String,
        info: String,
        body: String,
        span: Span,
    },
    ThematicBreak {
        span: Span,
    },
}

impl Block {
    /// Returns the byte span covered by this block in its source `.demen` document.
    pub fn span(&self) -> Span {
        match self {
            Block::Heading { span, .. }
            | Block::Paragraph { span, .. }
            | Block::MathDisplay { span, .. }
            | Block::CodeBlock { span, .. }
            | Block::ThematicBreak { span } => *span,
            Block::Sheet(s) => s.span,
            Block::Chart(c) => c.span,
            Block::Plot(p) => p.span,
            Block::Diagram(d) => d.span,
            Block::Slide(s) => s.span,
            Block::References(r) => r.span,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct DemenDocument {
    pub frontmatter: Frontmatter,
    pub blocks: Vec<Block>,
}
