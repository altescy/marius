mod history;
mod table;
pub use table::{Table, TablePreview};
mod output;

pub use history::CellHistory;
use history::History;
pub use output::{
    Audio, AudioFormat, Display, DisplayCandidates, Output, PLOTLY_MIME, Presentation, Video,
    VideoFormat, multiline,
};
use serde_json::{Map, Value};
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct CellId(pub u64);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Code,
    Markdown,
    Raw,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SourceForm {
    Text,
    Lines,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cell {
    pub id: CellId,
    pub kind: Kind,
    pub fields: Arc<Map<String, Value>>,
    pub outputs: Vec<Output>,
    pub count: Option<usize>,
    /// Session-only source associated with the outputs or execution number.
    pub output_source: Option<Arc<String>>,
    source: Arc<String>,
    pub(crate) source_form: SourceForm,
    history: History,
}

impl Cell {
    pub fn new(id: CellId, source: String, kind: Kind) -> Self {
        Self::from_parts(
            id,
            source,
            kind,
            SourceForm::Text,
            Map::from_iter([(
                "id".into(),
                uuid::Uuid::new_v4().simple().to_string().into(),
            )]),
        )
    }

    pub(crate) fn from_parts(
        id: CellId,
        source: String,
        kind: Kind,
        source_form: SourceForm,
        fields: Map<String, Value>,
    ) -> Self {
        Self {
            id,
            kind,
            fields: Arc::new(fields),
            source: Arc::new(source),
            source_form,
            outputs: vec![],
            count: None,
            output_source: None,
            history: History::default(),
        }
    }

    /// A document snapshot excludes session-local undo and redo buffers.
    pub fn snapshot(&self) -> Self {
        Self {
            id: self.id,
            source: self.source.clone(),
            kind: self.kind,
            fields: self.fields.clone(),
            outputs: self.outputs.clone(),
            count: self.count,
            output_source: self.output_source.clone(),
            source_form: self.source_form,
            history: History::default(),
        }
    }

    /// Copy the saved cell contents, giving both the session and file a new identity.
    pub fn duplicate(&self, id: CellId) -> Self {
        let mut copy = self.snapshot();
        copy.id = id;
        Arc::make_mut(&mut copy.fields).insert(
            "id".into(),
            uuid::Uuid::new_v4().simple().to_string().into(),
        );
        copy
    }

    /// Compare the persisted content without session IDs or edit history.
    pub fn same_content(&self, other: &Self) -> bool {
        self.kind == other.kind
            && self.count == other.count
            && self.source == other.source
            && self.source_form == other.source_form
            && self.fields == other.fields
            && self.outputs == other.outputs
    }

    pub fn source(&self) -> &str {
        &self.source
    }

    /// Identifies committed source changes within this cell, including undo and redo.
    pub fn source_revision(&self) -> u64 {
        self.history.revision
    }

    pub fn shared_source(&self) -> Arc<String> {
        self.source.clone()
    }

    pub fn output_is_stale(&self) -> bool {
        (self.count.is_some() || !self.outputs.is_empty())
            && self
                .output_source
                .as_ref()
                .is_some_and(|s| s != &self.source)
    }

    pub fn append_output(&mut self, output: Output) {
        if let Some(previous) = self.outputs.last_mut()
            && previous.append_stream(&output)
        {
            return;
        }
        self.outputs.push(output);
    }

    pub fn edit(&mut self, source: &str) {
        self.history.record(&mut self.source, source);
    }

    pub fn undo(&mut self) -> bool {
        self.undo_with_offset().is_some()
    }

    pub fn redo(&mut self) -> bool {
        self.redo_with_offset().is_some()
    }

    /// Undo and return the byte offset just after the restored text.
    pub fn undo_with_offset(&mut self) -> Option<usize> {
        self.history.undo(&mut self.source)
    }

    /// Redo and return the byte offset just after the reapplied text.
    pub fn redo_with_offset(&mut self) -> Option<usize> {
        self.history.redo(&mut self.source)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn duplicates_keep_data_but_start_with_independent_ids_and_history() {
        let mut original = Cell::new(CellId(1), String::new(), Kind::Markdown);
        original.edit("![image](attachment:img)");
        let fields = Arc::make_mut(&mut original.fields);
        fields.insert(
            "attachments".into(),
            serde_json::json!({"img":{"image/png":"data"}}),
        );
        fields.insert("metadata".into(), serde_json::json!({"custom": [123]}));
        let mut copy = original.duplicate(CellId(2));
        assert_eq!(copy.id, CellId(2));
        assert_ne!(copy.fields["id"], original.fields["id"]);
        assert_eq!(copy.fields["attachments"], original.fields["attachments"]);
        assert_eq!(copy.fields["metadata"], original.fields["metadata"]);
        assert!(!copy.undo());
        copy.edit("other");
        assert_eq!(original.source(), "![image](attachment:img)");
        assert!(original.undo());
        assert_eq!(copy.source(), "other");
    }

    #[test]
    fn adjacent_stream_chunks_share_a_block_until_the_channel_changes() {
        let mut cell = Cell::new(CellId(1), String::new(), Kind::Code);
        for (name, text) in [("stdout", "abc"), ("stdout", "def"), ("stderr", "error")] {
            cell.append_output(Output::new(serde_json::json!({
                "output_type": "stream", "name": name, "text": text
            })));
        }
        assert_eq!(cell.outputs.len(), 2);
        assert_eq!(cell.outputs[0].display(), Display::Text("abcdef".into()));
        assert_eq!(cell.outputs[1].display(), Display::Error("error".into()));
    }

    #[test]
    fn history_belongs_to_the_cell_and_does_not_rewind_output() {
        let mut a = Cell::new(CellId(1), "a".into(), Kind::Code);
        let mut b = Cell::new(CellId(2), "b".into(), Kind::Code);
        a.edit("alpha");
        b.edit("beta");
        a.outputs.push(Output::new(
            serde_json::json!({"output_type":"stream","name":"stdout","text":"result"}),
        ));
        a.undo();
        assert_eq!(a.source(), "a");
        assert_eq!(b.source(), "beta");
        assert!(a.outputs.len() == 1);
        a.redo();
        assert_eq!(a.source(), "alpha");
    }

    #[test]
    fn equal_updates_preserve_redo_and_new_edits_replace_it() {
        let mut cell = Cell::new(CellId(1), String::new(), Kind::Code);
        cell.edit("one");
        cell.edit("two");
        cell.undo();
        cell.edit("one");
        cell.redo();
        assert_eq!(cell.source(), "two");
        cell.undo();
        cell.edit("three");
        cell.redo();
        assert_eq!(cell.source(), "three");
    }
}
