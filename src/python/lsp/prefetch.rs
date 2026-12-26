use super::{CellId, Connection, Source, position_params};
use anyhow::Result;
use serde_json::Value;
use std::collections::HashSet;
use tokio::sync::oneshot;
use url::Url;

pub(super) struct Member<'a> {
    pub cell: CellId,
    pub line: u32,
    pub end: u32,
    alias: &'a str,
    label: &'a str,
}

// The first member completion on a module can take over 100 ms in ty.
// Use existing qualified names to warm its cache without changing the
// notebook or asking for every member. Only ty can confirm a match.
pub(super) fn targets(source: &Source) -> Vec<Member<'_>> {
    members(&source.0, |_, _| true)
}

fn members(
    cells: &[(CellId, std::sync::Arc<String>)],
    matches: impl Fn(&str, &str) -> bool,
) -> Vec<Member<'_>> {
    let mut imports = HashSet::new();
    let mut targets = Vec::new();
    let mut budget = 16 * 1024;
    let separator = |c: char| !c.is_alphanumeric() && c != '_';
    for (id, text) in cells.iter().take(32) {
        let text = &text[..text.floor_char_boundary(budget.min(text.len()))];
        budget -= text.len();
        for (line, code) in text.lines().enumerate() {
            // Recognize simple imports and skip quoted text and comments.
            // Missing a hint only defers work to the real completion.
            let code = code.split(['#', '\'', '"']).next().unwrap_or_default();
            if let Some(rest) = code.strip_prefix("import ") {
                let mut words = rest.split_whitespace();
                let name = match (words.next(), words.next(), words.next()) {
                    (Some(module), None, _) => module.split('.').next(),
                    (Some(_), Some("as"), alias) => alias,
                    _ => None,
                };
                if let Some(name) = name {
                    imports.insert(name);
                }
                continue;
            }
            for (dot, _) in code.match_indices('.') {
                let name = code[..dot].rsplit(separator).next().unwrap_or_default();
                let member = code[dot + 1..].split(separator).next().unwrap_or_default();
                if member.len() >= 3 && matches(name, member) && imports.remove(name) {
                    let column = code[..dot + 1 + member.len()].encode_utf16().count();
                    targets.push(Member {
                        cell: *id,
                        line: line as u32,
                        end: column as u32,
                        alias: name,
                        label: member,
                    });
                    if targets.len() == 2 {
                        return targets;
                    }
                }
            }
        }
    }
    targets
}

fn candidate(source: &Source, cell: CellId, line: u32, column: u32) -> Option<(Member<'_>, u32)> {
    let index = source.0.iter().position(|(id, _)| *id == cell)?;
    let code = source.0[index].1.lines().nth(line as usize)?;
    // Restrict the extra work to short, plain module accesses. Use the
    // start of each identifier so astral characters stay on UTF-16 boundaries.
    if column > 4096 {
        return None;
    }
    let units = code
        .encode_utf16()
        .take(column as usize)
        .collect::<Vec<_>>();
    if units.len() != column as usize {
        return None;
    }
    let before = String::from_utf16(&units).ok()?;
    let (receiver, prefix) = before.rsplit_once('.')?;
    let alias = receiver
        .rsplit(|c: char| !c.is_alphanumeric() && c != '_')
        .next()?;
    if alias.is_empty() || receiver.strip_suffix(alias)?.ends_with('.') {
        return None;
    }
    let target = members(&source.0[..index], |name, label| {
        name == alias && label.starts_with(prefix)
    })
    .into_iter()
    .next()?;
    let start = receiver.encode_utf16().count() - alias.encode_utf16().count();
    Some((target, start as u32))
}

// While ty is still indexing module members, ask it to verify a use in
// an earlier cell. Never display a name based on a text match alone.
pub(super) struct Preview {
    label: String,
    ids: [u64; 3],
    definitions: [Value; 3],
    sender: Option<oneshot::Sender<String>>,
}

impl Preview {
    pub(super) async fn start(
        connection: &mut Connection,
        source: &Source,
        cell: CellId,
        line: u32,
        column: u32,
        uri: &Url,
        sender: oneshot::Sender<String>,
    ) -> Result<Option<Self>> {
        let Some((target, receiver)) = candidate(source, cell, line, column) else {
            return Ok(None);
        };
        let prior = uri.join(&format!("marius-cell-{}.py", target.cell.0))?;
        let member = target.end - target.label.encode_utf16().count() as u32;
        let mut ids = [0; 3];
        for (id, params) in ids.iter_mut().zip([
            position_params(uri, line, receiver),
            position_params(
                &prior,
                target.line,
                member - 1 - target.alias.encode_utf16().count() as u32,
            ),
            position_params(&prior, target.line, member),
        ]) {
            *id = connection
                .start_request("textDocument/definition", params)
                .await?;
        }
        Ok(Some(Self {
            label: target.label.to_owned(),
            ids,
            definitions: Default::default(),
            sender: Some(sender),
        }))
    }

