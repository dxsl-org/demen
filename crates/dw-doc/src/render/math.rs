//! In-process Typst world for rendering LaTeX and Typst math into clean SVG glyphs.
use std::path::PathBuf;
use std::sync::LazyLock;

use typst::diag::{FileError, FileResult};
use typst::foundations::{Bytes, Datetime, Duration};
use typst::syntax::{FileId, Source};
use typst::text::{FontBook, Font};
use typst::utils::LazyHash;
use typst::{Library, LibraryExt, World};
use typst_kit::fonts::FontStore;
use typst_layout::PagedDocument;

use crate::DocError;
use crate::ast::MathSyntax;
use crate::render::latex::latex_to_typst;
use crate::render::{RenderTheme, RenderedVisual, parse_svg_dimensions};

pub(crate) static MATH_FONTS: LazyLock<FontStore> = LazyLock::new(|| {
    let mut store = FontStore::new();
    store.extend(typst_kit::fonts::system());
    store
});

pub(crate) static MATH_LIBRARY: LazyLock<LazyHash<Library>> =
    LazyLock::new(|| LazyHash::new(Library::builder().build()));

struct MathWorld {
    main: Source,
}

impl World for MathWorld {
    fn library(&self) -> &LazyHash<Library> {
        &MATH_LIBRARY
    }

    fn book(&self) -> &LazyHash<FontBook> {
        MATH_FONTS.book()
    }

    fn main(&self) -> FileId {
        self.main.id()
    }

    fn source(&self, id: FileId) -> FileResult<Source> {
        if id == self.main.id() {
            Ok(self.main.clone())
        } else {
            Err(FileError::NotFound(PathBuf::from(format!("{id:?}"))))
        }
    }

    fn file(&self, id: FileId) -> FileResult<Bytes> {
        Err(FileError::NotFound(PathBuf::from(format!("{id:?}"))))
    }

    fn font(&self, index: usize) -> Option<Font> {
        MATH_FONTS.font(index)
    }

    fn today(&self, _offset: Option<Duration>) -> Option<Datetime> {
        None
    }
}

/// Renders LaTeX or Typst math markup into a tight vector [`RenderedVisual`].
pub fn render_math(
    body: &str,
    syntax: MathSyntax,
    display: bool,
    theme: &RenderTheme,
) -> Result<RenderedVisual, DocError> {
    let typst_expr = match syntax {
        MathSyntax::Latex => latex_to_typst(body),
        MathSyntax::Typst => body.trim().to_owned(),
    };
    if typst_expr.is_empty() {
        return Err(DocError::Render("empty math expression".into()));
    }

    let eq = if display {
        format!("$ {typst_expr} $")
    } else {
        format!("${typst_expr}$")
    };
    let color = theme.text.replace('"', "");
    let markup = format!(
        "#set page(width: auto, height: auto, margin: 4pt, fill: none)\n\
         #set text(size: 13pt, fill: rgb(\"{color}\"))\n\
         {eq}\n"
    );

    let world = MathWorld {
        main: Source::detached(markup),
    };
    let doc: PagedDocument = typst::compile(&world).output.map_err(|errors| {
        DocError::Render(
            errors
                .iter()
                .map(|e| e.message.as_str())
                .collect::<Vec<_>>()
                .join("; "),
        )
    })?;
    let page = doc
        .pages()
        .first()
        .ok_or_else(|| DocError::Render("typst produced 0 pages".into()))?;
    let svg = typst_svg::svg(page, &typst_svg::SvgOptions::default());
    let (width, height) = parse_svg_dimensions(&svg);

    Ok(RenderedVisual { svg, width, height })
}
