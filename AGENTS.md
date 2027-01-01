# Working on Marius

- Read [ARCHITECTURE.md](ARCHITECTURE.md) before changing ownership or dependencies.
- Write repository documentation and code comments in English.
- Keep only agreed, lasting design rules in ARCHITECTURE.md.
- Update AGENTS.md when the development workflow changes.
- Use the Rust toolchain and Cargo.lock. Keep all NSH packages on the same release. The desktop backend is selected by Cargo for the host OS.
- Keep build products under `target/`. Do not commit local bundles, screenshots, generated reports or machine-specific settings.

## Development

- Stage the pinned editor helpers once with `uv pip install --no-config --only-binary :all: --no-deps --target target/editor-tools -r packaging/editor-tools.txt` before running from source or testing Python integration. Repeat when the pins change. The macOS packaging script stages them automatically.
- Run the desktop app with `cargo run --locked`. Use `cargo run --locked --release` for interactive performance checks.
- Run `cargo fmt --check`, `cargo clippy --locked --all-targets -- -D warnings` and `cargo test --locked` before handing off code changes.
- Add model tests beside the behavior they cover. Use the shared NSH headless harness in `src/ui/tests.rs` and add regression cases by feature under `src/ui/tests/`. Keep focus, shortcut and composition tests in `src/ui/tests/input.rs`.
- Check native menu changes in the desktop app and cover file shortcuts and the Linux popup in headless tests. Check both appearances when changing colors.
- For changes to focus, shortcuts or composition, also exercise the native desktop app. Distinguish simulated input from physical IME behavior when reporting results.
- For kernel, file-format or Python tooling changes, run the opt-in integration suite below. It starts loopback kernels and an authenticated Jupyter Server, runs ty and Ruff, and checks uv provisioning in a temporary directory. Package downloads may require network access. The full UI round trip uses a Unix virtual environment layout.
- Verify interactive charts on a desktop with a working WebView. Headless tests can validate the data boundary but cannot exercise the platform renderer.
- Build the local macOS application with `sh packaging/macos/build.sh`. Keep packaging inputs under `packaging/`.
- Build the Linux or Windows archive with `bash packaging/portable/build.sh` and check it with `bash packaging/portable/test.sh <archive>`. CI does both on every pull request.
- For Quick Look changes, run `sh packaging/macos/quicklook/test.sh` on macOS and [check the packaged preview](docs/build.md#quick-look) with a synthetic notebook.
- CI builds and tests on Linux, macOS and Windows. It runs formatting and Clippy on macOS and the Python integration suite on Linux, excluding timing measurements and optional project checkers.
- Follow the [release instructions](docs/build.md#release) for stable version tags. The release workflow generates `Casks/marius.rb` on `main` from published assets. Edit `packaging/macos/update-cask.rb` to change the cask.

## Integration tests

Stage the editor helpers as above. Use a trusted Python 3.12 virtual environment. The following commands create
an isolated test environment under the build directory on macOS or Linux.

```sh
uv venv --no-project --python 3.12 target/integration
uv pip install --python target/integration/bin/python ipykernel matplotlib nbformat pandas plotly ty ruff ipywidgets tqdm jupyter-server
MARIUS_TEST_PYTHON="$PWD/target/integration/bin/python" cargo test --locked -- --ignored --test-threads=1
```

To measure headless input and time to diagnostics on synthetic notebooks of
100, 1,000 and 5,000 cells, run
`cargo test --locked notebook_analysis_timings -- --ignored --nocapture`.
Compare runs with the same build profile. The test measures diagnostics
after an immediate edit and separately from opening a saved notebook with
an error in the last cell. The edit measurement includes the typing delay
and can overlap with completion. The fresh open includes file loading,
tool discovery and language server startup without a typing delay.

For focused release measurements, run
`cargo test --locked --release <name> -- --ignored --nocapture --test-threads=1`
with one of these test names at a time.

- `notebook_sync_analysis_timings` measures ty diagnostics after inserting,
  editing and removing cells, plus a completion request, over four cycles
  on 5,000 code cells. Removal also restores the first cell's source.
- `ruff_input_analysis_timings` measures serialization of 5,000 cells without
  starting Ruff. It reports the median of 31 samples.
- `outline_typing_analysis_timings` measures 60 simulated keystrokes with a
  pinned outline and Python analysis disabled. It reports the median and
  95th percentile at 100, 1,000 and 5,000 cells.

For a more realistic workload on macOS or Linux, use the integration
environment above and run

```sh
MARIUS_TEST_PYTHON="$PWD/target/integration/bin/python" cargo test --locked --release pandas_analysis_timings -- --ignored --nocapture
```

The test opens generated sales notebooks with pandas joins, NumPy data,
Matplotlib plotting and per-product time series. Sizes include Markdown.
Each run starts a new language server per notebook. The headless UI times
opening through the first type error, three edits through updated diagnostics
(including the typing delay), and typed prefixes through visible completion
items. It requests `groupby` again after the other queries to measure reuse.
A second fresh open measures `pd.DataFr` immediately after diagnostics.
Compare time to the first selectable item (`immediate`) with time to
the full response (`full`). A third open measures typing as soon as the
tools are enabled (`during-open`) and accepting the first item. Keep
these results separate from the query after `groupby`. Earlier requests
and background analysis can populate ty's module cache.
The test does not start a kernel or execute cells. Compare several runs on
the same machine with the same Python packages.

To exercise the optional project adapters, set `MARIUS_TEST_CHECKERS` to
a trusted Python executable and make `pyright-langserver`, `mypy` and
`pylint` available beside it or on PATH. Run the ignored
`configured_checkers` test with this variable set.

On Windows, use `Scripts/python.exe` in the virtual environment and set
`MARIUS_TEST_PYTHON` to its absolute path before running Cargo.

- Use local fixtures for network tests. Keep tokens and real notebook contents out of tests and build artifacts.
- For ACP or MCP changes, run the [agent connection probe](tests/agent_probe/README.md). The external agents are opt-in and use a scripted local model.
- Test kernelspec argument expansion separately from execution with an installed language runtime. Report which kernels and platforms actually ran.
- Exercise interactive controls with a pointer on the desktop and verify a kernel-side callback after the cell goes idle.
