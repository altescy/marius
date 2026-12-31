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
folder next to the application executable. Without a complete bundle,
Marius can [find external tools](guide.md#python-editing-tools) and asks for approval
before running them. Stage the pinned tools for integration tests.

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

## Portable archives for Linux and Windows

Run `bash packaging/portable/build.sh` on Linux, or from Git Bash on
Windows. It builds `target/Marius-linux-x86_64.tar.gz` or
`target/Marius-windows-x86_64.zip` for the host with the executable, the
pinned ty and Ruff helpers, and license files. Windows builds link the C
runtime statically. The Linux build needs at least the glibc version of
the build machine, so releases use Ubuntu 24.04, the oldest Ubuntu LTS
with the required GTK 4.14.

Pass an archive to `bash packaging/portable/test.sh` to extract it to a
temporary folder, run the bundled helpers and check that Marius starts.
On Linux this needs `xvfb-run`.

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

## Release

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
   CI, which also builds the Linux and Windows archives, and builds
   separate Apple Silicon and Intel archives for macOS. The tag must match
   the Cargo version. Once all checks pass, the workflow creates the GitHub
   release with all four archives and updates `Casks/marius.rb` on `main`
   with the SHA-256 digests of the macOS ZIPs.

If the cask push fails, rerun just the failed job. If branch protection
requires a pull request, run the following on a branch based on the latest
`main` and submit the generated cask for review.

```sh
tag=v0.1.0
gh api "repos/altescy/marius/releases/tags/$tag" | ruby packaging/macos/update-cask.rb "$tag"
ruby -c Casks/marius.rb
```
