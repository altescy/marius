//! Incremental LSP notebook updates. Moving a cell preserves its text document.
use super::{CellDiagnostics, CellId, Source};
use anyhow::Result;
use serde_json::{Value, json};
use std::{collections::HashMap, sync::Arc};
use url::Url;

// Compare identities only. A text edit does not replace a cell.
fn unchanged_edges(old: &Source, new: &Source) -> (usize, usize) {
    let start = old
        .0
        .iter()
        .zip(&new.0)
        .take_while(|(a, b)| a.0 == b.0)
        .count();
    let end = old.0[start..]
        .iter()
        .rev()
        .zip(new.0[start..].iter().rev())
        .take_while(|(a, b)| a.0 == b.0)
        .count();
    (start, end)
}

pub(super) fn update(
    notebook: &Url,
    version: u32,
    old: &Source,
    current: &Source,
    published: &mut HashMap<String, CellDiagnostics>,
) -> Result<Option<Value>> {
    let (start, end) = unchanged_edges(old, current);
    let old = &old.0;
    let current = &current.0;
    let removed = &old[start..old.len() - end];
    let inserted = start..current.len() - end;
    let mut displaced: HashMap<_, _> = removed.iter().map(|(id, text)| (*id, text)).collect();

    let cell_uri = |id: CellId| notebook.join(&format!("marius-cell-{}.py", id.0));
    let mut cells = Vec::with_capacity(inserted.len());
    let mut opened = Vec::new();
    let mut edits = Vec::new();
    for (index, (id, text)) in current.iter().enumerate() {
        // Coalesced edits can change the text anywhere, including in a moved cell.
        let previous = if index < start {
            &old[index].1
        } else if index >= inserted.end {
            &old[old.len() - (current.len() - index)].1
        } else {
            let uri = cell_uri(*id)?;
            cells.push(json!({"kind":2,"document":uri.as_str()}));
            let Some(previous) = displaced.remove(id) else {
                published.insert(uri.to_string(), CellDiagnostics::new(version));
                opened.push(json!({"uri":uri.as_str(),"languageId":"python","version":version,"text":**text}));
                continue;
            };
            previous
        };
        if !Arc::ptr_eq(text, previous) && text != previous {
            let uri = cell_uri(*id)?;
            published.insert(uri.to_string(), CellDiagnostics::new(version));
            edits.push(json!({"document":{"uri":uri.as_str(),"version":version},"changes":[{"text":**text}]}));
        }
    }
    let structural = !removed.is_empty() || !inserted.is_empty();
    if !structural && edits.is_empty() {
        return Ok(None);
    }
    // A single edit can affect diagnostics in unchanged documents.
    for cell in published.values_mut() {
        cell.items = None;
    }
    let mut update = json!({
        "jsonrpc": "2.0", "method": "notebookDocument/didChange",
        "params": {
            "notebookDocument": {"uri": notebook.as_str(), "version": version},
            "change": {"cells": {}}
        }
    });
    let change = &mut update["params"]["change"]["cells"];
    if structural {
        let mut structure = json!({"array":{"start":start,"deleteCount":removed.len()}});
        // Move large arrays into the message instead of cloning through json!.
        structure["array"]["cells"] = Value::Array(cells);
        if !opened.is_empty() {
            structure["didOpen"] = Value::Array(opened);
        }
        if !displaced.is_empty() {
            let mut closed = Vec::with_capacity(displaced.len());
            for id in displaced.into_keys() {
                let uri = cell_uri(id)?;
                published.remove(uri.as_str());
                closed.push(json!({"uri":uri.as_str()}));
            }
            structure["didClose"] = Value::Array(closed);
        }
        change["structure"] = structure;
    }
    if !edits.is_empty() {
        change["textContent"] = Value::Array(edits);
    }
    Ok(Some(update))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::python::{Server, Tools};

    fn source(cells: &[(u64, &str)]) -> Source {
        Source(
            cells
                .iter()
                .map(|(id, text)| (CellId(*id), Arc::new((*text).into())))
                .collect(),
        )
    }

    #[test]
    fn splice_keeps_surviving_documents_and_updates_edited_cells() {
        let notebook = Url::parse("file:///work/main.ipynb").unwrap();
        let uri = |id| format!("file:///work/marius-cell-{id}.py");
        let mut published = HashMap::new();
        let old = source(&[(1, "a"), (2, "b"), (3, "c"), (4, "d"), (5, "e")]);
        update(&notebook, 2, &Source::default(), &old, &mut published).unwrap();
        for cell in published.values_mut() {
            cell.items = Some(json!([]));
        }
        let new = source(&[(1, "a"), (4, "D"), (6, "f"), (2, "b"), (5, "E")]);
        let message = update(&notebook, 3, &old, &new, &mut published)
            .unwrap()
            .unwrap();
        assert_eq!(
            message["params"]["change"]["cells"],
            json!({
                "structure": {
                    "array": {"start":1, "deleteCount":3, "cells":[
                        {"kind":2, "document":uri(4)},
                        {"kind":2, "document":uri(6)},
                        {"kind":2, "document":uri(2)}
                    ]},
                    "didOpen":[{"uri":uri(6),"languageId":"python","version":3,"text":"f"}],
                    "didClose":[{"uri":uri(3)}]
                },
                "textContent":[
                    {"document":{"uri":uri(4),"version":3},"changes":[{"text":"D"}]},
                    {"document":{"uri":uri(5),"version":3},"changes":[{"text":"E"}]}
                ]
            })
        );
        assert_eq!(published.len(), 5);
        for (id, version) in [(1, 2), (2, 2), (4, 3), (5, 3), (6, 3)] {
            let cell = &published[&uri(id)];
            assert_eq!(cell.version, version);
            assert!(cell.items.is_none());
        }
    }

    #[test]
    fn identical_text_keeps_cached_diagnostics_and_edits_skip_structure() {
        let notebook = Url::parse("file:///work/main.ipynb").unwrap();
        let mut published = HashMap::new();
        let old = source(&[(1, "a")]);
        update(&notebook, 2, &Source::default(), &old, &mut published).unwrap();
        let cell = published.values_mut().next().unwrap();
        cell.items = Some(json!([]));
        assert!(
            update(&notebook, 3, &old, &source(&[(1, "a")]), &mut published)
                .unwrap()
                .is_none()
        );
        assert!(published.values().all(|cell| cell.items.is_some()));
        let message = update(&notebook, 4, &old, &source(&[(1, "b")]), &mut published)
            .unwrap()
            .unwrap();
        let cells = &message["params"]["change"]["cells"];
        assert!(cells.get("structure").is_none());
        assert_eq!(cells["textContent"][0]["changes"][0]["text"], "b");
    }

    #[tokio::test]
    #[ignore = "requires staged Marius editor tools"]
    async fn notebook_sync_analysis_timings() {
        use std::time::Instant;
        let tools = Tools::bundled(None).unwrap();
        let mut server = Server::default();
        let mut source = Source(
            (1..=5000)
                .map(|n| (CellId(n), Arc::new(format!("v{n} = {n}"))))
                .collect(),
        );
        source.0.last_mut().unwrap().1 = Arc::new("last: str = v1".into());
        let t = Instant::now();
        let reports = server.diagnostics(&tools, &source).await.unwrap();
        assert_eq!(reports.len(), 1);
        eprintln!("open {:?}", t.elapsed());
        for n in 1..=4 {
            let t = Instant::now();
            source
                .0
                .insert(1, (CellId(5000 + n), Arc::new(format!("a{n} = 0"))));
            let reports = server.diagnostics(&tools, &source).await.unwrap();
            assert_eq!(reports.len(), 1);
            eprintln!("insert {:?}", t.elapsed());
            let t = Instant::now();
            source.0[0].1 = Arc::new("v1 = 'ok'".into());
            assert!(
                server
                    .diagnostics(&tools, &source)
                    .await
                    .unwrap()
                    .is_empty()
            );
            eprintln!("edit {:?}", t.elapsed());
            let t = Instant::now();
            source.0[1].1 = Arc::new("v1.upp".into());
            let items = server
                .complete(&tools, &source, CellId(5000 + n), 0, 6)
                .await
                .unwrap();
            assert!(items.iter().any(|i| i.label == "upper"));
            eprintln!("complete {:?}", t.elapsed());
            source.0.remove(1);
            source.0[0].1 = Arc::new("v1 = 1".into());
            let t = Instant::now();
            assert_eq!(server.diagnostics(&tools, &source).await.unwrap().len(), 1);
            eprintln!("remove {:?}", t.elapsed());
        }
    }

    #[tokio::test]
    #[ignore = "requires staged Marius editor tools"]
    async fn sync_reorders_and_edits() {
        let tools = Tools::bundled(None).unwrap();
        let mut server = Server::default();
        let row = |n, s: &str| (CellId(n), Arc::new(s.to_owned()));
        let mut source = Source(vec![
            row(1, "a = 1"),
            row(2, "a = 'text'"),
            row(3, "b: str = a"),
        ]);
        let check = async |s: &mut Server, src: &Source| {
            s.diagnostics(&tools, src)
                .await
                .unwrap()
                .into_iter()
                .map(|d| d.cell)
                .collect::<Vec<_>>()
        };
        assert!(check(&mut server, &source).await.is_empty());
        source.0.swap(0, 1);
        assert_eq!(check(&mut server, &source).await, [CellId(3)]);
        source.0.swap(0, 1);
        source.0[1] = row(2, "a = 2");
        source.0[2] = row(3, "b: int = a");
        assert!(check(&mut server, &source).await.is_empty());
        source.0[0] = row(4, "c = '🪐'");
        source.0[1] = row(2, "a = c");
        assert_eq!(check(&mut server, &source).await, [CellId(3)]);
    }
}
