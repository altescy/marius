mod approval;
mod checkers;
mod environment;
mod lsp;
mod ruff;
mod tools;

pub use approval::Approval;
pub use checkers::{lint, mypy};
pub use environment::{PACKAGES, create};
pub use lsp::{Completion, Server};
pub use ruff::format;
pub use tools::{ConsentChanged, Discovery, Project, ToolPreference, Tools};

use crate::notebook::CellId;
use std::sync::Arc;

fn executable(name: &str) -> String {
    format!("{name}{}", std::env::consts::EXE_SUFFIX)
}

#[derive(Clone, Default)]
pub struct Source(pub Vec<(crate::notebook::CellId, Arc<String>)>);

impl Source {
    fn flat(&self) -> (String, LineMap) {
        let mut text = String::new();
        let mut starts = Vec::with_capacity(self.0.len());
        let mut line = 0;
        for (id, cell) in &self.0 {
            if !starts.is_empty() {
                text.push('\n');
                line += 1;
            }
            starts.push((line, *id));
            text.push_str(cell);
            line += cell.bytes().filter(|&c| c == b'\n').count() as u32;
        }
        (text, LineMap { starts, last: line })
    }
}

type Position = (u32, u32);
type CellRange = (CellId, Position, Position);

struct LineMap {
    starts: Vec<(u32, CellId)>,
    last: u32,
}

impl LineMap {
    fn position(&self, (line, column): (u32, u32)) -> Option<(CellId, (u32, u32))> {
        if line > self.last {
            return None;
        }
        let index = self
            .starts
            .partition_point(|(start, _)| *start <= line)
            .checked_sub(1)?;
        let (start, id) = self.starts[index];
        Some((id, (line - start, column)))
    }

