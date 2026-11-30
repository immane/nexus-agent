# Optional Nexus command plugins

These standalone Node.js ESM programs use Nexus command-plugin v2. They are
not Cargo workspace members, are not bundled in the DMG, and are never
loaded automatically. Node.js 24 LTS is recommended; Node.js 22 also works.
Only the MCP bridge needs npm dependencies, installed separately.

## Install and import

1. Copy this directory (including `lib/` and all five command directories) to
   a stable location readable by the Nexus command sandbox. On macOS, a
   trusted operator-managed location under `/usr/local/share` is one option.
   Node, Git, Cargo, language servers, and their required files must also be
   accessible to the sandbox. A runtime installed only under your home
   directory may not be accessible from other workspaces. Do not loosen
   sandbox policy to use these plugins.
2. Use the `manifest.mjs` in the **installed** directory, not a separate
   checkout, so the generated executable and script paths match the install.
   It writes one compact manifest to stdout:

   ```sh
   node /usr/local/share/nexus-plugins/manifest.mjs git-review > git-review.json
   node /usr/local/share/nexus-plugins/manifest.mjs docs-fetch > docs-fetch.json
   node /usr/local/share/nexus-plugins/manifest.mjs mcp-bridge ./mcp.local.json > mcp-bridge.json
   ```

   An optional JSON configuration can specify `"node"` (absolute path; default
   is the running Node executable). Keep the installation files and these
   configurations trusted. Review their contents again when replacing them.
3. In authenticated local Web/Desktop, open **Settings → Plugins**, import the
   manifest, review its fixed command and input schema, and enable it. Start a
   new session. Changes to tool selections require regenerating the manifest
   and disabling/removing the old entry before importing the replacement.
   If you imported an earlier manifest, remove that disabled entry and
   generate a new one: plugin IDs and their model-visible tool names changed.

Calls still require exact-call approval and use the host's sandbox, network
policy and deadline. Even tools that only read data are command plugins and
cannot run in Nexus read-only mode. Returned text is untrusted data. Do not
put credentials in manifests or setup JSON. Prefer trusted workspaces and
local tools; for example, Cargo tests can execute project code.

## Tools

| ID | Configuration | Input |
| --- | --- | --- |
| `git-review` | Optional absolute `git` path; defaults to `/usr/bin/git`. | `{"view":"status"}` separates staged, unstaged and untracked files. `{"view":"unstaged","path":"src/lib.rs"}` or `staged` gives a bounded diff for a literal workspace-relative path. |
| `checks` | Required absolute `cargo` path. The toolchain and offline dependencies must already be available in the sandbox. | `{"check":"format"}` runs the workspace format check. `{"check":"validation"}` runs Nexus's targeted validation integration tests; it is bounded, not a substitute for CI. Builds requiring a cold toolchain or cache may be unavailable or time out. |
| `lsp` | Configure absolute paths to installed stdio language servers. Starts the server for each file type on demand and reuses it in the Nexus session. | Navigate to definitions, declarations, type definitions, implementations and references; show hover info; list file symbols; search workspace symbols. See below. |
| `docs-fetch` | Optional `origins` list of exact public HTTPS documentation origins. Defaults to `https://nodejs.org`, `https://doc.rust-lang.org`, and `https://docs.rs`. Requires tool networking. | `{"url":"https://nodejs.org/en/learn"}`; accepts bounded plain text, Markdown, or best-effort HTML-to-text. Redirects are checked before following. No browser, login, or JavaScript execution. |
| `mcp-bridge` | Required local stdio service configuration and hand-selected tools, described below. | The selected MCP tool's supported typed arguments, or an explicit mapping. Returns bounded text, including textual resource contents, links and structured results; binary blocks are omitted. |

Use a separate setup JSON for Cargo or rust-analyzer, for example
`{"rustAnalyzer":"/usr/local/bin/rust-analyzer"}`, then pass it as the second
argument to `manifest.mjs`. Paths here are examples, not installed dependencies.

**macOS limitation:** The Apple Command Line Tools Git tested here could run
standalone, but failed inside Nexus's strict sandbox because it opens
`/dev/null` read/write. The `/usr/bin/git` launcher can also fail to locate the
developer tools under that sandbox. Do not treat a standalone Git test as
proof that `git-review` works inside Nexus with your Git installation.

