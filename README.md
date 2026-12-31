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

## Install on Windows

Starting with the first release after v0.2.0, download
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

Starting with the first release after v0.2.0, download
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
