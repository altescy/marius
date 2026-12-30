//! Lossless pass-through for notebook fields outside the editor's model.
mod encode;
mod origin;

pub use origin::Origin;

use std::{
    collections::HashSet,
    path::{Path, PathBuf},
    sync::Arc,
};

use anyhow::{Context, Result, bail, ensure};
use serde_json::{Map, Value, json};
use tempfile::NamedTempFile;
use uuid::Uuid;

use crate::notebook::{Cell, CellId, Kind, Output, SourceForm};

const NBFORMAT_MINOR: u64 = 5;

pub struct Document {
    pub origin: Option<Origin>,
    pub fields: Arc<Map<String, Value>>,
    pub cells: Vec<Cell>,
}

impl Document {
    pub fn blank() -> Self {
        Self {
            origin: None,
            fields: json!({
                "nbformat":4, "nbformat_minor":NBFORMAT_MINOR,
                "metadata":{"kernelspec":{"name":"python3","display_name":"Python 3","language":"python"}}
            }).as_object().unwrap().clone().into(),
            cells: vec![Cell::new(CellId(1), String::new(), Kind::Code)],
        }
    }

    pub fn open(path: &Path) -> Result<Self> {
        let (origin, mut fields) = Origin::open(path)?;
        ensure!(
            fields.get("nbformat") == Some(&json!(4)),
            "Only nbformat 4 is supported"
        );
        ensure!(
            fields
                .get("nbformat_minor")
                .and_then(Value::as_u64)
                .is_some(),
            "Missing nbformat minor version"
        );
        fields.insert("nbformat_minor".into(), json!(NBFORMAT_MINOR));
        ensure!(
            fields.get("metadata").is_some_and(Value::is_object),
            "Missing notebook metadata"
        );
        let Some(Value::Array(items)) = fields.remove("cells") else {
            bail!("Missing cells array")
        };
        let mut cells: Vec<Cell> = items
            .into_iter()
            .enumerate()
            .map(|(i, value)| {
                parse_cell(value, CellId(i as u64 + 1))
                    .with_context(|| format!("Invalid cell {}", i + 1))
            })
            .collect::<Result<_>>()?;
        let mut ids = HashSet::new();
        for cell in &mut cells {
            let valid = cell
                .fields
                .get("id")
                .and_then(Value::as_str)
                .is_some_and(|id| {
                    (1..=64).contains(&id.len())
                        && id
                            .bytes()
                            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
                        && ids.insert(id.to_owned())
                });
            if !valid {
                let id = Uuid::new_v4().simple().to_string();
                ids.insert(id.clone());
                Arc::make_mut(&mut cell.fields).insert("id".into(), id.into());
            }
        }
        Ok(Self {
            origin: Some(origin),
            fields: Arc::new(fields),
            cells,
        })
    }

    pub fn save(self, path: PathBuf) -> Result<Origin> {
        self.prepare_save(path, false)?.write()
    }

    /// Use when the user has not explicitly selected this path for replacement.
    pub fn save_new(self, path: PathBuf) -> Result<Origin> {
        self.prepare_save(path, true)?.write()
    }

    /// Resolve the destination once so the caller can check whether another
    /// document owns it before committing this snapshot.
    pub fn prepare_save(self, path: PathBuf, create_only: bool) -> Result<PendingSave> {
        let target = if create_only {
            SaveTarget::new_file(&path)?
        } else {
            SaveTarget::prepare(path, self.origin.as_ref())?
        };
        Ok(PendingSave {
            document: self,
            target,
        })
    }
}

pub struct PendingSave {
    document: Document,
    target: SaveTarget,
}

impl PendingSave {
    pub fn path(&self) -> &Path {
        &self.target.path
    }

    pub fn write(self) -> Result<Origin> {
        Ok(self.write_with_snapshot()?.0)
    }

    /// Return the exact snapshot encoded by the worker, even if editing continued.
    pub fn write_with_snapshot(mut self) -> Result<(Origin, Document)> {
        let origin = self.target.write(&self.document)?;
        self.document.origin = Some(origin.clone());
        Ok((origin, self.document))
    }
}

struct SaveTarget {
    path: PathBuf,
    previous: Option<Origin>,
}

impl SaveTarget {
    fn new_file(path: &Path) -> Result<Self> {
        // Resolve directory aliases on first save, before the file exists.
        let absolute = std::path::absolute(path)?;
        let path = absolute
            .parent()
            .context("Missing parent directory")?
            .canonicalize()?
            .join(absolute.file_name().context("Missing file name")?);
        Ok(Self {
            path,
            previous: None,
        })
    }

