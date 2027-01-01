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
and keep all the windows and kernels open. Choose **Save** to write your
changes before closing. Canceling the file picker or encountering a save
error leaves the notebook open. If you cancel a later prompt, earlier
saves remain on disk.

The dot before the filename means the notebook has unsaved changes.
Undoing edits back to the saved contents removes the dot. Changes to
outputs, execution counts and notebook metadata also count as edits.

## Choose a kernel

A kernel runs the code in your notebook and keeps variables available
between cells. Open the kernel menu at the bottom right to choose where
your code runs. Selecting the current kernel again keeps your variables.
Switching away from a connected kernel asks for confirmation. Hover over
the kernel name to see the full interpreter path, kernelspec path or
remote destination.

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
original working directory. A warning icon beside the kernel name
indicates that the folders differ. Hover to check the launch folder.
Restart the kernel to use the new notebook folder.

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
   when you first run a cell. If you edit either field, choose **List
   kernels** again to refresh the results.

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
type before their turn. Once Marius sends a cell to the kernel, you can
edit its source but must wait for execution to finish before changing its
type, including through cell undo or redo. An error stops the rest of
the batch.

A pencil beside an execution number or result means the code has changed.
Run the cell again to update the result or undo the source edits to return
to the earlier code. This comparison uses the code submitted in this
session or, for saved results, the code present when the file was opened.
The indicator is not stored in the notebook.

During execution, **▶▶** changes to **■**. Click it to interrupt the
running cell and cancel pending runs in this window. You can still use
**▶** on a cell to queue an individual run while other code is running.

Click **+** below the selected cell's output to insert a code cell, or
use the adjacent arrow to choose a cell type. To insert elsewhere, hover
between cells or above the first cell to reveal the same controls.

### Write math in Markdown cells

Wrap inline TeX in single dollar signs, as in `Energy is $E = mc^2$.`
For a centered equation, put each `$$` delimiter on its own line.

```markdown
$$
\int_0^1 x^2\,dx = \frac{1}{3}
$$
```

Press **Escape** to preview the cell. Marius renders formulas locally
without a kernel. If it cannot typeset a formula, it shows the TeX source.
Use backticks to keep a formula literal.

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

## Work with an agent

Click the sparkle icon in the toolbar or press **Cmd+Shift+A** on macOS or
**Ctrl+Shift+A** on Windows and Linux. Each notebook window has its own
conversation. You can start with an untitled notebook. No project folder,
configuration file or running kernel is required for reading and editing.

1. Install your preferred agent and sign in outside Marius. For OpenCode,
   make `opencode` available on PATH. Marius runs `opencode acp`. For Codex,
   install `@agentclientprotocol/codex-acp`, make `codex-acp` and Node available
   on PATH, and sign in with Codex. You can also choose **Custom agent…** and
   enter an absolute executable path and one argument per line. The agent
   must support ACP v1 over standard input/output and MCP over HTTP.
2. Choose an agent at the top of the panel. Click **Model** below the
   message to connect and choose a model before sending. This keeps your
   draft and attachments in place. Agents without a model list use their
   own default. You can also connect with the plug icon or click the up
   arrow to connect and send in one step.
3. Use **+** in the message box to attach the current cell, include its
   output, explain the cell or fix an error. These actions are also in the
   cell's **Agent** menu. Click an attachment label to remove it.
   **Enter** sends and **Shift+Enter** adds a line.
4. Try asking “Explain this calculation and suggest a clearer variable name.”
   Review the diff in the conversation. Click **Accept** to apply the edit
   or **×** to reject it. Click a collapsed card to revisit a proposal,
   decision, tool result or error. Changes use Marius's editing history.
   Save the notebook yourself when ready.

Drag across a question or reply to select text, then press **Cmd+C** on
macOS or **Ctrl+C** on Windows and Linux. Hover over a message and click
the copy icon to copy the full source, including Markdown formatting.
Drag the panel's left edge to adjust its width.

A spinner in the conversation shows when Marius is connecting, waiting for a
reply or receiving a response. Agents that report thinking show a **Thinking…**
indicator. Tool cards update in place as calls progress. Consecutive notebook
inspections, automatic output reads and successful automatic runs each form
expandable groups. Reviews, edits and failures keep their own cards. Expand
a run to see its status checks, or expand an individual tool card to see
cell previews, source, diagnostics, output or a proposed change. Use the arrow
on a cell preview or diagnostic to find the cell in your notebook. Click the
**`{}`** button on the right of a tool card to inspect the JSON result.
Click it again to return to the preview. Long results may be truncated.

### Launch options

The sliders in the panel header open settings for the selected agent.
Marius keeps finding OpenCode and Codex automatically. Enter extra arguments
one per line, including a flag and its value on separate lines if the agent
expects two arguments. Spaces within a line are preserved. Marius appends
these arguments after the built-in command, such as `opencode acp`, without
shell expansion. To override the executable, choose **Custom agent…**.

Enter environment overrides as `NAME=value`, one per line. **Save** applies
the settings on the next connection. The agent menu offers **Disconnect**
if you want to reconnect now. Arguments and variables are stored in plain
text on this computer. Use the agent's sign-in flow for credentials.