### Multi-language code navigation with LSP

#### Detect or install servers

Run this on the machine hosting Nexus, outside the Nexus sandbox. Use a
trusted `PATH` and run setup with the Node executable you intend Nexus to use.
By default it only looks for executables; it does not launch servers, contact
the network, or write files. It writes JSON to stdout and reports missing
profiles on stderr. Omit `--profile` to detect every supported profile:

```sh
node /usr/local/share/nexus-plugins/lsp/setup.mjs \
  --profile typescript --profile python --profile clang > lsp.local.json
```

To install missing servers, choose an absolute, operator-managed directory
that Nexus can read while sandboxed. Setup shows the packages and asks before
installing; `--yes` confirms explicitly for scripts without a terminal.

```sh
node /usr/local/share/nexus-plugins/lsp/setup.mjs \
  --profile typescript --profile python \
  --prefix /absolute/path/to/nexus-language-servers --install > lsp.local.json
```

The installer uses npm for **TypeScript/JavaScript, Pyright, Bash and YAML**,
with fixed direct package versions and lifecycle scripts disabled. It reuses
servers found on `PATH` or previously installed under the given `--prefix`.
For other profiles, install the listed server separately and rerun setup.
Missing profiles are omitted from the output; if no server is found or an
install fails, no JSON is emitted. A failed install leaves its directory for
inspection; setup does not overwrite it. Detection is not a launch or sandbox
test: a shim or server may still need a toolchain, configuration, or a
read-only sandbox grant. Use a new output filename if keeping an old config.

#### Configure manually or review generated JSON

Save a setup file such as `lsp.local.json` with the profiles you want. Each value
is a fixed argv: an absolute executable path followed by any arguments it needs
for stdio. Paths below are examples; use your actual installation.

```json
{
  "servers": {
    "rust": ["/usr/local/bin/rust-analyzer"],
    "typescript": ["/usr/local/bin/typescript-language-server", "--stdio"],
    "python": ["/usr/local/bin/pyright-langserver", "--stdio"],
    "go": ["/usr/local/bin/gopls"],
    "clang": ["/usr/local/bin/clangd"]
  }
}
```

Generate and import the manifest from the installed copy:

```sh
node /usr/local/share/nexus-plugins/manifest.mjs lsp ./lsp.local.json > lsp.json
```

| Profiles | Example server executables |
| --- | --- |
| `rust`, `typescript` (JS/TS/JSX/TSX), `python`, `go`, `clang` (C/C++/Objective-C) | `rust-analyzer`, `typescript-language-server`, `pyright-langserver` or `basedpyright-langserver`, `gopls`, `clangd` |
| `java`, `csharp`, `kotlin`, `swift`, `dart`, `zig` | `jdtls`, `csharp-ls`, `kotlin-language-server`, `sourcekit-lsp`, `dart language-server --protocol=lsp`, `zls` |
| `ruby`, `php`, `lua`, `bash`, `elixir`, `haskell`, `ocaml` | `ruby-lsp`, `intelephense`, `lua-language-server`, `bash-language-server start`, `elixir-ls`, `haskell-language-server-wrapper --lsp`, `ocamllsp` |
| `vue`, `svelte`, `astro` | `vue-language-server`, `svelteserver`, `astro-ls` |
| `html`, `css`, `json`, `yaml`, `terraform`, `docker` | `vscode-html-language-server`, `vscode-css-language-server`, `vscode-json-language-server`, `yaml-language-server`, `terraform-ls serve`, `docker-langserver` |

These are routing profiles, not bundled server binaries. Check each installed
server's stdio flags and runtime requirements. For example, the TypeScript
server needs a TypeScript installation, normally in the project; a rustup shim
alone does not install rust-analyzer. JDT LS and other servers with caches or
runtime dependencies may need a trusted wrapper that uses the private
`TMPDIR`/`HOME` and selects the toolchain. No project file can supply a launch
command. The manifest records the fixed argv; LSP calls never install servers
or change the host sandbox. Configure only trusted servers and projects:
individual servers can load project configuration or extensions.

The old `{"rustAnalyzer":"/absolute/path/to/rust-analyzer"}` setup still works.
To replace an imported `lsp` manifest, first disable and remove it; its ID and
existing tool names have not changed.

