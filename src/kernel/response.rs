use super::Event;
use crate::notebook::{CellId, Output};
use anyhow::Result;
use jupyter_protocol::{
    JupyterMessageContent as Content,
    media::{Media, MediaType},
};
use serde_json::{Map, Value, json};
use std::mem;

// The wire serializer rebuilds a JSON tree for every MIME type. Move the
// already decoded payloads into the notebook, including large point arrays.
fn media_data(media: Media) -> Result<Value> {
    use MediaType::*;
    let mut data = Map::new();
    for item in media.content {
        let key = item.mime_type().to_owned();
        let value = match item {
            Plain(s) | Html(s) | Latex(s) | Javascript(s) | Markdown(s) | Svg(s) | Png(s)
            | Jpeg(s) | Gif(s) => Value::String(s),
            Json(v) | GeoJson(v) | Plotly(v) | WidgetView(v) | WidgetState(v) | VegaLiteV2(v)
            | VegaLiteV3(v) | VegaLiteV4(v) | VegaLiteV5(v) | VegaLiteV6(v) | VegaV3(v)
            | VegaV4(v) | VegaV5(v) | Vdom(v) => v,
            Other((_, v)) if !v.is_array() => v,
            // Preserve the protocol's normalization of custom MIME records
            // and its serialization of typed tables and future variants.
            other => {
                if let Value::Object(fields) = serde_json::to_value(Media::from(other))? {
                    data.extend(fields);
                }
                continue;
            }
        };
        data.insert(key, value);
    }
    Ok(Value::Object(data))
}

pub(super) fn display(data: Media, metadata: Map<String, Value>) -> Result<Value> {
    let mut record = json!({"output_type":"display_data"});
    record["data"] = media_data(data)?;
    record["metadata"] = Value::Object(metadata);
    Ok(record)
}

// Consume payloads only for messages routed to a cell or an output widget.
pub(super) fn output(content: &mut Content) -> Result<Option<Output>> {
    let record = match content {
        Content::StreamContent(v) => {
            let mut record = json!({"output_type":"stream", "name":v.name});
            record["text"] = Value::String(mem::take(&mut v.text));
            record
        }
        Content::ErrorOutput(v) => {
            let mut record = serde_json::to_value(v)?;
            record["output_type"] = "error".into();
            record
        }
        Content::DisplayData(v) => {
            let mut record = display(mem::take(&mut v.data), mem::take(&mut v.metadata))?;
            if let Some(transient) = v.transient.take() {
                record["transient"] = serde_json::to_value(transient)?;
            }
            record
        }
        Content::ExecuteResult(v) => {
            let mut record = display(mem::take(&mut v.data), mem::take(&mut v.metadata))?;
            record["output_type"] = "execute_result".into();
            record["execution_count"] = serde_json::to_value(v.execution_count)?;
            record["transient"] = serde_json::to_value(v.transient.take())?;
            record
        }
        _ => return Ok(None),
    };
    Ok(Some(Output::new(record)))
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

#[cfg(test)]
mod tests {
    use super::*;
    use jupyter_protocol::{DisplayData, ExecuteResult, StreamContent, Transient};

    #[test]
    fn moving_media_preserves_wire_types_and_custom_mime_normalization() {
        let plot = json!({"data":[{"x":[1,2],"y":[3,4]}]});
        let points = plot["data"][0]["x"].as_array().unwrap().as_ptr();
        let media = Media::from(vec![
            MediaType::Plotly(plot),
            MediaType::Plain("chart".into()),
            MediaType::Png("AQID".into()),
            MediaType::Json(json!({"count": 42})),
            MediaType::Other(("text/custom".into(), json!(["one\n", "two"]))),
            MediaType::Other(("application/vnd.example+json".into(), json!(["one", "two"]))),
        ]);
        let expected = serde_json::to_value(&media).unwrap();
        let data = media_data(media).unwrap();
        assert_eq!(data, expected);
        assert_eq!(
            data[crate::notebook::PLOTLY_MIME]["data"][0]["x"]
                .as_array()
                .unwrap()
                .as_ptr(),
            points
        );
    }

    #[test]
    fn output_records_match_the_protocol_and_route_display_ids() {
        let mut display = DisplayData::from(MediaType::Plain("hello".into()));
        display.metadata.insert("width".into(), json!(40));
        display.transient = Some(Transient {
            display_id: Some("view".into()),
        });
        let mut expected = serde_json::to_value(&display).unwrap();
        expected["output_type"] = "display_data".into();
        let record = output(&mut Content::DisplayData(display)).unwrap().unwrap();
        assert_eq!(*record.0, expected);
        let Event::Display(CellId(7), id, out) = cell_event(CellId(7), record) else {
            panic!("missing display event")
        };
        assert_eq!(id, "view");
        assert!(out.0.get("transient").is_none());
        assert_eq!(out.0["metadata"]["width"], 40);

        let result = ExecuteResult {
            data: Media::from(MediaType::Plain("42".into())),
            ..Default::default()
        };
        let mut expected = serde_json::to_value(&result).unwrap();
        expected["output_type"] = "execute_result".into();
        assert_eq!(
            *output(&mut Content::ExecuteResult(result))
                .unwrap()
                .unwrap()
                .0,
            expected
        );

        let stream = StreamContent::stdout("🪐\n");
        let mut expected = serde_json::to_value(&stream).unwrap();
        expected["output_type"] = "stream".into();
        assert_eq!(
            *output(&mut Content::StreamContent(stream))
                .unwrap()
                .unwrap()
                .0,
            expected
        );
    }
}
