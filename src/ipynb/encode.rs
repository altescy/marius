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

struct Record<'a>(&'a Cell);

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
        let cell = self.0;
        let mut map = serializer.serialize_map(None)?;
        for (key, value) in cell.fields.iter() {
            match key.as_str() {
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
    pub(super) fn encode_to(&self, writer: &mut impl std::io::Write) -> anyhow::Result<()> {
        let document = Notebook {
            fields: &self.fields,
            cells: self.cells.iter().map(Record).collect(),
        };
        serde_json::to_writer_pretty(&mut *writer, &document)?;
        writer.write_all(b"\n")?;
        Ok(())
    }

    #[cfg(test)]
    pub(super) fn encode(&self) -> anyhow::Result<Vec<u8>> {
        let mut bytes = Vec::new();
        self.encode_to(&mut bytes)?;
        Ok(bytes)
    }
}
