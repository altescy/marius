# Using Marius

Open a local Jupyter notebook (`.ipynb`, nbformat 4) from the **File** menu
or start with a blank notebook. You can edit cells and view saved results
without setting up a kernel.

## Choose a kernel

A kernel runs the code in your notebook and keeps variables available
between cells. Open the kernel menu at the bottom right to choose where
your code runs.

### Local Python

- **New environment** — Install [uv](https://docs.astral.sh/uv/) and choose
  **Create .venv with uv…**. Review the destination and packages before
  confirming the download. Marius creates `.venv` beside the notebook or
  asks for a folder if you haven't saved it yet. It leaves existing
  environments untouched. If setup fails partway through, inspect the
  partial `.venv` and move it aside before retrying, or finish installing
  the packages in it and choose its Python executable.
- **Existing environment** — Select a Python environment with Python 3.11
  or newer and `ipykernel` installed. If yours isn't listed, use
  **Choose Python executable…**.

Marius looks for `.venv` in the notebook folder and then its parents,
followed by the active virtual environment, Python interpreters from
installed kernelspecs and Python on PATH. Check the suggested interpreter
before you run code. **Save As…** keeps a running local kernel in its
original working directory. Restart it to use the new notebook folder.

Try entering `x = 21` in a code cell and pressing **Shift+Enter**. Check
the interpreter and working directory before confirming the first run.
Local code has access to your files and network. Run `x * 2` in the next
cell to see `42`.

### Other local kernels

Select an installed Jupyter kernel, such as IJulia or IRkernel, or choose
**Open kernel.json…** to locate one. A kernel definition can launch a local
program. Review the command and working directory before running it.

### Jupyter Server

1. Choose **Connect to Jupyter Server…**.
2. Enter the server's base URL, including any user prefix. Use HTTPS
   unless the server runs on the loopback interface, such as
   `http://127.0.0.1:8888/`. Enter any token in the separate token field.
3. Choose **List kernels**, select a kernel and confirm the destination
   when you first run a cell.

Marius sends the code you run and live widget changes to the server.
The notebook file stays local. Relative paths in your code refer to files
on the server. Marius keeps the server address and token out of the notebook.

Choose **Disconnect from server** to request removal of the remote kernel.
If the connection drops, check the server for a kernel left running.

## Edit and run cells

Click a cell or press **Enter** to edit it. Press **Escape** to return to
command mode. Use **+** to add a code cell or its arrow to insert Markdown
or raw text. Changing a cell's type clears its output.

| Action | Shortcut |
| --- | --- |
| Search commands | Mod+Shift+P |
| Open / save / save as | Mod+O / Mod+S / Mod+Shift+S |
| Run and advance | Shift+Enter |
| Run in place | Ctrl+Enter |
| Run and insert a cell below | Alt+Enter |

**Mod** is Command on macOS and Control on Windows and Linux.
**Alt** is Option on macOS. In command mode, use **↑** and **↓** to select
cells, **A** or **B** to insert above or below, and **M** or **Y** to switch
to Markdown or code.

Use **Interrupt execution** to stop a running cell. **Restart kernel**
clears variables and execution status icons. Existing outputs and execution
numbers remain visible. If another editor changed the notebook on disk,
use **Save As…** to keep both versions.

## Python editing tools

Marius enables **ty + Ruff** by default for Python notebooks. The bundled
tools provide completions, type checking, linting and formatting without
installing packages in the notebook's environment. Choose a local Python
interpreter to resolve installed libraries. No running kernel is needed.
Click the tool names in the status bar to switch between **Project** and
**Default** settings or choose **Off** for this notebook. An explicit
**Default** or **Off** selection survives kernel changes and **Save As…**
until you switch modes or close the notebook. Click **Python
tools off** to enable them again. If a warning symbol appears beside the
tool names, click them and choose **Show tool errors…**. The dialog shows
setup, analysis and completion failures, including missing project tools
and any error output from failed launches. You can also search for
**Show Python tool errors** in the command palette. After fixing the
environment or configuration, choose **Retry setup** in the tools menu
to detect tools again.

Type a dot after a name to see its members. Keep typing to narrow the
list or press **Ctrl+Space** to request suggestions. Press **Tab** to accept
one and **Mod+Shift+F** to format the selected cell. Ruff uses notebook
mode to preserve IPython syntax, including a final semicolon that hides
output.

While the bundled ty server starts up, a suggestion marked **Used above**
can appear before the full list. For example, if an earlier cell uses
`pd.DataFrame`, you can type `pd.DataFr` and accept the suggestion with
**Tab** as soon as ty verifies the reference. The full list and its
documentation follow if you keep the menu open.

Marius checks every Python code cell when you open the notebook and
when you pause after editing. This includes cells outside the window.
Analysis follows notebook order, so results can differ from the live
kernel state. Markdown and raw cells are skipped.

- Click **Details** below a cell to see each message, line, column and tool.
- Click the error and warning counts in the status bar to list all notebook
  diagnostics in cell order. Filter by cell, tool, severity or message.
  Click a result or select it with the arrow keys and press **Enter** to
  move the cursor to the reported location. **Esc** returns to your work.

### Use a project's settings

Marius looks up from the notebook folder to the nearest directory with
recognized configuration, stopping at the repository or home directory.
It checks tool sections in `pyproject.toml` and files such as
`pyrightconfig.json`, `mypy.ini`, `.pylintrc`, `ty.toml` and `ruff.toml`.

For projects configured with just ty or Ruff, Marius applies their settings
automatically using the bundled executables. For external tools in a saved
notebook, review the folder, interpreter and programs when prompted.
Configuration and plugins can execute code. Only enable tools you trust.

- **Use once** enables them for this session.
- **Always use for this project**, when available, remembers approval on this
  computer for notebooks that share the same configuration directory, Python
  environment, tools and settings. A subdirectory with its own configuration
  is a separate project. Only approve projects whose plugins you trust.
- **Cancel** keeps the bundled defaults. You can select **Project** from
  the tools menu later.

If a required tool is missing, Marius keeps the bundled defaults. Install
it in the selected environment or put it on PATH and choose **Retry setup**.
Marius also checks `node_modules/.bin` for Pyright.

- Pyright (`pyright-langserver`) provides completion and type checks. It
  takes precedence over mypy when both are configured.
- With mypy, ty provides completion and mypy checks a temporary Python
  file removed after analysis.
- Pylint replaces Ruff for linting. Ruff still formats cells.

Pyright, mypy and Pylint analyze joined Python source, so IPython commands
may produce extra diagnostics. Switching to **Default** or **Off** leaves
project approval intact. Choose **Forget project approval** in the tools
menu to revoke it.

Before invoking approved external tools, Marius rechecks the interpreter,
launcher files and primary configuration files in the project folder.
A change invalidates the selection. Marius falls back to bundled tools
when available and asks again if the new project still needs approval.
The checks do not cover every imported plugin, package or configuration
included by another file. Review those dependencies before trusting a
project.

## Explore results

- Click the chevron beside a cell's output to hide or show it.
- Click a PNG or JPEG image to zoom and pan. Choose **Fit** to reset the view.
- Choose **Explore DataFrame** to filter and sort a table. Only rows and
  columns included in the output are available. In Python, use
  `display(df)` to show a table. `print(df)` produces plain text.
  For truncated pandas HTML, **Partial output** shows the original shape
  when pandas supplies it. Sorting and filtering use the available records
  and skip identifiable omission markers. Without dimensions, literal
  `...` values are kept. Merged headers and multi-level indexes may require
  flattening first, for example with `display(df.reset_index())` for a row
  index. Large HTML tables may open only in the separate viewer.
- Choose **Open interactive Plotly chart** for charts saved with Plotly
  data. HTML-only charts are unsupported. Interactive charts require
  WebKitGTK 6.0 on Linux or WebView2 on Windows.
- For live Python controls, install `ipywidgets` and run the widget cell.
  Run it again after reopening the notebook or restarting the kernel.
