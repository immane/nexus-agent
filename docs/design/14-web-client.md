# Built-in web client

Status: **partial, implemented**. This document describes the embedded browser
client in `crates/nxa-server/web/`. It is a live-session client, not a complete
web workspace, and it does not extend the server's trust boundary.

## Scope

The client supports:

- same-origin connection to the loopback server and model discovery from
  `GET /config`;
- selecting a configured provider/model, or the test-only demo script when no
  provider is configured;
- selecting an admitted local project root when real local tools are enabled;
- adding and removing project roots through the authenticated API;
- adding, updating, or deleting provider entries; updating a stored provider
  token through the local credentials file; and adding or updating model
  entries using credential references only;
- creating one runtime session on the first accepted message;
- submitting runs, streaming events with SSE, and rendering assistant text,
  context notices, tool activity, usage, approvals, cancellation, and terminal
  outcomes;
- reconciling an uncertain stream failure with `GET /snapshot`;
- twenty color palettes (eleven dark, nine light) plus System, grouped in the picker, with the selected palette kept in `localStorage`. A test keeps every palette's text, muted text, accent, and button labels at WCAG AA contrast (4.5:1).
- an optional custom background image with dim and blur controls (Settings →
  Appearance). The image is decoded, resized to at most 2560 px on its longest
  edge, and re-encoded as JPEG in the browser (dropping metadata), then stored
  as image bytes in same-origin IndexedDB; dim and blur stay in `localStorage`. PNG,
  JPEG, WebP, GIF, and AVIF up to 40 MB are accepted; SVG is not. Nothing is
  sent to the server. While an image is active, the sidebar, top bar, and
  composer become translucent with a backdrop blur. If storage is blocked, the
  image applies to the current page only and the status says so.
- **Use image colors** builds a full theme from a 48 px sample of the current
  background in the browser: the largest color region tints the surfaces, and
  the most vivid color covering at least 2% of the image becomes the accent
  (near-gray images fall back to a calm accent from the base hue). **Match
  image** picks a dark or light scheme from the image's average luminance;
  **Dark** and **Light** force one. Text, muted text, accent, button labels,
  and status colors are adjusted until they meet WCAG AA (4.5:1; body text 7:1)
  against the surfaces they sit on. Swatches show the result. The colors are
  applied as inline custom properties on the root, so turning the option off,
  removing the image, or choosing a built-in theme restores the normal palette
  without a reload. The brightness choice is kept in `localStorage`; no image or
  colors are uploaded.
- **Recently used** keeps up to five backgrounds in the same browser's
  IndexedDB. Selecting a thumbnail applies the image and moves it to the
  front; the active entry is marked, and a dashed tile adds another image while
  there is room. Older Blob records remain readable; images that cannot be
  decoded are skipped on restore. Deleting a history entry does not remove the active background;
  use **Remove** to clear the active image. The preview shows the dim level over
  a small mock of the workspace.
- **Text and layout** settings (Appearance) are kept in `localStorage`
  (`nxa.interface`): interface text size (90/100/110/125%, applied with CSS
  `zoom` on the page body), message text size (13–20 px, also scaling code and
  tables), message width (720 px, 860 px, 1080 px, or full), line spacing, and
  an animation switch that reduces motion regardless of the system setting.
  Viewport-based heights and popover coordinates are divided by the zoom
  factor so the composer and menus stay in place. Reset restores the defaults.

The client supports saved-session listing and restore when the server enables
persistence. It does not implement concurrent multi-session editing, file
browsing, a full syntax parser, background polling, offline API access, or a
release asset-compression pipeline. Its Service Worker is network-only.

## Boundaries

```text
Browser: presentation, drafts, in-memory token, selected theme
   |  same-origin HTTP + SSE
nxa-server: authentication, sessions, snapshots, configuration
   |  existing runtime command/event port
nxa-runtime: execution, approvals, policy, persistence
```

The browser never receives provider credentials or tool authorization
decisions it can grant locally. Approval cards carry only the exact identities
published by the runtime; the server still validates the tuple. Configuration
forms submit credential references (an environment-variable name or stored-entry
name), never secret values. Project paths are returned only to the authenticated
page and only while local real tools are enabled.

The static shell (`/`, `/assets/app.css`, `/assets/app.js`) is public by design.
All API routes keep their existing bearer, Host, and Origin checks. The shell
contains no runtime data or credential values.

