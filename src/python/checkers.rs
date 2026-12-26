use super::{Diagnostic, Source, Tools, ruff};
use anyhow::{Context, Result, ensure};
use serde_json::Value;
use std::{path::Path, process::Stdio, time::Duration};
use tokio::{io::AsyncWriteExt, time::timeout};

pub async fn lint(tools: &Tools, source: &Source) -> Result<Vec<Diagnostic>> {
    if let Some(program) = &tools.pylint {
        external(tools, source, program, true).await
    } else {
        ruff::check(tools, source).await
    }
}

pub async fn mypy(tools: &Tools, source: &Source) -> Result<Option<Vec<Diagnostic>>> {
    let Some(program) = &tools.mypy else {
        return Ok(None);
    };
    external(tools, source, program, false).await.map(Some)
}

pub(super) async fn run_checker(
    tools: &Tools,
    cmd: &mut tokio::process::Command,
    program: &Path,
    input: &str,
    max_status: i32,
) -> Result<std::process::Output> {
    tools.verify().await?;
    let mut child = cmd
        .kill_on_drop(true)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .with_context(|| format!("Could not start {}", program.display()))?;
    let stdin = child.stdin.take();
    let (written, output) = timeout(Duration::from_secs(15), async {
        let send = async {
            if let Some(mut writer) = stdin {
                writer.write_all(input.as_bytes()).await?;
            }
            std::io::Result::Ok(())
        };
        tokio::join!(send, child.wait_with_output())
    })
    .await
    .with_context(|| format!("{} timed out", program.display()))?;
    let output = output?;
    // A configuration error can close stdin before the whole notebook is
    // written. Prefer the checker's explanation over a broken pipe error.
    let stderr = &output.stderr[output.stderr.len().saturating_sub(4096)..];
    ensure!(
        output.status.code().is_some_and(|code| code <= max_status),
        "{} failed ({})\n{}",
        program.display(),
        output.status,
        String::from_utf8_lossy(stderr).trim()
    );
    written?;
    Ok(output)
}

async fn external(
    tools: &Tools,
    source: &Source,
    program: &Path,
    pylint: bool,
) -> Result<Vec<Diagnostic>> {
    let (text, lines_by_cell) = source.flat();
    let project = tools
        .project
        .as_ref()
        .context("Missing project directory")?;
    let command = || {
        let mut cmd = tools.command(program);
        #[cfg(windows)]
        cmd.creation_flags(0x08000000);
        cmd.current_dir(project);
        cmd
    };
    // Keep mypy's temporary input and cache outside the project and off the command line.
    let mut dir = tempfile::Builder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        dir.permissions(std::fs::Permissions::from_mode(0o700));
    }
    let temp = dir.tempdir()?;
    let input = temp.path().join("notebook.py");
    let items: Vec<Value> = if pylint {
        let mut cmd = command();
        cmd.args([
            "--persistent=no",
            "--output-format=json2",
            "--from-stdin",
            "notebook.py",
        ])
        .stdin(Stdio::piped());
        // Pylint encodes findings as a bitmask. Bit 32 indicates a usage error.
        let output = run_checker(tools, &mut cmd, program, &text, 31).await?;
        serde_json::from_value(serde_json::from_slice::<Value>(&output.stdout)?["messages"].take())?
    } else {
        std::fs::write(&input, &text)?;
        let mypy = || {
            let mut cmd = command();
            cmd.args(["--output", "json", "--cache-dir"])
                .arg(temp.path().join("cache"));
            if let Some(python) = &tools.python {
                cmd.arg("--python-executable").arg(python);
            }
            cmd.arg(&input).stdin(Stdio::null());
            cmd
        };
        let mut cmd = mypy();
        // mypy 2.5's native parser misreports non-ASCII offsets. Use Python
        // AST byte offsets for these notebooks. Workers force native parsing.
        if !text.is_ascii() {
            cmd.arg("--no-native-parser").env("MYPY_NUM_WORKERS", "0");
        }
        let mut output = run_checker(tools, &mut cmd, program, "", 2).await?;
        if !text.is_ascii()
            && output.status.code() == Some(2)
            && String::from_utf8_lossy(&output.stderr)
                .contains("unrecognized arguments: --no-native-parser")
        {
            // Older versions already use Python's AST.
            output = run_checker(tools, &mut mypy(), program, "", 2).await?;
        }
        mypy_messages(
            &input,
            &output.stdout,
            &output.stderr,
            output.status.code() == Some(2),
        )
        .with_context(|| program.display().to_string())?
    };
    let lines: Vec<_> = text.split('\n').collect();
    Ok(items
        .iter()
        .filter_map(|item| {
            let syntax = !pylint && item["code"] == "syntax";
            let position = |row: &Value, col: &Value| {
                let line = (row.as_u64()? as u32).checked_sub(1)?;
                let s = lines.get(line as usize)?;
                let units = utf16_column(s, col.as_u64()? as usize, syntax);
                Some((line, units))
            };
            let start = position(&item["line"], &item["column"])?;
            let (name, code, level, end) = if pylint {
                (
                    "Pylint",
                    "messageId",
                    "type",
                    position(&item["endLine"], &item["endColumn"]),
                )
            } else {
                (
                    "mypy",
                    "code",
                    "severity",
                    position(&item["end_line"], &item["end_column"]),
                )
            };
            let (cell, start, end) = lines_by_cell.localize(start, end.unwrap_or(start))?;
            Some(Diagnostic {
                cell,
                start,
                end,
                source: name,
                error: matches!(item[level].as_str(), Some("error" | "fatal")),
                message: format!(
                    "{}  {}",
                    item[code].as_str().unwrap_or(name),
                    item["message"].as_str()?
                ),
            })
        })
        .collect())
}