### Control notebook access

Choose a mode from the permissions menu beside **+** in the message box.

| Mode | Edit, insert or move cells | Delete a cell | Run a code cell |
| --- | --- | --- | --- |
| Ask (default) | Review each change | Confirm | Confirm or allow for session |
| Read only | Blocked | Blocked | Blocked |
| Auto edit | Apply immediately | Confirm | Confirm or allow for session |

Marius sends the current mode, auto-run permission and output sharing
setting with each message. The agent can check them again during a task.
If you decline a request, Marius tells the agent to stop retrying it.

Switching between **Ask** and **Auto edit** affects new requests. You can
still accept or reject a pending edit. **Read only** blocks pending changes
and revokes automatic execution.

Choose a kernel before asking for a run. To grant permission before the first
request, choose **Allow auto-run…** in the permissions menu and review the
kernel and destination. Otherwise, review the code and destination on the card.
**Run once** approves only that cell. To allow subsequent runs on the same
kernel, select **Auto-run cells this session** and click **Run & allow**.
This gives the agent permission to run other cells without another prompt,
including code it adds or edits. Runs can change kernel state and access
files and network resources available to the kernel. Marius still checks
cell revisions and requires an idle execution queue.

While auto-run is enabled, a small play icon appears beside **Ask** or
**Auto edit** in the message box. Open the permissions menu and choose
**Stop auto-run** to revoke permission. Permission also ends when you
disconnect, start a new conversation, switch to read-only mode, change
the notebook directory or switch or restart the kernel. Hiding the panel
keeps the connection and its permissions active. Auto-run does not grant
permission to edit cells, delete them or share their outputs.

Cell sources and diagnostics are available throughout the connected
conversation during prompts. For outputs choose **Connect & share outputs**
to allow text previews for this connection or **Ask each time** to review
them individually. Toggle **Share output previews** in the permissions menu
at any time while connected. This also applies in read-only mode. Output
you attach yourself is shared when you send. Large results and tables are
truncated and rich media may be omitted.

The square stop button cancels the agent turn. To interrupt a cell already submitted to
the kernel, use the notebook's interrupt control. The sparkle icon toggles
the panel and shows an amber dot when a review is pending. Use
**Disconnect** in the agent menu to end the connection and keep the visible
history. The broom icon clears the conversation, draft and attachments after
confirmation. Switching agents clears the conversation but keeps your draft
and attachments. Closing a notebook also clears its conversation, even if
you save the notebook. Clearing the chat leaves notebook edits in place.

### Privacy and permissions

Only connect an agent you trust with the whole open notebook. During a
prompt it can request cell sources, including unsaved changes, and diagnostics.
Attachments help direct attention to specific cells. They do not limit what
the agent can read. Data may be sent to the agent's model provider and
retained by the agent.

Marius starts the agent in a temporary folder and provides authenticated
MCP tools for this window. These tools operate on the open notebook in
memory. The agent runs as a separate local program with its own settings,
credentials and potentially other tools. Marius's modes govern the notebook
tools only. Marius handles matching ACP permission requests for its own
notebook tools automatically and checks the actual operation at the MCP
endpoint. Other agent requests may still prompt for **Allow once**.

Marius remembers the selected program and launch options in
`marius/agents.json` in your user configuration directory. Keep credentials
out of arguments. Marius keeps its conversation in memory and does not add
chat messages or configuration to the notebook.

## Python editing tools

Marius enables bundled **ty + Ruff** by default for Python notebooks. These
tools provide completions, type checking, linting and formatting without
installing packages in the notebook's environment. Choose a local Python
interpreter to resolve installed libraries. No running kernel is needed.

If the bundled pair is missing, Marius searches for ty and Ruff independently.
It checks the selected Python environment first, then absolute directories on
`PATH`, then common installation directories. On Linux these are
`~/.local/bin`, `/home/linuxbrew/.linuxbrew/bin`, `/usr/local/bin` and
`/usr/bin`, in that order. Both programs must be available. To enable them,
click **Python tools off**, choose **Default · ty + Ruff** and review the
paths before approving. Choose **Show tool paths…** to inspect active tools.

Click the tool names in the status bar to switch between **Project** and
**Default** settings or choose **Off** for this notebook. An explicit
**Default** or **Off** selection survives kernel changes and **Save As…**
until you switch modes or close the notebook. If **Default** uses external
programs, Marius asks you to approve them again whenever it refreshes tool
discovery, including after an upgrade. Click **Python tools off** to enable
them again. If a warning symbol appears beside the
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
- **Cancel** keeps the bundled defaults or leaves tools off if no bundle
  is available. You can select **Project** from the tools menu later.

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
- For `application/json` results, click an object or array to expand or
  collapse it. Use the arrows to browse 20 entries at a time. The copy
  icon copies the entire formatted JSON value, including collapsed items
  and the full text of shortened strings. In Python, try
  `from IPython.display import JSON` followed by
  `JSON({"scores": [92, 87]}, root="Results", expanded=True)`.