## Assets and rendering

Assets are fixed paths embedded into the binary with `include_bytes!`. Paths are
matched exactly; there is no filesystem lookup, directory listing, or MIME
guessing.

The shell uses:

- native HTML, CSS, and ES modules with no third-party runtime;
- a CSP with same-origin scripts, styles, and connections, no inline scripts
  or styles, and `frame-ancestors 'none'`; external HTTPS images require a click;
- text nodes for all model, tool, approval, and error content (never
  `innerHTML`); the Markdown renderer builds DOM nodes and never parses raw HTML;
- `fetch` with `ReadableStream` instead of `EventSource`, because the bearer
  header cannot be attached to a native `EventSource`;
- throttled assistant Markdown re-rendering while streaming, with a plain-text
  fallback above 40,000 characters and a final Markdown pass at completion;
- bounded display sizes (200,000 characters per assistant item and 64,000
  characters per tool item) with explicit truncation notices.

The built-in Markdown renderer supports headings, paragraphs, emphasis, strong
text, strikethrough, inline code, fenced code with a language label, ordered and
unordered lists, task markers, blockquotes, horizontal rules, links, autolinks,
and pipe tables. Labeled code blocks use a small built-in highlighter for
comments, strings, numbers, keywords, function calls, and markup tags; `text`
or unlabeled blocks stay plain. This is a compact heuristic, not a full parser,
and it adds no third-party library. Link targets are limited to `http`, `https`, and `mailto`;
unsafe or malformed targets remain plain text. Raw HTML is displayed as text.
Inline Markdown images (`![alt](url)`) can display same-origin images; external
HTTPS images require an explicit click and send no referrer. Completed replies
and restored history also preview project images, for example
`![Plot](resources/assets/plot.svg)`. Clicking a Markdown image or a project-image
canvas opens a full-screen dark overlay with the image fitted to the viewport;
clicking anywhere or pressing Escape closes it. In the macOS workspace,
right-click an image to preview it in a separate native window or choose a
save location. Project-image previews save as PNG; supported raster images
retain their downloaded format. If a remote image redirects to a different
origin, open or save it in your browser instead. Project-image canvases are
rasterized to a PNG data URL for the overlay, so SVG markup is never attached
as a page link. Math uses the browser's native MathML, with
no external assets. It supports `$...$` and `\(...\)` inline, and `$$...$$` and `\[...\]` on
their own lines. The built-in TeX subset includes common symbols and functions,
scripts and operator limits, fractions, indexed roots, binomials, accents,
font commands, plain `\text{...}`, and `\left...\right` fences. It also supports
matrix and array variants, `cases`, and multi-line `align`/`gather` variants
inside display delimiters or as standalone blocks. It does not implement
macros, packages, document preambles, automatic numbering, or cross-references.
Unsupported expressions remain text. Footnotes are not implemented. Fenced
code blocks have their own copy button, which copies only the code, without
the Markdown fence or language label.

Successful tool cards collapse after completion; failed or interrupted results
stay expanded. The path-only `host_read` and `host_list` calls are suppressed
from the web transcript to avoid low-value read noise; their results still reach
the model. Other tools, approvals, usage summaries, context reductions, and
terminal errors remain visible.

## Sessions and authentication

New server session IDs use a 128-bit OS-random suffix (`sess-web-<hex>`), not a
counter reset at startup, so new sessions do not reuse earlier server identities
when opening the same persistent store. ID generation fails explicitly if the
system random source is unavailable. IDs remain opaque and are not credentials;
legacy counter-based IDs remain valid inputs.

`POST /sessions` is called lazily on the first send. The provider/model choice
is bound to the runtime. The page remembers the current session id in browser
storage and reopens saved history after a reload. Server idle cleanup can later
remove the ephemeral runtime. If an idle conversation's next prompt is
explicitly rejected because the runtime no longer exists, Web restores the same
saved session and retries the prompt once with the same submission ID. If it cannot restore the session,
the draft stays in the composer. A network failure does not trigger a retry.
Reloading or closing the page does not cancel an active run. Reading durable
history never starts or reattaches a run; the Web client checks for a live run
after the background runtime restore.

