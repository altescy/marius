use super::{Diagnostic, Source, Tools};
use anyhow::Result;
use serde::Serialize;
use serde_json::Value;
use std::process::Stdio;

async fn invoke(tools: &Tools, source: &str, lint: bool) -> Result<String> {
    let mut cmd = tools.command(&tools.ruff);
    #[cfg(windows)]
    cmd.creation_flags(0x08000000);
    if let Some(project) = &tools.project {
        cmd.current_dir(project);
    } else {
        cmd.arg("--isolated");
    }
    if lint {
        cmd.args(["check", "--no-fix", "--no-fix-only", "--output-format=json"]);
        if tools.project.is_none() {
            cmd.arg("--ignore=E402");
        }
    } else {
        cmd.arg("format");
    }
    cmd.args(["--no-cache", "--stdin-filename", "notebook.ipynb", "-"])
        .stdin(Stdio::piped());
    let result =
        super::checkers::run_checker(tools, &mut cmd, &tools.ruff, source, i32::from(lint)).await?;
    Ok(String::from_utf8(result.stdout)?)
}

// Serialize borrowed source directly. A JSON tree duplicates every cell's
// text and builds a separate object map per cell on each lint pass.
fn notebook<'a>(cells: impl Iterator<Item = (u64, &'a str)>) -> Result<String> {
    #[derive(Serialize)]
    struct Metadata {}

    #[derive(Serialize)]
    struct Cell<'a> {
        cell_type: &'static str,
        id: String,
        metadata: Metadata,
        execution_count: Option<u32>,
        outputs: [Value; 0],
        source: &'a str,
    }

    #[derive(Serialize)]
    struct Notebook<'a> {
        nbformat: u8,
        nbformat_minor: u8,
        metadata: Metadata,
        cells: Vec<Cell<'a>>,
    }

    let cells = cells
        .map(|(id, source)| Cell {
            cell_type: "code",
            id: id.to_string(),
            metadata: Metadata {},
            execution_count: None,
            outputs: [],
            source,
        })
        .collect();
    Ok(serde_json::to_string(&Notebook {
        nbformat: 4,
        nbformat_minor: 5,
        metadata: Metadata {},
        cells,
    })?)
}

pub async fn format(tools: &Tools, source: &str) -> Result<String> {
    // Notebook mode preserves IPython syntax and output-suppressing semicolons.
    let input = notebook(std::iter::once((1, source)))?;
    let result: Value = serde_json::from_str(&invoke(tools, &input, false).await?)?;
    let mut formatted = crate::notebook::multiline(&result["cells"][0]["source"])
        .ok_or_else(|| anyhow::anyhow!("Ruff returned no formatted cell"))?;
    if source.ends_with('\n') && !formatted.ends_with('\n') {
        formatted.push_str(if source.ends_with("\r\n") {
            "\r\n"
        } else {
            "\n"
        });
    }
    Ok(formatted)
}

pub async fn check(tools: &Tools, source: &Source) -> Result<Vec<Diagnostic>> {
    let input = notebook(source.0.iter().map(|(id, text)| (id.0, text.as_str())))?;
    let output = invoke(tools, &input, true).await?;
    let items: Vec<Value> = serde_json::from_str(&output)?;
    let mut lines = std::collections::HashMap::new();
    // Ruff counts Unicode scalar values. NSH positions use UTF-16 code units.
    Ok(items
        .iter()
        .filter_map(|item| {
            let index = item["cell"].as_u64()?.checked_sub(1)? as usize;
            let (cell, text) = source.0.get(index)?;
            let lines = lines
                .entry(*cell)
                .or_insert_with(|| text.split('\n').collect::<Vec<_>>());
            let position = |p: &Value| {
                let line = (p["row"].as_u64()? as u32).checked_sub(1)?;
                let col = (p["column"].as_u64()? as usize).checked_sub(1)?;
                let units: usize = lines
                    .get(line as usize)?
                    .chars()
                    .take(col)
                    .map(char::len_utf16)
                    .sum();
                Some((line, units as u32))
            };
            Some(Diagnostic {
                cell: *cell,
                source: "Ruff",
                error: item["code"] == "invalid-syntax",
                start: position(&item["location"])?,
                end: position(&item["end_location"])?,
                message: format!(
                    "{}  {}",
                    item["code"].as_str().unwrap_or("Ruff"),
                    item["message"].as_str()?
                ),
            })
        })
        .collect())
}

#[test]
fn ruff_notebook_preserves_cell_ids_and_source() {
    use serde_json::json;
    let text = "%time print(\"🪐\")\r\n";
    let input = notebook([(42, text), (7, "")].into_iter()).unwrap();
    assert_eq!(
        serde_json::from_str::<Value>(&input).unwrap(),
        json!({
            "nbformat":4, "nbformat_minor":5, "metadata":{},
            "cells":[
                {"cell_type":"code","id":"42","metadata":{},"execution_count":null,"outputs":[],"source":text},
                {"cell_type":"code","id":"7","metadata":{},"execution_count":null,"outputs":[],"source":""}
            ]
        })
    );
}

#[test]
#[ignore = "measures Ruff input serialization"]
fn ruff_input_analysis_timings() {
    let cells: Vec<_> = (1..=5000)
        .map(|id| {
            (
                id,
                format!("total{id} = df.groupby('region')['sales'].sum()\nprint(total{id})"),
            )
        })
        .collect();
    let mut samples = Vec::new();
    for _ in 0..31 {
        let t = std::time::Instant::now();
        std::hint::black_box(
            notebook(cells.iter().map(|(id, text)| (*id, text.as_str()))).unwrap(),
        );
        samples.push(t.elapsed());
    }
    samples.sort_unstable();
    eprintln!("5000 cells Ruff input: median {:?}", samples[15]);
}
