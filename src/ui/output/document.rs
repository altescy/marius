//! Static rich text shares the Markdown cell renderer and copies the original source.
use super::{copy_text, with_copy};
use crate::ui::cell;
use nsh_base::text_view;
use nsh_core::prelude::*;

#[derive(Clone)]
pub(super) struct Document {
    content: text_view::Document,
    source: SharedString,
    label: &'static str,
}

impl Document {
    pub(super) fn latex(source: String) -> Self {
        let formula = text_view::Block::Math {
            tex: formula_body(&source).to_owned(),
        };
        Self {
            content: text_view::Document::new(vec![formula]),
            source: source.into(),
            label: "Copy LaTeX",
        }
    }

    pub(super) fn markdown(source: String) -> Self {
        Self {
            content: cell::parse_markdown(&source),
            source: source.into(),
            label: "Copy Markdown",
        }
    }

    pub(super) fn html(source: String) -> Option<Self> {
        // Read static content only. Never pass notebook HTML to a WebView.
        let content = cell::document_parser().html(&source);
        (!content.blocks.is_empty()).then(|| Self {
            content,
            source: source.into(),
            label: "Copy HTML",
        })
    }

    pub(super) fn render(self) -> View {
        with_copy(cell::document_view(self.content), self.label, move || {
            let source = self.source.clone();
            copy_text(move || source.to_string());
        })
    }
}

fn formula_body(source: &str) -> &str {
    let source = source.trim();
    for (open, close) in [("$$", "$$"), ("$", "$"), (r"\[", r"\]"), (r"\(", r"\)")] {
        if let Some(body) = source
            .strip_prefix(open)
            .and_then(|s| s.strip_suffix(close))
        {
            return body.trim();
        }
    }
    source
}
