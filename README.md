# 🔭  Marius

Marius is a native desktop editor for Jupyter notebooks on macOS, Windows
and Linux. Open a local `.ipynb` file, read its saved results and edit
cells without installing Python or starting a Jupyter server. When you're
ready to run code, connect to a local or remote kernel.

[macOS](#install-on-macos) · [Windows](#install-on-windows) ·
[Linux](#install-on-linux) · [Get started](#get-started) ·
[User guide](docs/guide.md)

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/marius-dark.png">
  <img src="docs/images/marius-light.png" alt="Marius on macOS showing a Python notebook with a stacked area chart of bike rentals and a table of peak times by neighborhood.">
</picture>

## Features

- **Navigate long notebooks.** Pin the [table of contents](docs/guide.md#navigate-with-the-table-of-contents)
  to jump between Markdown headings and see which section you're reading.
  Press **Esc** to preview Markdown with inline math and display equations.
- **Python autocomplete, linting, type checking and formatting** work
  without a running kernel. Marius bundles ty and Ruff by default and
  can use [your project's settings](docs/guide.md#use-a-projects-settings)
  for Pyright (autocomplete and type checking), mypy (type checking)
  and Pylint (linting).
- **[Ask an agent about a notebook](docs/guide.md#work-with-an-agent).**
  Connect OpenCode or Codex, review cell edits and approve individual runs.
  Use the cells in the open window, including unsaved changes.
- **Choose where code runs.** Use an existing Python environment, create
  one with uv or select an installed Jupyter kernel such as Julia or R.
  Connect to a [Jupyter Server](docs/guide.md#jupyter-server) to run code
  remotely while keeping the notebook file on your computer.
- **Run just the cells you need.** Run a single cell, all cells above or
  below it, or the whole notebook. A pencil beside a result tells you
  when you've edited the code since it ran.
- **[Explore results](docs/guide.md#explore-results).**
  Sort and filter DataFrame output, expand nested JSON, zoom in on figures
  and interact with Plotly charts. Play embedded audio and video inline.
- **Try different inputs.** Use `ipywidgets` sliders and dropdowns to
  change parameters and see a live Python calculation update.

## Install on macOS

Install Marius on macOS 14 or later (Apple Silicon or Intel) with Homebrew.

```sh
brew tap altescy/marius https://github.com/altescy/marius
brew install --cask altescy/marius/marius
```

To update, run `brew upgrade --cask altescy/marius/marius`.

Releases use an ad hoc signature and are not notarized by Apple. macOS may
block the first launch. If you trust the download, follow
[Apple's instructions for opening an app from an unidentified developer](https://support.apple.com/en-us/102445).

On first launch, Marius asks if you want it to open `.ipynb` files by
default, unless it already does. To change this later, select a notebook
in Finder, choose **File > Get Info**, select an app under **Open with**,
then click **Change All**.

With Marius v0.3.0 or later, launch the app once, then select an
`.ipynb` file in Finder and press **Space** to preview Markdown, code,
saved text output and PNG images.
Quick Look never runs cells or loads external images. It limits previews
to files up to 16 MiB and may shorten long cells or omit large images.

## Install on Windows

Starting with v0.3.0, download
`Marius-windows-x86_64.zip` from the
[releases page](https://github.com/altescy/marius/releases). Extract the
whole archive and run `marius.exe`. Keep the `editor-tools` folder beside it.

The executable is not signed, so Windows may show a SmartScreen warning on
first launch. If you trust the download, choose **More info > Run anyway**.
Interactive charts and web media use the
[WebView2 Runtime](https://developer.microsoft.com/microsoft-edge/webview2/),
which is included with Windows 11.

## Install on Linux

The Linux build is for x86_64 and needs glibc 2.39 and GTK 4.14 or later,
as in Ubuntu 24.04. Interactive charts and web media also need
WebKitGTK 6.0. On Ubuntu, install both with

```sh
sudo apt install libgtk-4-1 libwebkitgtk-6.0-4
```

Starting with v0.3.0, download
`Marius-linux-x86_64.tar.gz` from the
[releases page](https://github.com/altescy/marius/releases), then extract
and run it. Keep the `editor-tools` folder beside `marius`.

```sh
tar -xzf Marius-linux-x86_64.tar.gz
./Marius-linux-x86_64/marius
```

To update on Windows or Linux, replace the extracted folder with the one
from the new release.

## Get started

1. Launch Marius or [run it from source](docs/build.md).
2. Click the first cell to start writing or choose **Open Notebook…**.
3. To run code, [choose a kernel](docs/guide.md#choose-a-kernel) and press
   **Shift+Enter**. Only run code you trust.

The [user guide](docs/guide.md) covers setup, shortcuts and viewing results.

## License

Marius is licensed under the [MIT License](LICENSE).