    fn prepare(path: PathBuf, origin: Option<&Origin>) -> Result<Self> {
        if !path.try_exists()? {
            let target = Self::new_file(&path)?;
            ensure!(
                !origin.is_some_and(|o| o.path == target.path || o.path == path),
                "This notebook was removed. Use Save As to choose a new file."
            );
            return Ok(target);
        }
        let destination = path.canonicalize()?;
        if origin.is_some_and(|o| o.path == path) {
            ensure!(
                destination == path,
                "The notebook path changed. Use Save As to keep both versions."
            );
        }
        // Save As needs its own baseline before encoding starts. Saving back to
        // the open file must still compare against the original bytes.
        let previous = if let Some(original) = origin.filter(|o| o.path == destination) {
            original.clone()
        } else {
            ensure!(destination.is_file(), "Expected a regular file");
            Origin::on_disk(&destination)?
        };
        Ok(Self {
            path: destination,
            previous: Some(previous),
        })
    }

    fn write(self, document: &Document) -> Result<Origin> {
        let Self { path, previous } = self;
        let mut tmp = NamedTempFile::new_in(path.parent().context("Missing parent directory")?)?;
        if let Ok(metadata) = path.metadata() {
            tmp.as_file().set_permissions(metadata.permissions())?;
        }
        let saved = Origin::encode(&path, tmp.as_file_mut(), document)?;
        tmp.as_file().sync_all()?;
        if let Some(previous) = previous {
            ensure!(
                path.canonicalize()? == path && previous.matches_disk()?,
                "This notebook changed on disk. Use Save As to keep both versions."
            );
            tmp.persist(&path)?;
        } else if let Err(error) = tmp.persist_noclobber(&path) {
            if error.error.kind() == std::io::ErrorKind::AlreadyExists {
                bail!("Select the existing .ipynb file explicitly to replace it.");
            }
            return Err(error.into());
        }
        Ok(saved)
    }
}

