use super::Document;
use crate::notebook::{Cell, Kind, SourceForm};
use serde::{Serialize, Serializer, ser::SerializeMap};
use serde_json::{Map, Value, json};

#[derive(Serialize)]
struct Notebook<'a> {
    #[serde(flatten)]
    fields: &'a Map<String, Value>,
    cells: Vec<Record<'a>>,
}

struct Record<'a> {
    cell: &'a Cell,
    include_id: bool,
}

struct Lines<'a>(&'a str);

impl Serialize for Lines<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_seq(self.0.split_inclusive('\n'))
    }
}

// Serialize directly from the snapshot. Large attachments and MIME values can
// still be shared with the live document while the writer runs.
impl Serialize for Record<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let cell = self.cell;
        let mut map = serializer.serialize_map(None)?;
        for (key, value) in cell.fields.iter() {
            match key.as_str() {
                "id" if !self.include_id => continue,
                "metadata" | "cell_type" | "source" => continue,
                "outputs" | "execution_count" if cell.kind == Kind::Code => {
                    continue;
                }
                _ => map.serialize_entry(key, value)?,
            }
        }
        match cell.fields.get("metadata") {
            Some(metadata) if !metadata.is_null() => map.serialize_entry("metadata", metadata)?,
            _ => map.serialize_entry("metadata", &json!({}))?,
        }
        let kind = match cell.kind {
            Kind::Code => "code",
            Kind::Markdown => "markdown",
            Kind::Raw => "raw",
        };
        map.serialize_entry("cell_type", kind)?;
        if cell.source_form == SourceForm::Lines {
            map.serialize_entry("source", &Lines(cell.source()))?;
        } else {
            map.serialize_entry("source", cell.source())?;
        }
        if cell.kind == Kind::Code {
            map.serialize_entry("execution_count", &cell.count)?;
            map.serialize_entry("outputs", &cell.outputs)?;
        }
        map.end()
    }
}

impl Document {
    pub(super) fn encode(&self) -> anyhow::Result<Vec<u8>> {
        let with_ids = self
            .fields
            .get("nbformat_minor")
            .and_then(Value::as_u64)
            .is_some_and(|v| v >= 5);
        let document = Notebook {
            fields: &self.fields,
            cells: self
                .cells
                .iter()
                .map(|cell| Record {
                    cell,
                    include_id: with_ids || cell.source_form != SourceForm::New,
                })
                .collect(),
        };
        let mut bytes = serde_json::to_vec_pretty(&document)?;
        bytes.push(b'\n');
        Ok(bytes)
    }
}
