//! Large text and code previews share the notebook's scrolling viewport.
use super::{
    cell::{SOURCE_HEIGHT, SOURCE_SIZE},
    theme,
};
use nsh_base::{
    TextViewStyles, text_view,
    text_view::{Block, CodeBlock, Document},
};
use nsh_core::element::{Style, StyleRefinement};
use nsh_core::{ListViewport, element::IntoReactive, prelude::*};
use std::{ops::Range, rc::Rc, sync::Arc};

const BLOCK_LINES: usize = 48;
const INLINE_LINES: usize = 96;

// Index the shared source instead of copying offscreen text on every mount.
fn blocks(value: &str) -> Vec<Range<usize>> {
    let mut result = Vec::new();
    let mut start = 0;
    for (end, _) in value
        .match_indices('\n')
        .skip(BLOCK_LINES - 1)
        .step_by(BLOCK_LINES)
    {
        let cr = value[start..end].ends_with('\r');
        result.push(start..end - usize::from(cr));
        start = end + 1;
    }
    result.push(start..value.len());
    result
}

fn inline(value: &str) -> bool {
    value.match_indices('\n').nth(INLINE_LINES - 1).is_none()
}

pub(super) fn code(value: Arc<String>, language: String) -> AnyElement {
    // A typed block shares the editor's token colors without interpreting
    // notebook source as Markdown or mounting another editor.
    let frame = StyleRefinement::default()
        .border(px(0.0))
        .bg(AdaptiveColor::TRANSPARENT)
        .text_size(px(SOURCE_SIZE))
        .line_height(px(SOURCE_HEIGHT));
    let body = StyleRefinement::default()
        .p(px(0.0))
        .text_color(theme::TEXT)
        .min_h(px(SOURCE_HEIGHT));
    let styles = TextViewStyles {
        code_block: Some(Style::from(frame).into()),
        code_block_code: Some(Style::from(body).into()),
        ..Default::default()
    };
    let block = move |source: &str| {
        let mut code = CodeBlock::new(Some(language.clone()), source);
        code.wrap = true;
        text_view()
            .document(Document::new(vec![Block::CodeBlock(code)]))
            .styles(styles.clone())
            .w_full()
            .into_element()
    };
    if inline(&value) {
        return block(&value);
    }
    let parts = Rc::new(blocks(&value));
    let block = Rc::new(block);
    list(parts.len(), move |at| {
        let parts = parts.clone();
        let block = block.clone();
        let value = value.clone();
        dynamic(move || block(&value[parts[at.index()].clone()]))
    })
    .estimated_item_size(px(BLOCK_LINES as f32 * SOURCE_HEIGHT))
    .viewport(ListViewport::Parent)
    .w_full()
    .into_element()
}

pub(super) fn render(
    value: SharedString,
    color: AdaptiveColor,
    size: f32,
    height: f32,
) -> AnyElement {
    fn styled(
        value: impl IntoReactive<SharedString>,
        color: AdaptiveColor,
        size: f32,
        height: f32,
    ) -> impl IntoElement {
        text(value)
            .font_family("monospace")
            .text_color(color)
            .text_size(px(size))
            .line_height(px(height))
            .min_h(px(height))
            .w_full()
    }
    if inline(&value) {
        return styled(value, color, size, height).into_element();
    }

    // A single native text layer can span tens of thousands of points.
    // Split at line boundaries so wrapping and the outer scroll gesture still work.
    let parts = Rc::new(blocks(&value));
    list(parts.len(), move |at| {
        let parts = parts.clone();
        let value = value.clone();
        styled(
            move || SharedString::from(Arc::<str>::from(&value[parts[at.index()].clone()])),
            color,
            size,
            height,
        )
    })
    .estimated_item_size(px(BLOCK_LINES as f32 * height))
    .viewport(ListViewport::Parent)
    .w_full()
    .into_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn block_edges_preserve_blank_lines_unicode_and_trailing_newlines() {
        for count in [
            BLOCK_LINES - 1,
            BLOCK_LINES,
            BLOCK_LINES + 1,
            BLOCK_LINES * 3,
        ] {
            let original = "🪐\n\n".repeat(count);
            let parts = blocks(&original);
            let combined = parts
                .into_iter()
                .map(|range| &original[range])
                .collect::<Vec<_>>()
                .join("\n");
            assert_eq!(combined, original);
        }
    }

    #[test]
    fn windows_line_endings_at_block_edges_are_one_break() {
        let mut text = "hello\r\n".repeat(BLOCK_LINES);
        text.push_str("final");
        let parts = blocks(&text);
        assert_eq!(parts.len(), 2);
        assert!(text[parts[0].clone()].ends_with("hello"));
        assert_eq!(&text[parts[1].clone()], "final");
    }
}