    pub(super) fn receive(&mut self, msg: &mut Value) {
        let Some(i) = self.ids.iter().position(|&id| msg["id"] == id) else {
            return;
        };
        let Some([location]) = msg["result"].as_array().map(Vec::as_slice) else {
            return;
        };
        if location["uri"].is_string() && location["range"].is_object() {
            self.definitions[i] = msg["result"][0].take();
        }
        // Both receivers must refer to the same definition, and the previous
        // member must have a unique definition of its own.
        if self.definitions.iter().all(|d| !d.is_null())
            && self.definitions[0] == self.definitions[1]
            && let Some(sender) = self.sender.take()
        {
            let _ = sender.send(std::mem::take(&mut self.label));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uses_existing_members_once_per_module_with_utf16_positions() {
        let source = Source(vec![
            (CellId(4), "import pandas as data\nimport math\nimport numpy as np".to_owned().into()),
            (CellId(9), "# data.ignored\ntext = 'math.ignored'\notherdata.Frame\n𝑥 = data.DataFrame()\ndata.merge()".to_owned().into()),
            (CellId(7), "math.sqrt(4)\nnp.arange(3)".to_owned().into()),
        ]);
        assert_eq!(
            targets(&source)
                .iter()
                .map(|m| (m.cell, m.line, m.end))
                .collect::<Vec<_>>(),
            [(CellId(9), 3, 19), (CellId(7), 0, 9)]
        );
    }

    #[test]
    fn matches_the_typed_member_in_prior_cells_only() {
        let source = Source(vec![
            (
                CellId(1),
                "import pandas as df\ndf.read_csv('file')\ndf.DataFrame()"
                    .to_owned()
                    .into(),
            ),
            (
                CellId(2),
                "𝑥 = df.DataF\nother.df.DataF\ndf.Ser".to_owned().into(),
            ),
            (CellId(3), "df.Series()".to_owned().into()),
        ]);
        let (found, column) = candidate(&source, CellId(2), 0, 13).unwrap();
        assert_eq!((found.label, found.line, column), ("DataFrame", 2, 5));
        assert!(candidate(&source, CellId(2), 1, 14).is_none());
        assert!(candidate(&source, CellId(2), 2, 6).is_none());
        assert!(candidate(&source, CellId(2), 0, 1).is_none());
    }

    #[test]
    fn preview_requires_matching_receivers_and_a_unique_member() {
        use serde_json::json;
        let module = json!({"uri":"file:///module.py","range":{}});
        let other = json!({"uri":"file:///other.py","range":{}});
        for (prior, member, expected) in [
            (json!([module]), json!([other]), true),
            (json!([other]), json!([other]), false),
            (json!([module]), json!(null), false),
            (json!([module]), json!([module, other]), false),
        ] {
            let (sender, mut rx) = oneshot::channel();
            let mut preview = Preview {
                label: "example".into(),
                ids: [1, 2, 3],
                definitions: Default::default(),
                sender: Some(sender),
            };
            preview.receive(&mut json!({"id":3,"result":member}));
            preview.receive(&mut json!({"id":2,"result":prior}));
            preview.receive(&mut json!({"id":4,"result":[module]}));
            assert!(rx.try_recv().is_err());
            preview.receive(&mut json!({"id":1,"result":[module]}));
            assert_eq!(rx.try_recv().ok().as_deref(), expected.then_some("example"));
        }
    }

    #[tokio::test]
    #[ignore = "requires staged Marius editor tools"]
    async fn a_rebound_import_does_not_offer_an_earlier_member() {
        use crate::python::{Server, Tools};
        let tools = Tools::bundled(None).unwrap();
        let source = Source(vec![
            (
                CellId(1),
                "import math as lib\nlib.sqrt(4)".to_owned().into(),
            ),
            (CellId(2), "import sys as lib\nlib.sq".to_owned().into()),
        ]);
        let (tx, mut rx) = oneshot::channel();
        let items = Server::default()
            .complete_with_preview(&tools, &source, CellId(2), 1, 6, Some(tx))
            .await
            .unwrap();
        assert!(rx.try_recv().is_err());
        assert!(items.iter().all(|item| item.label != "sqrt"));
    }

    #[test]
    fn skips_partial_access_and_limits_scanning_large_notebooks() {
        let text = format!("import math\nmath.\n# {}\nmath.sqrt(4)", "🪐".repeat(5000));
        let source = Source(vec![(CellId(1), text.into())]);
        assert!(targets(&source).is_empty());
    }
}
