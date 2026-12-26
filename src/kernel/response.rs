use super::Event;
use crate::notebook::{CellId, Output};
use anyhow::Result;
use jupyter_protocol::JupyterMessageContent as Content;
use serde_json::Value;

pub(super) fn output(content: Content) -> Result<Option<Output>> {
    let (kind, mut data) = match content {
        Content::StreamContent(v) => ("stream", serde_json::to_value(v)?),
        Content::ErrorOutput(v) => ("error", serde_json::to_value(v)?),
        Content::DisplayData(v) => ("display_data", serde_json::to_value(v)?),
        Content::ExecuteResult(v) => ("execute_result", serde_json::to_value(v)?),
        _ => return Ok(None),
    };
    if let Value::Object(fields) = &mut data {
        fields.insert("output_type".into(), kind.into());
    }
    Ok(Some(Output::new(data)))
}

// Widget outputs stay in memory. For notebook cells, separate routing data
// from the record that will be written to disk.
pub(super) fn cell_event(cell: CellId, mut output: Output) -> Event {
    let fields = std::sync::Arc::make_mut(&mut output.0);
    if let Some(transient) = fields.as_object_mut().and_then(|m| m.remove("transient"))
        && let Some(id) = transient["display_id"].as_str().filter(|s| !s.is_empty())
    {
        return Event::Display(cell, id.to_owned(), output);
    }
    Event::Output(cell, output)
}