- Marius renders `text/markdown` results with the same formatting and
  math syntax as [Markdown cells](#write-math-in-markdown-cells). In Python,
  import `Markdown` from `IPython.display` and end a cell with
  `Markdown(r"**Area** $A = \pi r^2$")`. The copy icon copies the Markdown
  source. Results larger than 64,000 bytes use a text preview.
- Marius renders `text/latex` results from SymPy and other libraries.
  In Python, use `display(expr)` or put `expr` last in the cell.
  `print(expr)` produces plain text. Click the formula's copy icon to
  copy its LaTeX source, including any delimiters.
- For `text/html` results, Marius displays static content such as headings,
  formatted text, lists and tables. Try `from IPython.display import HTML`
  followed by `HTML("<h3>Results</h3><p>All checks <b>passed</b>.</p>")`.
  The copy icon copies the HTML source. Links show their text and images
  show their alt text. Scripts, embedded pages and stylesheets are ignored.
  If the HTML has no static content or exceeds 64,000 bytes without its
  scripts, Marius tries JSON and then plain text when available.
  DataFrames have a separate table preview.
- Drag across text, a traceback or a value in a table and press **Mod+C**
  to copy the selection to the system clipboard.
- Hover over a result and click the copy icon on the right to copy the
  full text (including lines omitted from the preview), an image or an
  inline table. Tables include headers and all available rows and
  columns, separated by tabs.
- Click a PNG, APNG, JPEG, GIF, WebP, BMP, TIFF, AVIF, HEIC/HEIF or SVG
  image to zoom and pan. Choose **Fit** to reset the view. GIF and WebP
  animations play automatically in the cell and the enlarged view.
  APNG animation and AVIF and HEIC/HEIF decoding depend on the system
  image decoder. For AVIF and HEIC/HEIF the copy icon copies the image
  data URL as text. Playback is limited to the first 600 frames.
  Saving the notebook keeps the full animation.
- For AAC, AIFF, AIFF-C, AU, CAF, FLAC, M4A, MP3 or WAV audio, press
  **Play audio** in the cell.
  Press **Pause audio** to pause or drag the slider to seek. Folding
  the output stops playback.
  In Python, use `from IPython.display import Audio` and put
  `Audio(filename="clip.aac")` or `Audio(samples, rate=44100)` on the last
  line. Marius accepts embedded AAC in ADTS (`audio/aac` or `audio/x-aac`),
  AIFF and AIFF-C (`audio/aiff` or `audio/x-aiff`), AU (`audio/basic`),
  Core Audio Format (`audio/caf` or `audio/x-caf`),
  `audio/flac`, `audio/x-flac`, `audio/mpeg`,
  `audio/mp3`, `audio/wav`, `audio/x-wav` and `audio/mp4` (up to 32 MiB
  of encoded output). It also recognizes M4A files labeled `audio/m4a`,
  `audio/x-m4a` or `audio/mp4a-latm`. Playback uses the system's codecs
  and never starts automatically. For encoded audio bytes passed to
  `Audio(data=...)`, Marius checks the file header even when IPython
  labels them as WAV.
- For embedded WebM audio (`audio/webm`) or Ogg audio (`audio/ogg`), choose
  **Show WebM audio player** or **Show Ogg player**, then press Play in
  the cell. In Python, use `Audio(filename="clip.webm")` or
  `Audio(filename="clip.ogg")`. Folding the output stops playback.
  Marius also recognizes Ogg-encapsulated Opus labeled `audio/opus`
  and MIME parameters such as `audio/webm; codecs=opus`. Playback of
  Vorbis and Opus depends on the codecs in the system WebView. The
  same 32 MiB encoded size limit applies.
- Use the playback controls in the cell to play, pause or seek an embedded
  MP4, M4V, QuickTime MOV or WebM. For WebM, choose **Show WebM player**
  first. It opens inside the cell and uses the system WebView and its available codecs
  (WebKitGTK 6.0 on Linux or WebView2 on Windows).
  In Python, use `from IPython.display import Video` and put
  `Video("clip.webm", embed=True)` or `Video("clip.mp4", embed=True)`
  on the last line of the cell. Marius also accepts base64-encoded
  `video/webm`, `video/mp4`, `video/x-m4v` and `video/quicktime` output
  directly. Playback starts paused and requires a compatible system codec.
  Marius only plays embedded data
  (up to 32 MiB of encoded output), never a linked file or URL. Saving
  keeps the complete output even when the preview is unavailable.
- For SVG, the copy icon copies the original XML. Marius renders
  static SVG up to 16 MiB without running scripts or loading external
  resources.
- If an image, audio clip or video fails to load, Marius tries the other
  formats supplied by the kernel. Opening a WebM or Ogg player still
  requires a click.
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
  data or as HTML from `fig.to_html()` (up to 32 MiB). Marius reads only
  the figure from the HTML and draws it with its bundled Plotly. One
  result can offer up to 24 HTML charts. Scripts
  added with `post_script` do not run, and charts built by handwritten
  JavaScript are unsupported. Interactive charts require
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
widgets are unsupported. Marius shows the reason in place of a widget it
cannot display, along with any static alternative from the kernel.