    fn localize(&self, start: (u32, u32), end: (u32, u32)) -> Option<CellRange> {
        let (id, start) = self.position(start)?;
        let end = self
            .position(end)
            .filter(|(cell, _)| *cell == id)
            .map_or(start, |(_, pos)| pos.max(start));
        Some((id, start, end))
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct Diagnostic {
    pub cell: CellId,
    pub start: (u32, u32),
    pub end: (u32, u32),
    pub message: String,
    pub source: &'static str,
    pub error: bool,
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn joined_ranges_preserve_empty_and_trailing_lines() {
        let source = Source(vec![
            (CellId(7), Arc::new("a\n".into())),
            (CellId(8), Arc::new("".into())),
            (CellId(4), Arc::new("b\nc".into())),
        ]);
        let (text, map) = source.flat();
        assert_eq!(text, "a\n\n\nb\nc");
        assert_eq!(map.position((2, 0)), Some((CellId(8), (0, 0))));
        assert_eq!(
            map.localize((3, 0), (4, 1)),
            Some((CellId(4), (0, 0), (1, 1)))
        );
        assert_eq!(
            map.localize((0, 1), (3, 0)),
            Some((CellId(7), (0, 1), (0, 1)))
        );
        assert_eq!(map.position((5, 0)), None);
    }

    fn sample(s: &str) -> Source {
        Source(vec![(crate::notebook::CellId(1), Arc::new(s.to_owned()))])
    }

    #[tokio::test]
    #[ignore = "requires MARIUS_TEST_PYTHON with ty and ruff"]
    async fn completion_lint_and_format() {
        let path = std::env::var_os("MARIUS_TEST_PYTHON").unwrap();
        let tools = Tools::new(Path::new(&path));
        tools.validate().unwrap();
        let mut server = Server::default();
        for (source, label) in [
            ("s='hello'\ns.", "upper"),
            ("s=[]\ns.", "append"),
            ("import pandas as s\ns.", "DataFrame"),
        ] {
            let items = server
                .complete(&tools, &sample(source), CellId(1), 1, 2)
                .await
                .unwrap();
            assert!(items.iter().any(|s| s.label == label), "{items:?}");
        }
        assert_eq!(format(&tools, "x=  1").await.unwrap(), "x = 1");
        let issues = lint(&tools, &sample("a = 1\nprint('🪐', a, unknown)"))
            .await
            .unwrap();
        assert_eq!(issues.len(), 1);
        assert_eq!(issues[0].start, (1, 15));
    }

    fn cross_cell(current: &str) -> Source {
        let mut doc = sample("def twice(x: int) -> int:\n    return x * 2");
        doc.0
            .push((crate::notebook::CellId(2), Arc::new(current.to_owned())));
        doc
    }

    #[tokio::test]
    #[ignore = "requires staged Marius tools"]
    async fn bundled_tools_without_project_install() {
        let tools = Tools::bundled(None).unwrap();
        let mut server = Server::default();
        for (input, expected) in [
            ("21*2;", "21 * 2;"),
            ("df;", "df;"),
            ("a=1\nb=2\n", "a = 1\nb = 2\n"),
            ("%%time\nx=   1", "%%time\nx = 1"),
        ] {
            assert_eq!(format(&tools, input).await.unwrap(), expected);
        }
        let bad = cross_cell("print('🪐', twice('abc'))");
        let items = server.diagnostics(&tools, &bad).await.unwrap();
        assert_eq!(items.len(), 1, "{items:?}");
        assert_eq!(items[0].start, (0, 18));
        assert!(items[0].error);
        let mut corrected = bad.clone();
        corrected.0[0].1 = Arc::new("def twice(x: str) -> str:\n    return x * 2".to_owned());
        assert!(
            server
                .diagnostics(&tools, &corrected)
                .await
                .unwrap()
                .is_empty()
        );
        let fixed = cross_cell("twice(1)");
        assert!(server.diagnostics(&tools, &fixed).await.unwrap().is_empty());
        let items = server
            .complete(&tools, &cross_cell("twice(1)."), CellId(2), 0, 9)
            .await
            .unwrap();
        assert!(
            items
                .iter()
                .any(|i| i.label == "bit_length" && i.detail.is_some())
        );
        assert!(
            !server
                .diagnostics(&tools, &sample("twice(1)"))
                .await
                .unwrap()
                .is_empty()
        );
        let lint = lint(&tools, &cross_cell("%time twice(1)\nprint('🪐', missing)"))
            .await
            .unwrap();
        assert_eq!(lint.len(), 1, "{lint:?}");
        assert_eq!(lint[0].start, (1, 12));
    }

    #[tokio::test]
    #[ignore = "optional project checkers on PATH"]
    async fn configured_checkers() {
        let Some(path) = std::env::var_os("MARIUS_TEST_CHECKERS") else {
            return;
        };
        let python = std::path::PathBuf::from(path);
        let dir = tempfile::tempdir().unwrap();
        let tools = Tools::bundled(Some(python)).unwrap();
        let config = dir.path().join("pyproject.toml");
        std::fs::write(&config, "[tool.pyright]\ntypeCheckingMode='basic'\n").unwrap();
        let project = Project::detect(dir.path())
            .unwrap()
            .configure(tools.clone())
            .unwrap();
        let mut server = Server::default();
        let mut bad = cross_cell("twice('abc')");
        bad.0
            .push((CellId(33), Arc::new("wrong: int = 'x'".into())));
        let items = server.diagnostics(&project, &bad).await.unwrap();
        assert!(
            items
                .iter()
                .any(|d| d.cell == CellId(33) && d.start.0 == 0 && d.error),
            "{items:?}"
        );
        assert!(
            items
                .iter()
                .any(|d| d.source == "Pyright" && d.cell == CellId(2) && d.start.0 == 0 && d.error),
            "{items:?}"
        );
        assert!(
            server
                .complete(&project, &cross_cell("twice(1)."), CellId(2), 0, 9)
                .await
                .unwrap()
                .iter()
                .any(|i| i.label == "bit_length")
        );
        assert!(
            server
                .diagnostics(&project, &cross_cell("twice(1)"))
                .await
                .unwrap()
                .is_empty()
        );
        std::fs::write(config, "[tool.mypy]\n[tool.pylint.main]\n").unwrap();
        let project = Project::detect(dir.path())
            .unwrap()
            .configure(tools)
            .unwrap();
        let items = mypy(&project, &bad).await.unwrap().unwrap();
        for cell in [CellId(2), CellId(33)] {
            assert!(
                items
                    .iter()
                    .any(|d| d.cell == cell && d.error && d.start.0 == 0),
                "{items:?}"
            );
        }
        for code in ["a =", "%time x"] {
            let errors = mypy(&project, &cross_cell(code)).await.unwrap().unwrap();
            assert!(
                errors
                    .iter()
                    .any(|d| d.cell == CellId(2) && d.error && d.message.starts_with("syntax  ")),
                "{errors:?}"
            );
        }
        let unicode = cross_cell("print('あ', missing)\nprint('🪐', missing)");
        let errors = mypy(&project, &unicode).await.unwrap().unwrap();
        for (line, start) in [(0, 11), (1, 12)] {
            assert!(
                errors.iter().any(|d| d.cell == CellId(2)
                    && d.start == (line, start)
                    && d.end == (line, start + 7)),
                "{errors:?}"
            );
        }
        let items = lint(&project, &cross_cell("print('🪐', missing)"))
            .await
            .unwrap();
        assert!(
            items.iter().any(|d| d.error && d.start == (0, 12)),
            "{items:?}"
        );
    }
}