While the window stays open, different sessions can run concurrently. Switching
conversations keeps each active session's event stream and queue follow-up
separate from the visible chat. The sidebar indicates background runs and
pending approvals; reopening the session shows its progress and exact approval
controls. If a background transcript reaches its in-memory limit, the client
marks it incomplete but keeps reading approvals and run outcomes. Queue
tracking resumes when the tab becomes visible again or the session is reopened.
Sending additional prompts to the same session still queues them.
Cancelling a run affects only its own session. Different sessions can still
share the same working directory; parallel changes to the same files are not
isolated by the conversation switch.

When the server starts with `--session-store DIRECTORY`, the sidebar lists saved
sessions from `GET /sessions`, reads bounded pages from
`GET /sessions/{id}/history`, restores context without replaying tools, and can
delete a saved session with `DELETE /sessions/{id}`. This also closes an open
runtime if it is idle; a run or attached event stream returns `409` without
deleting history. Titles come from the first saved user item. The Web client
shows the latest page (up to 100 records) without waiting for model setup.
Scrolling near the top loads one earlier page at a time while keeping the
reading position. The **Load earlier history** button also works when there is
no scrollable content.

The client calls `POST /sessions/{id}/restore` quietly after a brief pause on
the selected session. Each window runs at most one background restore at a time
and only the most recently selected view can queue the next one. If the runtime
is not ready, sending shows a status or retry action and keeps the draft; it
does not submit automatically. A failed model restore does not prevent reading
history. Filesystem effects and old
approval grants are never replayed. The provider/model/project binding is kept
in browser storage because the session checkpoint format does not carry Web
bindings; a different browser must select valid bindings before restoring.
An idle runtime opened with different provider/model/project settings is replaced
under the same saved identity, so the requested bindings take effect without a
server restart; stored history is reloaded and no tool is replayed. A live run or
attached event stream still refuses the change until it is idle.
Without `--session-store`, the list reports persistence as disabled.

The bearer token is entered in Settings and saved in same-origin `localStorage`
after a successful connection. The page reuses it on launch, sending it only in
the `Authorization` header for API calls and SSE reads, never in a URL or cookie.
Disconnect removes it, and a `401` clears the matching saved token. Network errors
do not erase it. If browser storage is blocked, the connection remains usable in
memory and the settings show that it could not be saved. The palette preference
is also persisted. Same-origin scripts can read the saved token; use only a
trusted browser profile. Different hostnames, ports, profiles, or isolated app
storage may require connecting once again.

While connected, the page checks `GET /health` every five seconds and again when
the window gains focus or the tab becomes visible. Two consecutive failures mark
the top-bar status as **Server unreachable**; the token, saved-session list, and
conversation stay in place, and an explicit **Retry now** action is offered. A
successful check restores the status, reloads the saved-session list, and asks
the foreground run for its snapshot again. `/health` does not authenticate, so a
rotated token is still detected by the next authenticated request's `401`.

The server permits one SSE subscriber per session. A second tab or client that
attaches while another is streaming receives `409`; the UI shows that conflict
and does not treat it as a run failure. Disconnecting an SSE read does not cancel
the run.

## Layout

The empty conversation shows what the next task will use (project and model)
and a short list of input tips; while disconnected it offers a Connect button
that opens Settings → Connection. The top bar shows the session's project chip
(only when projects are enabled), a plain-text title, and a connection status
dot; the selected model is shown only in the composer. Session titles drop
Markdown markers such as `**`, backticks, headings, and link syntax, but keep
single `*`/`_` characters.

The sidebar follows a flat thread-list layout: a New session row, then projects
as folder rows with their sessions indented as single-line titles. Selecting a
session highlights its row without moving it. A running session shows a spinner,
and a saved session whose runtime is still loaded on the server shows a small dot.
Model and status text stay in the row tooltip and accessible name. Add and delete
actions appear on hover or focus. A project's action menu stays available while a
run is active so Edit and Reveal in Finder remain reachable; Remove waits until
active work and history loads finish.
Without projects, sessions are listed directly under a Sessions label. Rows show
no timestamps because `GET /sessions` does not report one. **Settings** is the
last row of the sidebar; with the sidebar collapsed it is reached by expanding
the sidebar again (or from the Connect button while disconnected).