fn parse_cell(value: Value, id: CellId) -> Result<Cell> {
    let Value::Object(mut fields) = value else {
        bail!("Expected a cell object")
    };
    let kind = match fields.get("cell_type").and_then(Value::as_str) {
        Some("code") => Kind::Code,
        Some("markdown") => Kind::Markdown,
        Some("raw") => Kind::Raw,
        _ => bail!("Unknown cell type"),
    };
    let (source, form) = match fields.remove("source").context("Missing source")? {
        Value::String(s) => (s, SourceForm::Text),
        Value::Array(lines) => {
            let mut text =
                String::with_capacity(lines.iter().filter_map(Value::as_str).map(str::len).sum());
            for line in lines {
                text.push_str(line.as_str().context("Expected a list of strings")?);
            }
            (text, SourceForm::Lines)
        }
        _ => bail!("Expected a string or list of strings"),
    };
    let mut cell = Cell::from_parts(id, source, kind, form, fields);
    if kind == Kind::Code {
        let fields = Arc::make_mut(&mut cell.fields);
        if let Some(count) = fields.remove("execution_count").filter(|v| !v.is_null()) {
            cell.count = Some(serde_json::from_value(count)?);
        }
        if let Some(outputs) = fields.remove("outputs") {
            let Value::Array(outputs) = outputs else {
                bail!("Expected an output list")
            };
            cell.outputs = outputs.into_iter().map(Output::new).collect();
        }
        if !cell.outputs.is_empty() || cell.count.is_some() {
            cell.output_source = Some(cell.shared_source());
        }
    }
    Ok(cell)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn saves_unedited_json_numbers_without_rounding() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let path = tmp.path().join("numbers.ipynb");
        fs::write(
            &path,
            r#"{
            "nbformat":4,"nbformat_minor":5,"metadata":{"value":100.00000000000001},
            "cells":[{"id":"a","cell_type":"code","source":"1","metadata":{},
                "execution_count":1,"outputs":[{"output_type":"display_data","metadata":{},
                "data":{"application/json":{"id":18446744073709551617,
                    "measurement":0.12345678901234567890123456789}}}]}]
        }"#,
        )?;
        let mut doc = Document::open(&path)?;
        doc.cells[0].edit("2");
        doc.save(path.clone())?;
        let saved: Value = serde_json::from_slice(&fs::read(path)?)?;
        assert_eq!(saved["metadata"]["value"].to_string(), "100.00000000000001");
        let data = &saved["cells"][0]["outputs"][0]["data"]["application/json"];
        assert_eq!(data["id"].to_string(), "18446744073709551617");
        assert_eq!(
            data["measurement"].to_string(),
            "0.12345678901234567890123456789"
        );
        Ok(())
    }

    #[test]
    fn preserves_metadata_attachments_and_unrendered_mime() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let path = tmp.path().join("sample.ipynb");
        let original = json!({
            "nbformat": 4, "nbformat_minor": 5, "metadata": {"vendor":{"flag":true}},
            "cells": [
                {"id":"intro","cell_type":"markdown","source":["# Title\n", "body"],"metadata":{},
                 "attachments":{"plot":{"image/png":"AAAA"}}},
                {"id":"code","cell_type":"code","source":"1","metadata":{"tags":["a"]},
                 "execution_count":1,"outputs":[{"output_type":"display_data","metadata":{},
                 "data":{"application/x-custom":{"a":42},"text/plain":["value"]}}]},
                {"id":"raw","cell_type":"raw","source":"raw","metadata":{}}
            ]
        });
        fs::write(&path, original.to_string())?;
        let doc = Document::open(&path)?;
        assert_eq!(doc.cells[0].source(), "# Title\nbody");
        doc.save(path.clone())?;
        assert_eq!(serde_json::from_slice::<Value>(&fs::read(path)?)?, original);
        Ok(())
    }

    #[test]
    fn snapshots_keep_new_ids() -> Result<()> {
        let mut doc = Document::blank();
        let snapshot = |doc: &Document| Document {
            fields: doc.fields.clone(),
            cells: doc.cells.iter().map(Cell::snapshot).collect(),
            origin: None,
        };
        let before: Value = serde_json::from_slice(&snapshot(&doc).encode()?)?;
        doc.cells[0].edit("1 + 1");
        let after: Value = serde_json::from_slice(&snapshot(&doc).encode()?)?;
        assert!(before["cells"][0]["id"].is_string());
        assert_eq!(before["cells"][0]["id"], after["cells"][0]["id"]);
        Ok(())
    }

    #[test]
    fn opening_upgrades_to_45_before_duplicating_and_saving() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let path = tmp.path().join("older.ipynb");
        let original = json!({
            "nbformat": 4, "nbformat_minor": 4, "metadata": {},
            "cells": [
                {"cell_type":"markdown","source":["# Intro\n","more"],"metadata":{}},
                {"cell_type":"code","source":"1","metadata":{},"execution_count":null,"outputs":[]}
            ]
        });
        fs::write(&path, original.to_string())?;
        let mut doc = Document::open(&path)?;
        assert_eq!(doc.fields["nbformat_minor"], 5);
        assert_eq!(fs::read_to_string(&path)?, original.to_string());
        doc.cells.push(doc.cells[0].duplicate(CellId(3)));
        let ids = doc
            .cells
            .iter()
            .map(|c| c.fields["id"].as_str().unwrap().to_owned())
            .collect::<Vec<_>>();
        assert_eq!(ids.iter().collect::<HashSet<_>>().len(), 3);
        doc.save(path.clone())?;
        let saved: Value = serde_json::from_slice(&fs::read(&path)?)?;
        assert_eq!(saved["nbformat_minor"], 5);
        assert_eq!(saved["cells"][2]["source"], original["cells"][0]["source"]);
        let reopened = Document::open(&path)?;
        for (i, id) in ids.iter().enumerate() {
            assert_eq!(saved["cells"][i]["id"], *id);
            assert_eq!(reopened.cells[i].fields["id"], *id);
        }
        Ok(())
    }

    #[test]
    fn implicit_destination_never_overwrites_a_file() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let path = tmp.path().join("copy.ipynb");
        let new_file = SaveTarget::new_file(&path)?;
        fs::write(&path, "created elsewhere")?;
        assert!(new_file.write(&Document::blank()).is_err());
        assert!(Document::blank().save_new(path.clone()).is_err());
        assert_eq!(fs::read_to_string(path)?, "created elsewhere");
        Ok(())
    }

    #[test]
    fn save_as_checks_the_destination_again_before_replacement() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let original = tmp.path().join("original.ipynb");
        let copy = tmp.path().join("copy.ipynb");
        Document::blank().save(original.clone())?;
        let doc = Document::open(&original)?;
        fs::write(&copy, "version 1")?;
        let pending = doc.prepare_save(copy.clone(), false)?;
        assert_eq!(pending.path(), copy.canonicalize()?);
        fs::write(&copy, "version 2")?;
        assert!(pending.write().is_err());
        assert_eq!(fs::read_to_string(&copy)?, "version 2");
        let saved = Document::open(&original)?.save(copy.clone())?;
        assert_eq!(saved.path, copy.canonicalize()?);
        assert!(saved.matches_disk()?);
        Ok(())
    }

    #[test]
    fn first_save_normalizes_the_parent_before_checking_external_edits() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let child = tmp.path().join("child");
        fs::create_dir(&child)?;
        let path = child.join("../new.ipynb");
        let mut doc = Document::blank();
        doc.origin = Some(Document::blank().save(path.clone())?);
        assert_eq!(doc.origin.as_ref().unwrap().path, path.canonicalize()?);
        fs::write(&path, "external edit")?;
        assert!(doc.save(path.clone()).is_err());
        assert_eq!(fs::read_to_string(path)?, "external edit");
        Ok(())
    }

    #[cfg(unix)]
    #[test]
    fn saving_through_a_symlink_never_overwrites_external_changes() -> Result<()> {
        use std::os::unix::fs::symlink;
        let tmp = tempfile::tempdir()?;
        let alias = tmp.path().join("alias");
        symlink(tmp.path(), &alias)?;
        let path = alias.join("new.ipynb");
        let mut doc = Document::blank();
        doc.origin = Some(Document::blank().save(path.clone())?);
        let real = path.canonicalize()?;
        let mut original = Document::open(&real)?;
        original.cells[0].edit("local edit");
        fs::write(&real, "external edit")?;
        assert!(doc.save(path).is_err());
        assert_eq!(fs::read_to_string(&real)?, "external edit");

        let other = tmp.path().join("other.ipynb");
        fs::rename(&real, &other)?;
        symlink(&other, &real)?;
        assert!(original.save(real).is_err());
        assert_eq!(fs::read_to_string(other)?, "external edit");
        Ok(())
    }

    #[test]
    fn refuses_external_changes_and_invalid_files() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let path = tmp.path().join("sample.ipynb");
        Document::blank().save(path.clone())?;
        let doc = Document::open(&path)?;
        fs::write(&path, "external change")?;
        assert!(doc.save(path.clone()).is_err());
        assert_eq!(fs::read_to_string(&path)?, "external change");
        assert!(Document::open(&path).is_err());
        Ok(())
    }

    #[test]
    fn snapshots_are_isolated_from_live_edits_and_stream_updates() -> Result<()> {
        let mut doc = Document::blank();
        let chunk = |text: &str| {
            Output::new(json!({
                "output_type": "stream", "name": "stdout", "text": text
            }))
        };
        let mut live = doc.cells.pop().unwrap();
        live.edit("before");
        live.append_output(chunk("one"));
        doc.cells.push(live.snapshot());
        assert!(Arc::ptr_eq(
            &live.shared_source(),
            &doc.cells[0].shared_source()
        ));
        assert!(!doc.cells[0].undo());
        live.edit("after");
        live.append_output(chunk("two"));
        let saved: Value = serde_json::from_slice(&doc.encode()?)?;
        assert_eq!(saved["cells"][0]["source"], "before");
        assert_eq!(saved["cells"][0]["outputs"][0]["text"], "one");
        assert_eq!(live.outputs[0].0["text"], "onetwo");
        assert!(live.undo());
        assert_eq!(live.source(), "before");
        Ok(())
    }

    #[test]
    fn large_saved_and_reopened_snapshots_detect_whitespace_edits() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let path = tmp.path().join("large.ipynb");
        let mut doc = Document::blank();
        let text = "🪐\r\n".repeat(200_000);
        doc.cells[0].append_output(Output::new(json!({
            "output_type": "stream", "name": "stdout", "text": text
        })));
        let saved = doc.save(path.clone())?;
        let reopened = Document::open(&path)?;
        assert_eq!(reopened.cells[0].outputs[0].0["text"], text);
        assert!(saved.matches_disk()?);
        assert!(reopened.origin.as_ref().unwrap().matches_disk()?);
        let mut bytes = fs::read(&path)?;
        assert_eq!(bytes.last(), Some(&b'\n'));
        *bytes.last_mut().unwrap() = b' ';
        fs::write(&path, &bytes)?;
        assert!(!saved.matches_disk()?);
        assert!(reopened.save(path.clone()).is_err());
        assert_eq!(fs::read(path)?, bytes);
        Ok(())
    }

    #[test]
    fn detects_equal_length_external_edits_past_the_first_block() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let path = tmp.path().join("long.ipynb");
        let mut doc = Document::blank();
        doc.cells[0].edit(&"a".repeat(100_000));
        doc.save(path.clone())?;
        let doc = Document::open(&path)?;
        let mut external = fs::read(&path)?;
        external[90_000] = b'b';
        fs::write(&path, &external)?;
        assert!(doc.save(path.clone()).is_err());
        assert_eq!(fs::read(&path)?, external);
        Ok(())
    }
}
