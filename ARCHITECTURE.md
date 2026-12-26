# Marius architecture

## Responsibilities

The notebook model owns cell content, edit history and outputs. Keep it
independent of the desktop UI, file format, kernel and language tools.
File, kernel and tooling adapters may depend on the model. Keep the adapters
independent of one another.

The desktop application coordinates these components and owns platform
integration, views and session state. Keep blocking work off the UI thread.
Menus, shortcuts and toolbar controls should invoke the same actions.

## Document integrity

- Give each cell a stable identity across moves and view changes. Keep
  session identity separate from the IDs stored in a notebook.
- Preserve selection and editing state when cells scroll out of view.
  Keep source undo and redo local to each cell and independent of execution.
- Preserve unknown metadata, attachments and output representations.
  Display limits, filtering and sorting must leave saved data intact.
- Check for external changes before replacing a file. Mark only the
  revision actually written as saved.
- Scope input, tools and execution to the open document. Ignore late
  results from closed documents, removed cells and superseded sessions.

## Execution and trust

- Opening a notebook must never execute cells or launch a kernel. Treat
  kernel metadata as a hint. Never derive commands, service URLs or
  credentials from notebook data.
- Confirm the local program and working directory or the remote destination
  before execution. Launch local kernels without an implicit shell.
- Keep execution order and output routing independent of the transport.
  Run submitted source snapshots in order and match results to their
  requests. Wait for both the execution reply and the kernel's idle event.
- Keep widgets connected between executions. Restarting the kernel ends
  those connections and clears runtime state while preserving cell outputs.
  Only remove remote kernels created by the current session.
- Require HTTPS outside loopback. Reject URLs containing credentials and
  disable redirects.
  Send credentials in headers and keep them out of notebook files.
- Confirm the destination before creating an environment. Never replace an
  existing environment.
- Separate the user's tool preference from tool availability and consent.
  Revalidate approval for external tools against the project, interpreter,
  programs and configuration before use. Discard stale analysis before
  applying edits or diagnostics.

## Native interface

- Use native views for editing and static output. Share typography and
  language settings between previews and editors. Define colors by role
  across light and dark appearances.
- Give focused controls priority over notebook shortcuts. Delegate text
  composition to the platform and record only committed edits.
- Treat saved HTML and JavaScript as inert data. Only open interactive web
  views on user request. Use a bundled renderer with encoded figure data
  and block external navigation and network resources.