A panel-icon button at the start of the top bar toggles the sidebar. On wide
screens it collapses the sidebar and the choice is kept in `localStorage`
(`nxa.sidebar`). At 720px and below the sidebar is an overlay drawer that
starts closed; the backdrop, Escape, or choosing a session or Settings closes it. On wide
screens the sidebar's right edge is a resize handle (200–480 px, and at most half
the window). Dragging, or arrow keys while it is focused, changes the width;
double-click or Enter restores the default. The width is kept in `localStorage`
(`nxa.sidebar-width`). Consecutive assistant items after one user message share
a single speaker label. Approval cards compact after a decision. On narrow
screens the top bar stays on one row, with an icon-only New session button
and a status dot whose text remains available to assistive technology.

Keyboard focus uses local indicators rather than framing whole panels. Scrollable
content stays keyboard reachable, and keyboard focus is distinct from selection in
navigation and appearance settings. The composer frame highlights only while the
message field is focused; its tools highlight individually.

## Installed web app

The composer shows animated activity bars and a breathing outer border during
submission and active runs. Both stop on completion or disconnection; reduced
motion preferences disable the animation while keeping the activity indicator.

The page links a Web App Manifest with 192px and 512px icons and registers a
root-scoped Service Worker. The worker handles navigations only, fetching them
from the network; it never caches API responses or SSE frames. Installation is
therefore a standalone-window and launcher affordance, not an offline mode.

Chromium browsers may offer an install action and fire
`beforeinstallprompt`; Settings → About exposes a matching button. Other
browsers use their own Install or Add to Home Screen action. The local server
must still be running after launch. The installed app reuses its saved bearer
token where browser storage is shared, or requires connecting once if isolated.

## Projects and runtime mode

Project image previews use authenticated `POST /sessions/{id}/project-image`
with `{"path":"resources/assets/plot.svg"}`. Paths resolve against the session's
bound local project, not the currently selected project or the server's working
directory. An absolute path is accepted only within the canonical project root;
`file://`, traversal, symlinks, hard links, and protected paths are not supported.
PNG, JPEG, WebP, and SVG are limited to 4 MiB each. The server returns opaque,
non-cacheable bytes; the Web client decodes bytes as an image and draws them to
a canvas without attaching SVG markup or exposing a navigable SVG URL. Previews
load when visible (up to four per message); unavailable files keep their alt text.
History previews show the current file, not a saved snapshot of its bytes.

The operator must start the server with local real tools
(`--tools real --tools-root PATH`, plus `--auth-token-env`). The web client cannot
turn the scripted demo into real tools. `GET /projects` reports the mode:

- `development`: project/temp file operations and sandboxed commands are
  automatic; external file paths still require approval;
- `strict`: project reads are jailed and mutations/commands require approval;
- `fakes` and `container`: project selection is unavailable and no project paths
  are reported.

Project selection is part of the left sidebar, with the active project
highlighted. Selecting a different project while a session exists starts a new
session after confirmation; the previous session remains available in saved
history when persistence is enabled. The Settings
dialog manages project admission/removal, and a sidebar `+` shortcut opens that
section. On narrow screens the sidebar becomes a drawer and the composer exposes an
equivalent project selector.

The startup tool root is exposed as the reserved `default` project. Additional
projects are existing absolute directories admitted by `POST /projects`. Before
admission the server canonicalizes the path and refuses the filesystem root, the
user's home or any ancestor of it, common system roots, and known credential
directories. This is not secret detection; a project may still contain sensitive
files.

In Settings, **Choose folder…** calls authenticated `POST /projects/pick-folder`
with an empty object. A native directory dialog opens on the server's desktop,
not on a remote browser's device, and never uploads folder contents. macOS uses
`osascript`; Linux uses `zenity` or `kdialog` when installed. Unsupported/headless
environments return an explicit HTTP 503 diagnostic. One dialog at a time is
allowed (HTTP 409 for a second request), and the process is stopped/reaped after
two minutes. Cancellation returns `{"cancelled":true}`; a valid selection returns
its canonical `path` and folder `name`, after the same root safety validation.
Selection does not register a project or grant tools. The path field is read-only;
the separate **Add project** action sends `POST /projects`. An omitted or blank
`name` defaults to the folder name; a non-string name remains invalid. Existing
catalog entries retain their names and format. Picker cancellation/errors preserve
the draft and must not be retried automatically.

