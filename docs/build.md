# Run Marius from source

Install Rust and the [Native Shell desktop prerequisites](https://nsh.dev/docs/installation/)
for your operating system. See `rust-version` in [Cargo.toml](../Cargo.toml)
for the minimum Rust version. Use [uv](https://docs.astral.sh/uv/) to stage
the pinned ty and Ruff executables for local builds. Run this once and
repeat when `packaging/editor-tools.txt` changes. It leaves the project's
Python environment untouched.

```sh
uv pip install --no-config --only-binary :all: --no-deps --target target/editor-tools -r packaging/editor-tools.txt
```

The macOS packaging script runs this step automatically and bundles both
tools. For a standalone binary, put the two executables in an `editor-tools`
folder next to the application executable.

On Windows, development builds also look in `target/editor-tools/Scripts`
and `target/editor-tools/bin`. For a standalone build, place
`editor-tools/ty.exe` and `editor-tools/ruff.exe` beside `marius.exe`.
For optional Pyright support, install Node.js and Pyright in the project
or on PATH. On Windows, Marius checks for `pyright-langserver.exe` and
then the npm `pyright-langserver.cmd` launcher in each search directory,
including the project's `node_modules/.bin`. Check the launcher path in
the approval dialog.

From the repository root, start with a blank notebook.

```sh
cargo run --locked --release
```

To open an existing notebook, pass its path after `--`.

```sh
cargo run --locked --release -- analysis.ipynb
```

On macOS, run `sh packaging/macos/build.sh` to build `target/Marius.app`.
You can then open notebooks from Finder using **Open With**.

See the [user guide](guide.md) to run your first cell. For development,
see the [design principles](../ARCHITECTURE.md) and
[development and test instructions](../AGENTS.md).