| Tool | Example input |
| --- | --- |
| `navigate` | `{"operation":"type-definition","path":"src/lib.rs","line":10,"column":5}`. Operations are `definition`, `declaration`, `type-definition`, `implementation`, and `references`. Support depends on what the installed server advertises. |
| `hover` | `{"path":"src/lib.rs","line":10,"column":5}` for type and documentation text. |
| `document-symbols` | `{"path":"src/lib.rs"}` for the file outline, including containing symbol names when provided. |
| `workspace-symbols` | `{"query":"MyType","language":"rust"}` for one profile's index. Omit `language` only when one profile is configured. |

Positions are one-based UTF-16; paths are relative to the selected workspace.
Navigation and symbol results omit non-workspace locations, including symlinks
out of the workspace. Results show how many entries were omitted when filtered
or capped. Hover text is capped separately. These tools do not edit files.

Each server starts on the first approved call that needs it. Document tools
choose the profile by filename or extension and give the server the latest file
on disk. Servers receive the Nexus project root; choose a package as your Nexus
project if its server needs that package as the root in a monorepo. There is no
unsaved editor state. Up to four servers stay warm per Nexus session; opening a
fifth evicts the least recently used. A failed server does not reset the other
servers, and no failed request is replayed. Cold indexes can give incomplete
results. Available operations depend on the respective server; this plugin does
not provide background diagnostics. Rust build scripts, proc macros and checks
on save remain disabled. Add `"lifecycle":"one-shot"` before generating the
manifest if you want a fresh server for each call instead.

### Select MCP services and tools

Install the locked dependencies in the **installed** `mcp-bridge` directory:

```sh
npm ci --ignore-scripts --prefix /usr/local/share/nexus-plugins/mcp-bridge
```

Use trusted local executable paths. The `--list`, `--check` and manifest
generation commands start configured programs **as your user outside the
Nexus sandbox** to inspect their schemas. They do not call any MCP tool.
Passing preflight does not guarantee sandbox compatibility: both the
service and its data must be reachable inside Nexus. For example, on macOS
the official filesystem server may fail if it cannot canonicalize a file
path through a sandbox-restricted ancestor.
The bridge forwards the private `TMPDIR` assigned by Nexus to local MCP
servers, but external application bundles are still subject to sandbox read
permissions.

```json
{
  "servers": {
    "team-docs": ["/usr/local/bin/team-docs-mcp"],
    "api-docs": ["/usr/local/bin/api-docs-mcp", "--stdio"]
  },
  "tools": [
    {
      "name": "team-search",
      "server": "team-docs",
      "tool": "search_docs",
      "description": "Search the engineering handbook.",
      "fixed": { "library": "engineering" }
    },
    {
      "name": "api-read",
      "server": "api-docs",
      "tool": "read_page",
      "description": "Read a page in the public API handbook.",
      "fixed": { "library": "public-api" },
      "map": { "id": "page_id" },
      "inputSchema": {
        "type": "object",
        "properties": { "id": { "type": "string" } },
        "required": ["id"]
      },
      "example": { "id": "install" }
    }
  ]
}
```

```sh
node /usr/local/share/nexus-plugins/manifest.mjs mcp-bridge ./mcp.local.json --list
node /usr/local/share/nexus-plugins/manifest.mjs mcp-bridge ./mcp.local.json --check
node /usr/local/share/nexus-plugins/manifest.mjs mcp-bridge ./mcp.local.json > mcp-bridge.json
```

Only the selected entries become Nexus tools (up to eight). For a compatible
MCP schema, the bridge derives the Nexus schema and removes fixed fields from
model input. If a constraint cannot be represented (for example `pattern`,
`enum` or `$ref`), supply a Nexus-compatible `inputSchema` and an `example`;
optional `map` entries map Nexus parameter names to MCP parameter names.
The complete outgoing arguments are still checked against the live MCP schema.

The fixed command, service alias, MCP tool name, schema fingerprint, mapping
and fixed arguments appear in the manifest and approval. The final command
has up to 16 argv elements, each up to 256 bytes. Import itself does not start
any service. At call time, the bridge starts the selected process in the
existing Nexus sandbox, verifies that the tool and its schema still match,
makes one call, then closes the connection. Regenerate and re-import if
the schema changes. This is the default one-shot behavior. Do not include
credentials in the configuration.