Project metadata is persisted in `projects.json` next to the user configuration,
with owner-only permissions on Unix. A missing configuration path keeps project
edits in memory only. The sidebar's project actions menu includes **Edit**,
which sends a name-only `POST /projects/{id}/rename` without changing the
project's ID, folder, or session bindings. The startup workspace name is saved
separately in `startup-project-label.json` and only applies to that root.
In the macOS workspace, **Reveal in Finder** selects the registered folder.
After confirmation, **Remove** calls `POST /projects/{id}/remove` to delete
the project's nxa sessions and catalog entry, without deleting its folder
or files. The startup workspace cannot be removed; an in-progress session
blocks removal. The catalog-only `DELETE /projects/{id}` still refuses a
root referenced by an open session. A session's project is fixed when the
session is created. The client sends the selected project id in
`POST /sessions`.

## Provider and model configuration

Settings uses a wide dialog with category navigation for Appearance, Connection,
Thinking, Projects, Providers, Models, and About. On narrow screens the navigation becomes
a horizontally scrollable row. Switching categories preserves unsaved form values.
Web dialogs share a compact title bar with a function-specific icon.
About displays the running server's package version from the additive `version`
field in `GET /config`; it is not the configuration schema's `revision`.

The Settings dialog can add or replace entries through
`POST /config/providers` and `POST /config/models`. These writes require a
configured server bearer token even when tools are scripted; an unauthenticated
demo server refuses them. Provider credentials are references: an
environment-variable name or a stored-entry name. The configuration document
itself has no field for a secret value.

For a stored reference, the optional `api_token` field on
`POST /config/providers` writes the value to `credentials.json` beside the
server's configured document. The file is parsed strictly before replacement,
written atomically with owner-only permissions on Unix, and never returned by
the API. An empty or control-character value is refused. Tokens require a stored
reference matching the provider id. The browser uses a password field that is
cleared after a successful save and never populated from server state.

`DELETE /config/providers/{id}` removes an unreferenced provider and, when it
owned the matching stored credential, removes that entry. A provider still named
by a model is a conflict. `POST /config/models/{old-id}` edits an existing
model, optionally changing its `id`. The new ID must be unused; favourites
and recents follow the rename. `DELETE /config/models/{id}` removes the entry
and its favourites and recents, not conversations or in-flight runs. These
model edits also require authentication. For a new model, an omitted `name`
uses its ID; `null` or a blank string also resets the name to the ID on edit.

The provider form also exposes an Enabled/Disabled status. Disabled providers
remain listed and configured, but their models are omitted from new-session
choices and the server refuses a direct selection with a static error. The
summary reports the effective flag. Existing sessions keep their bound adapter.

Updates retain optional context limits when the form leaves them untouched.
Model defaults and provider ownership are validated by `nxa-config`; an
unknown provider, dangling reference, invalid endpoint, or inconsistent context
window is refused with a static error. A provider replacement revalidates models
that inherit its default-model window. Successful writes use the normal atomic
configuration save.

