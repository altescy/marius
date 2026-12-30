# 🔭  Marius

Marius is a native desktop editor for Jupyter notebooks on macOS, Windows
and Linux. You can open, edit and save local `.ipynb` files without Python
or a Jupyter server.

Combine code and Markdown in one notebook and run cells with a local or
remote Jupyter kernel. You can sort and filter tables, zoom in on figures
and interact with Plotly charts and widgets.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/marius-dark.png">
  <img src="docs/images/marius-light.png" alt="Marius on macOS showing a Python notebook with a stacked area chart of bike rentals and a table of peak times by neighborhood.">
</picture>

## Install on macOS

Starting with the first [release](https://github.com/altescy/marius/releases),
install Marius on macOS 14 or later (Apple Silicon or Intel) with Homebrew.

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

Once you've launched Marius, select an `.ipynb` file in Finder and press
**Space** to preview Markdown, code, saved text output and PNG images.
Quick Look never runs cells or loads external images. It limits previews
to files up to 16 MiB and may shorten long cells or omit large images.

## Get started

1. Launch Marius or [run it from source](docs/build.md).
2. Click the first cell to start writing or choose **Open Notebook…**.
3. To run code, [choose a kernel](docs/guide.md#choose-a-kernel) and press
   **Shift+Enter**. Only run code you trust.

The [user guide](docs/guide.md) covers setup, shortcuts and viewing results.

## License

Marius is licensed under the [MIT License](LICENSE).