The bridge is service-agnostic: it runs the reviewed command without injecting
service-specific flags or environment variables. Put those settings in the
service's configuration or in an operator-managed launcher referenced by the
setup JSON.

For a service such as Playwright that starts another program, a selected tool
may list up to four `requiredFiles` as absolute paths (within the same argv
budget). The bridge checks they can actually be read **inside the sandbox
before starting the service**. This does not grant access. For the default
Chrome installation on macOS, the check for the reported startup failure is:

```json
{
  "name": "visit-example",
  "server": "playwright",
  "tool": "browser_navigate",
  "requiredFiles": [
    "/Applications/Google Chrome.app/Contents/Frameworks/Google Chrome Framework.framework/Versions/Current/Libraries/libaperitif.dylib"
  ]
}
```

This catches the known missing permission without launching Chrome. It is not
a full browser compatibility test; other dependencies may still fail.

### Browser services on macOS

Nexus always runs command plugins inside its mandatory macOS sandbox. Chromium's
own sandbox cannot start inside another macOS sandbox, so start Chrome-launching
MCP services with Chromium's internal sandbox disabled through the MCP server's
own configuration. Nexus's outer sandbox, approvals, read-only grant and
private temporary/home directories remain in force. Do not apply this to
untrusted browsers or services.

For Playwright MCP, configure its `browser.launchOptions.args` and pass the
file with `--config` in the server command. Store both the config and launcher
in a trusted directory already readable inside the sandbox, such as
`/usr/local/share/nexus-mcp-services/` on macOS:

```json
{ "browser": { "launchOptions": { "args": ["--no-sandbox"] } } }
```

For this example, save the following operator-managed launcher as
`/usr/local/share/nexus-mcp-services/playwright-launch.sh`, outside the MCP
bridge installation. It
uses the private `TMPDIR` supplied by Nexus for Chromium's macOS socket
and for automatically named Playwright artifacts:

```sh
#!/bin/sh
case "${TMPDIR:-}" in
  /*) ;;
  *) printf '%s\n' 'Playwright MCP requires an absolute TMPDIR.' >&2; exit 1 ;;
esac
if [ ! -d "$TMPDIR" ]; then
  printf '%s\n' 'Playwright MCP TMPDIR does not exist.' >&2
  exit 1
fi
export MAC_CHROMIUM_TMPDIR="$TMPDIR"
exec "$@" "--output-dir=${TMPDIR%/}/playwright-output"
```

```json
{
  "servers": {
    "playwright": [
      "/bin/sh", "/usr/local/share/nexus-mcp-services/playwright-launch.sh",
      "/usr/local/bin/node", "/usr/local/lib/node_modules/@playwright/mcp/cli.js",
      "--config", "/usr/local/share/nexus-mcp-services/playwright.json", "--headless", "--isolated"
    ]
  },
  "tools": [{
    "name": "visit-example",
    "server": "playwright",
    "tool": "browser_navigate",
    "requiredFiles": [
      "/Applications/Google Chrome.app/Contents/Frameworks/Google Chrome Framework.framework/Versions/Current/Libraries/libaperitif.dylib"
    ]
  }]
}
```

Then grant this plugin read-only access to `/Applications/Google Chrome.app` in
**Settings → Plugins**, as described above. Each invocation receives a private
`TMPDIR` and `HOME`; the bridge forwards them to the MCP service. Use an
installed Chrome channel rather than assuming a bundled browser is available
in the private `HOME`. Do not point the service at your personal Chrome profile.

The launcher passes `--output-dir` inside the invocation's private `TMPDIR`.
This keeps automatically named snapshots and logs out of the workspace.
Without it, Playwright MCP can load the page but fail the tool call when
resolving `.playwright-mcp/page-*.yml` in the workspace, particularly on macOS
external volumes. This workaround does not grant workspace writes or change
Playwright's handling of artifact errors. Scratch files are cleaned up when the
invocation (or plugin session) ends. Omit `filename` in `browser_snapshot` to
receive the snapshot inline instead of relying on a scratch file.

Existing Nexus Playwright registrations that relied on the bridge to set
`MAC_CHROMIUM_TMPDIR` need the launcher too. Add the two launcher entries to the
service command in the setup JSON, regenerate and re-import the manifest, and
start a new Nexus session. If running
`--list` or `--check` outside Nexus, ensure `TMPDIR` is set to an existing
absolute temporary directory.