Thinking exposes a global task-generation default through authenticated
`POST /config/thinking`, with optional provider/model overrides in their existing
forms. Choices are Default (inherit), On (low effort), and Off. Precedence is
model, provider, then global; all inherited defaults preserve existing behavior.
Only detected Ollama Direct / Chat Completions adapters currently support an
effective explicit override. Other adapters reject it instead of silently
ignoring it. Low effort may merely enable thinking on boolean-only models.
This control does not show/hide reasoning, remove historical traces, or change
summary thinking. See the [configuration contract](../contracts/05-configuration.md#provider-task-reasoning-effort).

Changes apply to new sessions. A live session keeps the provider adapter and tool
registrations created for it. Provider deletion does not affect sessions that
are already bound.

## Event handling

In the Web composer, sending while a run is active queues the prompt in that
session. Waiting prompts can be removed without entering the transcript.
Successful completion starts the next prompt after the previous event stream
releases its subscriber; cancellation, failure, or a rejected start pauses the
queue until Resume. A page refresh can recover the live inbox from the server;
the inbox is not persisted across a server restart.

The separate **Steer** action binds a message to the active run without
interrupting generation, tools, or approvals. It enters the transcript at the
next safe model boundary. An undispatched steer becomes a queued prompt when
its target run ends; if that run did not succeed, the queue pauses. Adapters
using opaque continuation defer steering rather than rewriting continuation.

`/btw <question>` in an existing session with a configured model opens a
standalone answer based on accepted conversation text. The answer dialog shows the
question, a loading state, the Markdown answer at message text size, usage, and
Copy answer / Done; a failure is shown in the dialog and the draft is kept.
Escape, the close button, or the backdrop dismisses it. It does not use tools,
enter session history, interrupt the current run, or enqueue a prompt.

In a bound local project with an eligible configured model, the assistant can
start background **Explore** jobs and collect them by job ID or by automatic
delivery. The child can only read, list, and search that project. The parent
model is the default; additional models require an administrator's
`server.exploration_models` allowlist. Collected results appear as ordinary
tool results. On Chat Completions, Explore uses `delivery: "steer"` by
default: a result that arrives before the originating task's next safe model
boundary appears as a separate Explore record. `queue`, or an undelivered
steer after a successful task, enters the session's pending list with its
job and status, then starts a read-only follow-up even if the page is idle.
The follow-up cannot start more children, and an unstarted result expires
after about a minute and is reported as expired rather than silently run.
A **Propose** child returns one suggested exact replacement; the parent
re-reads the file and may apply it with its normal patch tool. The child
never writes. An **Edit** child can patch only its explicitly assigned files
when the user authorizes Helper edits for that task. Edit cannot create, move,
or delete files or run commands, and always requires explicit Collect. See
[background delegation](../tasks/12-background-delegation.md) and
[writable Helpers](../tasks/15-writable-helpers.md).

`delegate_start` and `delegate_await` render as **HELPER** and **COLLECT**
cards showing the role and a compact task summary instead of raw JSON. An
expanded Helper card shows the latest assistant reply from Explore or Edit;
**Inspect** shows the same reply in a Markdown dialog that updates while open.
Collect results also offer an **Inspect** link for the final reply or verified diff.
While either view is open, the client polls
`GET /sessions/{sid}/runs/{rid}/helpers/{job}` for a bounded, non-consuming
preview. Live previews are in-memory only; completed replies can also be shown
from their saved Collect or delivered result. A collected result shows its
text, or a verified proposal as a diff, plus helper usage; output that is
not valid JSON keeps the raw view. While the parent runs, the composer counts
helpers it started that have not reported; after it ends, the count comes from
the inbox's `pending_child_results`. Helper usage is listed separately from the
parent's counters.

For Edit, Inspect and Collect also show host-observed file effects separately
from Markdown, even when the Helper fails or has no reply. Cancellation is not
rollback. Inspect may still update an unconfirmed result while a worker exits.
If a live receipt is no longer available, check the workspace; the client
does not treat a missing record as evidence that no changes applied.

**Enable agent teamwork** in the model menu is a browser preference sent as
`"delegation": false` on `POST /sessions` and `POST /sessions/{id}/restore`
when turned off; omitted means enabled. The server still decides eligibility
and returns the effective `delegation` boolean, which the menu explains when
the model cannot use helpers. Changing it in an existing session rebinds an
idle runtime the same way a model switch does, so it needs `--session-store`;
otherwise it applies to the next new session.

## Composer

The composer keeps text entry on top and controls in one row below: the
project selector (narrow screens only), the tool-mode chip, run status, and the
helper count on the left; the context meter, model menu, Steer (while running),
a round stop button, and a round send/queue button on the right. The native
model `<select>` is kept hidden as the data source.

In development mode the tool-mode chip is a menu with **Auto in project** and
**Read only**. With the message field focused, **Tab** switches between them
without moving the caret. **Tab** still opens the selected directory in the
file picker. **Escape**, then **Tab** moves to the next control; **Shift+Tab**
always moves backward. Read only sends `mode: "read_only"` with the new
submission; the server's existing runtime check denies mutations, commands, and
approval-gated tools for that run. Switching the chip affects new submissions only: active
runs and queued prompts keep the mode recorded when they were submitted, and
Steer rejects mode changes. Strict, fake, and container wiring keeps its
static `Ask first`, `Demo tools`, or `Container` label.

In **Auto in project**, eligible teamwork-enabled tasks show an **Allow helpers
to edit files** checkbox under the two modes. Choosing a mode keeps the menu
open so the checkbox can be reached immediately. It is unchecked by default, is
not a saved preference, and is consumed by the next Send or Queue, not by Steer.
Turning off teamwork or choosing **Read only** clears it. To avoid conflicting
writes, use Propose if another tool or editor is modifying the same files;
wait until Collect before running mutating validation on assigned files.

![Composer tool-mode menu with Auto in project selected and the one-task Helper checkbox checked](../images/web-composer-tools-mode.png)

The **context meter** shows the latest task request's
`estimated_input_tokens / context_window_tokens` as a ring and percentage. Its
popover adds the output reserve and the compaction trigger/target from the same
event. It is an nxa estimate, not provider usage, and has no
system/tool/message breakdown because the event does not carry one. It is
hidden until the session's first request and resets on a new or restored
session.

The **model menu** has Model and Effort submenus and the teamwork switch.
Effort edits the global default through the same form as Settings → Thinking;
the trigger shows the effective value for the selected model (model, provider,
then global override).

After a run, the **reply footer** offers copy (assistant text of that run),
a usage chip such as `Usage 57.3K tok`, and the local time. The usage popover
lists provider/model, cache hit rate, uncached and cached input, cache write,
output, helper usage, and history persistence. Chat Completions and Responses
count cached tokens inside input; Anthropic Messages reports them separately,
and the total follows the provider protocol. Popovers use the native Popover
API and are positioned by script with CSSOM, which the CSP allows.

The client consumes the existing event JSON without inventing additional wire
contracts:

| Event | Presentation |
| --- | --- |
| `run-started` | Running status |
| `user-steered` | User text accepted at an active run's model boundary |
| `child-completion` | Helper result card with its task, status, and helper usage; each job renders once |
| `assistant-text` | Incremental assistant text, keyed by turn and item |
| `assistant-reasoning` | Live thinking, keyed by turn and item; collapsed last-line preview, expandable scrolling text |
| `reasoning-redacted` | Compatibility status for older servers; no hidden content |
| `model-request-started/finished` | Waiting/status transitions; a task request's estimate updates the context meter |
| `model-response-discarded` | Warning notice |
| `context-reduced` | Informational notice |
| `tool-call-preview` | Preparing-tool status |
| `tool-started` | Tool card with safe arguments preview; adjacent commands in the same run reuse one row, showing the latest command until the group ends, then the command count |
| `tool-output` | Incremental bounded output |
| `tool-finished` | Typed status, effect, evidence, output, truncation |
| `approval-required` | Approval card with exact approval/call identities |
| `usage` | Stored for the reply footer; unknown values are never filled in |
| `run-finished` | Reply footer: copy, usage chip and breakdown, time; non-completed outcomes and `Save failed` remain visible, and typed error details expand on demand |

Command failures and missing results remain visible as status labels without
opening command output. Active command rows use a moving text highlight unless
the system requests reduced motion.
`host_search` appears as `SEARCH` with the query and search path when its
argument preview is available.
`EDIT` opens automatically only on success with a visible diff. It stays
collapsed by default without a diff, on failure, or without a final result.

Sequence numbers are tracked per run. Duplicate sequence numbers are ignored;
gaps produce an explicit incomplete-transcript notice. A terminal event always
marks the run finished even if another UI update is in flight. Late cancellation
or approval responses cannot overwrite a terminal status.

Live thinking is sent as plain text through the same authenticated run event
stream as assistant text. Each thinking item starts collapsed and follows its
last wrapped line. Expanding reveals the received text in a bounded scrolling
panel, which follows new output unless the reader scrolls up. Display is capped
at 200,000 characters per item with an explicit truncation notice. The display
does not enable model thinking or expose opaque provider state. Saved-history
responses still omit reasoning text; restoring a session does not restore these
live thinking panels.

Approvals are sent only with the identities from the live event. The optional
`session-directory` scope is offered only when the runtime published a directory.
After a decision request whose acceptance could be uncertain, the card's
controls stay disabled to prevent a duplicate grant. A known `401` rejection is
the exception: it did not apply a decision, so controls become available again
after reconnecting. A run that finishes before a decision disables the
remaining approval controls.

## Recovery and uncertainty

The server stream is not a durable replay log. On a stream failure the client:

1. retries a read-only SSE attachment at most twice with a short backoff;
2. queries the run snapshot;
3. if active, keeps the run active and offers an explicit reconnect;
4. if finalized, renders the snapshot outcome and marks that the terminal event
   was not received;
5. if the run is evicted or the snapshot cannot be read, shows an unknown state
   and blocks sending rather than assuming completion or failure.

Submission, approval, cancellation, and stream errors are not retried blindly.
A normal Send clears the composer immediately and displays a `YOU` message
marked `Sending…` until acknowledged. Queue and Steer show their pending input
outside the transcript. A definite rejection offers to restore the original
draft, attachments, and selected Skill without overwriting a newer draft.
A network failure after a submit request may mean the server accepted a run; the
UI says the outcome is unknown and does not silently submit again. Starting a
new session never claims to cancel work that may still be executing.

### Composer attachments

The composer can stage files from the file picker or a clipboard that exposes
real `File` objects. Nothing is transferred before Send or Steer. The
authenticated `POST /sessions/{id}/attachments` takes
`{"id":"<client batch id>","files":[{"name":"notes.txt","text":"…"}]}`. It
accepts at most four UTF-8 text files and 24 KiB of file text per batch. An
optional `images: [{"mime":"image/png","base64":"…"}]` carries up to four
PNGs or JPEGs for a configured model, at most 10 MiB per image and 20 MiB
combined. The browser sends images up to 10 MiB unchanged and converts larger
images to JPEG with a longest edge at most 2048 pixels before upload. The
server also accepts the previous single-image `image` field. Only the
attachment route has a larger HTTP body
allowance for the bounded wire encoding. Repeating a batch ID with identical
files is safe; using it for different files is rejected. Draft batches are
session-local, expire after ten minutes, and are not saved as files.

An optional `attachment_id` on `POST /sessions/{id}/runs` resolves the staged
files into labeled reference text before admission. The inbox bounds total
queued image bytes separately from queued text. Images use native provider
parts. Up to 192 KiB of image data per prompt can be retained for later turns.
Additional attachments have a separate, bounded image wire budget for the
current run. Their text and attachment markers are retained, but those image
bytes are not archived or replayed.
History never returns image bytes.
Chat Completions, OpenAI Responses, and Anthropic Messages encode images
without a per-model opt-in. The upstream service may reject or ignore an image;
nxa does not retry by removing the attachment. Image prompts use Send or
Queue, not Steer. Binary documents are not supported.
Single-image records remain readable by builds that support single images.
Older builds cannot read a store containing newer multi-image records.

## Known limits

- Saved history is available only when the server starts with
  `--session-store`; an active run is not reattached after reload. Snapshot
  recovery exposes final state, not lost event content.
- Web bindings are stored in the browser, not the server checkpoint. A different
  browser must select valid provider/model/project bindings before restoring.
- One SSE subscriber per session means multi-tab use can conflict.
- Retained event queues are bounded; saturated or evicted content is reported
  as incomplete, never reconstructed.
- Projects require local real tools. Container-mode per-project roots are not
  implemented. Local `@` completion browses relative names, not file contents.
- A project cannot be removed while a retained session still references it;
  sessions may remain for the idle-cleanup window after a run finishes.
- Stored project roots are revalidated at startup; a missing directory prevents
  startup until the catalog is corrected.
- The startup `--tools-root` is an operator decision and is not subjected to the
  stricter web-addition path checks.
- Provider/model removal is not exposed over HTTP. Existing sessions are not
  updated by configuration edits.
- Markdown is a deliberately bounded subset, not a full CommonMark or LaTeX
  implementation. Footnotes, nested list structures, raw HTML, and syntax
  highlighting are not rendered.
- Very long assistant items switch to plain text while streaming and may take a
  noticeable moment to format when the final Markdown pass runs.
- The demo wiring is test-only; no provider behavior is simulated beyond what
  `nxa-server` serves.
- Assets are served uncompressed. Release-size and transfer-size claims require
  a separate measured compression step.
- Browser support targets current evergreen engines; no compatibility matrix or
  accessibility audit has been completed.

## Validation

`cargo nextest run -p nxa-server --locked --offline` covers the embedded
assets, Host/Origin checks, API authentication, SSE flows, approvals, snapshot
contracts, project admission/persistence/binding, and provider/model upserts.
Browser checks during development covered model discovery, demo and
authenticated sessions, streaming text, Markdown headings/emphasis/lists/
quotes/tables/code and safe links, manual scrolling to the end during and after
streaming, hidden path-only read tools, tool cards, approve/deny, cancellation,
stream-loss retry and snapshot recovery, theme switching, disconnect/reconnect,
project add/select/remove, provider/model editing, and desktop/mobile layout.
These are local functional checks, not a security certification or browser
compatibility claim.