fn utf16_column(line: &str, column: usize, syntax: bool) -> u32 {
    // SyntaxError.offset is one-based in characters. AST locations use
    // zero-based UTF-8 bytes, including Pylint's node locations.
    if syntax {
        line.chars()
            .take(column.saturating_sub(1))
            .map(char::len_utf16)
            .sum::<usize>() as u32
    } else {
        line[..line.floor_char_boundary(column)]
            .encode_utf16()
            .count() as u32
    }
}

fn mypy_messages(
    input: &Path,
    stdout: &[u8],
    stderr: &[u8],
    status_two: bool,
) -> Result<Vec<Value>> {
    let parsed = serde_json::Deserializer::from_slice(stdout)
        .into_iter::<Value>()
        .filter(|item| match item {
            Ok(item) => item["file"]
                .as_str()
                .is_some_and(|path| Path::new(path) == input),
            Err(_) => true,
        })
        .collect::<Result<Vec<_>, _>>();
    // Status 2 also covers command-line and configuration failures.
    if status_two {
        ensure!(
            parsed
                .as_ref()
                .is_ok_and(|items| items.iter().any(|item| item["code"] == "syntax"
                    && item["severity"] == "error"
                    && item["message"].is_string()
                    && item["line"].as_u64().is_some_and(|n| n > 0)
                    && item["column"].is_u64())),
            "mypy failed (exit status: 2)\n{}",
            String::from_utf8_lossy(&stderr[stderr.len().saturating_sub(4096)..]).trim()
        );
    }
    Ok(parsed?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_two_requires_a_syntax_diagnostic_for_the_input() {
        let input = Path::new("notebook.py");
        let valid = br#"{"file":"notebook.py","line":1,"column":4,"message":"Invalid syntax","severity":"error","code":"syntax"}"#;
        assert_eq!(mypy_messages(input, valid, b"", true).unwrap().len(), 1);
        assert!(mypy_messages(Path::new("other.py"), valid, b"", true).is_err());
        for invalid in [
            &b""[..],
            b"not JSON",
            br#"{"file":"notebook.py","code":"syntax"}"#,
        ] {
            let error = mypy_messages(input, invalid, b"bad configuration", true).unwrap_err();
            assert!(error.to_string().contains("bad configuration"));
        }
        assert!(mypy_messages(input, b"", b"", false).unwrap().is_empty());
    }

    #[test]
    fn byte_and_syntax_offsets_map_to_utf16() {
        let line = "print('あ🪐', missing)";
        let byte = line.find("missing").unwrap();
        assert_eq!(utf16_column(line, byte, false), 13);
        assert_eq!(utf16_column(line, byte + 7, false), 20);
        assert_eq!(utf16_column(line, 13, true), 13);
        assert_eq!(utf16_column("%time x", 1, true), 0);
        assert_eq!(utf16_column("a =", 4, true), 3);
    }
}