### Keep a browser open across approved calls

Add `"lifecycle": "session"` to the MCP setup JSON and select tools from just
one server. For example, keep `browser_navigate` from the macOS example and add
these entries to the `tools` array (keep the Chrome `requiredFiles` probe on
each entry if you want an early diagnostic whichever tool starts first):

```json
[
  {
    "name": "click",
    "server": "playwright",
    "tool": "browser_click",
    "inputSchema": {
      "type": "object",
      "properties": { "target": { "type": "string" } },
      "required": ["target"],
      "additionalProperties": false
    },
    "example": { "target": "#confirm" }
  },
  {
    "name": "snapshot",
    "server": "playwright",
    "tool": "browser_snapshot"
  }
]
```

The explicit click schema exposes only `target` and avoids Playwright MCP
0.0.86's unsupported optional `enum` fields. Run the same `manifest.mjs
mcp-bridge` command; it now emits a separate `mcp-session` manifest. Import it,
set its own Chrome read-only grant while it is disabled, enable it, and start a
new Nexus session. Disable the one-shot plugin if you no longer need it.

To register multiple configurations side by side, generate a separate
manifest for each setup JSON and give each a distinct `"pluginId"` (1–24
lowercase ASCII letters, digits, or hyphens). If omitted, the ID remains
`mcp-session`. Set a distinct description on equivalent tools so the model
can tell which instance to use. Import and enable each instance separately;
each has its own approval and session state. The normal plugin tool limits
still apply.

Session-mode MCP tools offer **Allow this tool for this task** and **Allow this
tool for this session** at the first Web approval, including in existing
manifests. **Approve once** remains the
default; enabling a plugin does not grant task approval. Set
`"runApproval": false` on a selected tool that should always require a fresh
review, or `"runApproval": true` to offer task approval for a one-shot tool.
The grant can cover new arguments for the same tool and policy scope. It
does not authorize other tools. Task approval ends when the task stops;
session approval also covers later tasks in the same live chat and is lost
when the runtime is released or the server restarts. Neither is restored
from history. For a script evaluator, the grant is not limited to the first
page or origin.

For example, use IDs `browser-headless` and `browser-headed` for two otherwise
similar Playwright setups, and pass `--headless` only to the first. The model
selects `plugin_browser-headless_navigate` for background work or
`plugin_browser-headed_navigate` when the user needs to observe or interact
with the browser. Follow-up tools must use the same ID; choosing another tool
set does not switch or transfer an existing browser session.

The three tools in this example are an allowlist, not a Playwright limit.
Use `--list` to inspect the installed server, then explicitly select the tools
you want (up to eight in total). In Playwright MCP 0.0.86, `browser_evaluate`,
`browser_console_messages`, `browser_network_requests`, `browser_press_key`,
`browser_tabs`, and `browser_take_screenshot` are available without `--caps`.
For diagnostics, omit `filename` to get console or network output inline.
The bridge forwards text only; adding `browser_take_screenshot` does not
make image blocks visible in Nexus.
Treat page evaluation as code execution in the browser page, and avoid
exposing signed URLs or credentials in tool output.

In one Nexus session, approve navigation to a trusted test page, then approve a
click using a target from its snapshot. A follow-up snapshot sees the same page.
The bridge launches only on the first approved call. Its private profile is not
shared across Nexus sessions or restored from chat history. Nexus closes the
connection when the runtime session is released, the plugin is disabled, the
call is interrupted, or the process is idle for two minutes. A subsequent call
can start a fresh browser but will not replay the previous action. The verified
macOS Playwright setup requires tool networking enabled, even on a `data:` page:
this Playwright version also connects over a Unix socket. The session plugin
does not override the host's network setting.

Use reviewed services and tools; the bridge cannot enforce a tool's advertised
semantics. This version does not implement HTTP transport, authentication,
standalone `resources/read`, prompts, or server persistence across sessions.

## Test

```sh
node --test plugins/tests/*.test.mjs
npm ci --ignore-scripts --prefix plugins/mcp-bridge
node --test plugins/mcp-bridge/test/*.test.mjs
```

Tests use temporary Git repositories, a fake project-check executable, mock
LSP/MCP processes, and injected HTTP responses. They require no provider
credentials or live services.
