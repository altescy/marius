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

## Quick Look

The macOS build uses `xcrun swiftc` to compile a sandboxed Quick Look
extension and signs it before signing the app. Run
`sh packaging/macos/quicklook/test.sh` to test preview generation on macOS.

After building, launch `target/Marius.app` once so macOS can register the
extension. Use `pluginkit -mAv -i com.altescy.marius.quicklook` to check
which copy is registered. In Finder, select a synthetic notebook with a
heading, code, saved text output and a PNG figure, then press **Space**.
Check both appearances. You can also run `qlmanage -p path/to/sample.ipynb`.
Running the unbundled binary with Cargo does not install the extension.

## Release on macOS

Before the first release, make `altescy/marius` public so Homebrew can
fetch the tap and archives. The release workflow uses the built-in
`GITHUB_TOKEN` to publish releases and push the generated cask to `main`.
Check that your branch rules allow this push.

1. Set the stable version in `Cargo.toml`, update `Cargo.lock` with
   `cargo check`, and merge the changes into `main`. The macOS build
   reads both bundle version fields from Cargo.
2. Tag the release commit on `main` and push the tag. For example, for
   version `0.1.0` run `git tag v0.1.0` and `git push origin v0.1.0`.
3. Check the [Release workflow](../.github/workflows/release.yml). It runs
   CI and builds separate Apple Silicon and Intel archives. The tag must
   match the Cargo version. Once all checks pass, the workflow creates the
   GitHub release with both ZIPs and updates `Casks/marius.rb` on `main`
   with their SHA-256 digests.

If the cask push fails, rerun just the failed job. If branch protection
requires a pull request, run the following on a branch based on the latest
`main` and submit the generated cask for review.

```sh
tag=v0.1.0
gh api "repos/altescy/marius/releases/tags/$tag" | ruby packaging/macos/update-cask.rb "$tag"
ruby -c Casks/marius.rb
```
