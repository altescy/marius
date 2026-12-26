# Using Marius

Open a local Jupyter notebook (`.ipynb`, nbformat 4) from the **File** menu
or start with a blank notebook. You can edit cells and view saved results
without setting up a kernel. Marius normalizes notebooks to nbformat 4.5
when opening them and assigns missing cell IDs. The file on disk changes
only when you save.

## Work with multiple notebooks

**File → New Notebook** always opens a new window. **File → Open…** can
open several files at once, one per window. Marius reuses an untouched
blank notebook with no connected kernel. Opening a file that's already
open brings its window forward and preserves your edits.

Each notebook has its own kernel and editing history. **Save** applies to
the active notebook. Close a window to end just that notebook's session.
When you quit Marius, you can cancel at any unsaved or running notebook
and keep all the windows and kernels open.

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
command mode. The selected cell has a toolbar at its top right. Use the
cell type menu to switch between Code, Markdown and Raw. Changing the
type clears the cell's output. Use **▶** to execute a code cell and
**…** for cell actions, including copy, paste and undo. On macOS, the same
actions are available under **Edit → Cell**. Use **Edit → Undo** for text
edits and **Edit → Cell → Undo cell operation** for changes to whole cells.

Use **▶▶** in the window toolbar or **Run all cells** in the command
palette to run this notebook's nonempty code cells in order. To run only
the cells before or after the selection, choose **Run above** or **Run
below** from the cell's **…** menu. Both commands exclude the selected
cell and run from top to bottom.

The counter shows the current code cell and the total for the chosen
range. Marius uses the code as it was
when you started the run. It skips cells you delete or convert to another
type before their turn. An error stops the rest of the batch.

During execution, **▶▶** changes to **■**. Click it to interrupt the
running cell and cancel pending runs in this window. You can still use
**▶** on a cell to queue an individual run while other code is running.

Click **+** below the selected cell's output to insert a code cell, or
use the adjacent arrow to choose a cell type. To insert elsewhere, hover
between cells or above the first cell to reveal the same controls.

### Navigate with the table of contents

Click the cell position at the bottom left (for example, **Cell 9 of 16**)
or choose **Table of contents** in the command palette. The list follows
the headings in Markdown cells. Click a heading to jump to it, or use
**↑** and **↓** in the popup and press **Enter**. Press **Esc** to return
without moving.

Click the pin to keep the list beside the notebook. As you scroll, the
sidebar highlights the section at the top of the notebook and keeps its
heading in view. Scrolling leaves the selected cell unchanged. Click the
pin again to return to the popup. The cell position button hides and
reopens the list in the same layout until you close the notebook.

### Find a command

Click the search icon or press **Mod+K** in either mode. **Mod** is Command on
macOS and Control on Windows and Linux. **Alt** is Option on macOS.

- Type part of a name, an abbreviation such as `rca` for **Run cell and
  advance**, or a synonym such as `stop` for **Interrupt execution**.
  With an empty search, the palette lists up to three recent commands
  from this notebook session first.
- Use **↓** or **Ctrl+N** for the next result and **↑** or **Ctrl+P** for
  the previous one. Use Control even on macOS. Navigation skips unavailable
  commands. Press **Enter** to run the highlighted command.
- Press **Esc** to clear a search, then **Esc** again to close the palette.
  **Mod+K** closes it in one step.
- Read the shortcuts beside the results. For example, **Esc → A** means
  leave the editor, then press **A**. In command mode, press **?** to
  browse and run only commands with shortcuts.

### Keyboard shortcuts

These shortcuts work in both command and edit modes.

| Action | Shortcut |
| --- | --- |
| Search commands | Mod+K or Mod+Shift+P |
| New / open notebook | Mod+N / Mod+O |
| Save / save as | Mod+S / Mod+Shift+S |
| Close the current window | Mod+W |
| Run in place | Mod+Enter or Ctrl+Enter |
| Run and advance | Shift+Enter |
| Run and insert a cell below | Alt+Enter |
| Interrupt execution / restart kernel | Mod+. / Mod+Shift+R |
| Undo / redo a source edit in this cell | Mod+Z / Mod+Shift+Z |
| Format cell | Mod+Shift+F |
| List notebook diagnostics | Mod+Shift+M |
| Next / previous message in this cell | F8 / Shift+F8 |

In command mode, use these keys with the selected cell.

| Action | Shortcut |
| --- | --- |
| Edit cell / return to command mode | Enter / Esc |
| Search commands / browse shortcuts | P / ? |
| Select previous / next cell | ↑ / ↓ or K / J |
| Go to first / last cell | G / Shift+G or Mod+↑ / Mod+↓ |
| Move cell up / down | Alt+↑ / Alt+↓ or Alt+K / Alt+J |
| Insert code above / below | A / B |
| Insert Markdown above / below | Shift+A / Shift+B |
| Change to code / Markdown / raw | Y / M / R |
| Copy / cut cell | C / X |
| Paste below / above | V / Shift+V |
| Duplicate below | D |
| Delete cell | Backspace or Delete |
| Undo / redo a cell operation | Z / Shift+Z |
| Toggle output / clear output | O / Mod+Backspace |
| Toggle line numbers | L |
| Open cell actions | . |
| Choose kernel / configure Python tools | E / T |
| List notebook diagnostics | W |

### Copy and restore cells

Press **C**, select another cell, then press **V** to paste below it or
**Shift+V** to paste above it. **X** cuts the selected cell. The cell
clipboard works across Marius windows and leaves the system text clipboard
alone. **D** duplicates a cell directly below it without changing the
clipboard. Copies include outputs, execution counts, metadata and attachments.
Pasting and duplicating select the new cell in command mode.

**Z** undoes the last cell insertion, deletion, cut, paste, duplication,
move, type change or output clear in this notebook. **Shift+Z** redoes it.
Deleting a cell takes effect immediately. Removing the only cell leaves
an empty code cell. Press **Z** to restore the original.

Marius keeps up to 100 cell operations per open notebook. **Mod+Z** and
**Mod+Shift+Z** work separately on the selected cell's text. Neither
history rolls back code execution or kernel variables. Running a cell
again removes earlier output clears for that cell from both undo and redo.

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
**Tab** as soon as ty verifies the reference. Keep the menu open for the
full list. When documentation is available, scroll over the panel beside
the list to read it in full. Selecting another suggestion starts its
documentation at the top.

Marius checks every Python code cell when you open the notebook and
when you pause after editing. This includes cells outside the window.
Analysis follows notebook order, so results can differ from the live
kernel state. Markdown and raw cells are skipped.

- A circle in the gutter marks an error and a triangle marks a warning.
  Select the cell to see a message, line, column and tool above the status
  bar. Use the arrows to browse messages or hover over a truncated message
  to read it in full. While editing, the message follows the cursor.
  The panel moves up if it would cover the cursor.
- Click the error and warning counts in the status bar to list all notebook
  diagnostics in cell order. Filter by cell, tool, severity or message.
  Click a result or select it with the arrow keys or **Ctrl+N** and
  **Ctrl+P**. Press **Enter** to move the cursor to the reported location.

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
- Drag across text, a traceback or a value in a table and press **Mod+C**
  to copy the selection to the system clipboard.
- Hover over a result and click the copy icon on the right to copy the
  full text (including lines omitted from the preview), a PNG or JPEG
  image, or an inline table. Tables include the headers and all available
  rows and columns, separated by tabs.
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
  Install `tqdm` in the same environment to display live progress bars
  with `from tqdm.auto import tqdm`.

Marius supports buttons, checkboxes, text and numeric inputs, sliders
(including ranges), single and multiple selection, progress bars, labels,
validation indicators and output widgets. With `continuous_update=False`,
release a slider or leave an input to send its value to the kernel.
**Enter** also commits single-line inputs, including numeric fields.
Tabs, accordions, stacks and boxes can
group controls. Grid boxes use wrapping rows. HTML and HTMLMath display
plain text without scripts, styling or math typesetting. Custom JavaScript
widgets are unsupported.
