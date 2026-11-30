# Tool Plugins

Status: Local command plugins are implemented for authenticated Web/desktop
servers. The external protocol transport and process-lifecycle sections remain
draft design. A plugin is an independently registered capability, not
necessarily a dynamically loaded library.

## Local command plugin v1

Authenticated Web servers using local real tools support declarative command
plugins. Open **Settings → Plugins** and import a JSON manifest:

```json
{
  "version": 1,
  "id": "project-checks",
  "tools": [
    {"name":"diff","description":"Check the working diff","argv":["/usr/bin/git","diff","--check"]},
    {"name":"history","description":"Show recent changes to a path","argv":["/usr/bin/git","log","-5","--",{"arg":"path"}]}
  ]
}
```

Import validates and saves the manifest disabled. Review the command arrays,
then enable the plugin and start a new session. Disabling revokes new launches
from older sessions on that server as well and invalidates pending approvals;
it does not terminate an already running process.
Re-enabling does not reactivate those old registrations. Remove a disabled
plugin before importing a replacement. The user catalog lives in `plugins.json`
beside the default user configuration, outside project discovery. Manage it
through one server instance; concurrent servers do not synchronize live grants.

Clients can use authenticated `GET /plugins` for inventory and `POST /plugins`
with `{"action":"import","manifest":…}` or `{"action":"enable|disable|remove","id":"…"}`.
Each successful reply contains `items`, with a `manifest` and `enabled` per entry.
There is no frontend code in the manifest and no SDK or MCP requirement.

IDs and tool names are at most 24 characters (lowercase ASCII letters, digits
and hyphens); the model sees a stable name such as `plugin_project-checks_diff`.
One catalog supports 64 plugin manifests, with up to eight tools and 16 KiB
per manifest. Up to 55 plugin tools can be enabled across the catalog. This
leaves nine of the 64 session slots for built-in, delegation, and archive tools.
A plugin with several tools uses one slot per tool. Enabling beyond the limit
returns `409`. If a stored catalog is already over the limit, new sessions
omit plugins until enough are disabled; the inventory reports a `warning`.
An `argv` starts
with a fixed absolute path and contains at most 16 elements. An `{"arg":"name"}`
entry consumes a required string as one argument, not shell source. Empty,
option-like, and control-bearing substitutions are refused. Use reviewed local
programs that do not interpret model arguments as code. Fixed arguments must not
contain credentials. Full commands that cannot be shown in bounded approval
previews are refused. Every invocation requires exact-call confirmation and
uses the existing strict project command sandbox, network policy, and output
limits. Read-only runs cannot invoke these tools. Fake and container modes,
standalone TUI, UI extensions, and bundled executable uploads are not supported
by this first version.

Each invocation gets a private writable `TMPDIR`, independent of project
writes. On macOS the host removes this directory when execution and normal
cleanup end; on Linux it is a private tmpfs in the command's sandbox. This
does not grant writes to the host's shared temporary directory or read
access to external application bundles.
On macOS a plugin can bind a Unix-domain socket under its private `TMPDIR`;
this does not grant IP listeners or access to sockets outside that directory.
The plugin also receives a private `HOME` under that directory, so caches,
profiles, and browser state do not read or write the operator's home.

On macOS a user may grant a disabled v2 plugin read-only access to one
external runtime directory in **Settings → Plugins**. Save the canonical
directory, review it, enable the plugin and start a new session. The grant
applies to all tools in that plugin and appears in the approval preview.
It cannot be set by a manifest; the authenticated management action is
`{"action":"set-read-directory","id":"…","directory":"/absolute/runtime"}`.
Disable first to revoke or replace it; send `null` to clear it. Use only
trusted runtime directories, not personal data or browser profiles.
Missing or moved grants fail closed rather than running without the grant.
A grant also allows the plugin to register private Mach bootstrap services,
which native application runtimes use for inter-process rendezvous; it does not
grant IP networking.

Chromium's own sandbox cannot initialize inside another macOS sandbox. Browser
MCP services therefore need Chromium's internal sandbox disabled through the
MCP service's own configuration and run under Nexus's sandbox instead. This is
an operator choice in the service command, never an automatic fallback or a
core plugin behavior. Do not apply it to untrusted browser binaries.

## Structured command plugin v2

Use v2 for a bridge or script that needs typed arguments or a longer text
value. The executable and all argv elements are fixed by the manifest:

```json
{
  "version": 2,
  "id": "docs",
  "tools": [{
    "name": "search",
    "description": "Search documentation with a list of result limits",
    "input_schema": {
      "type": "object",
      "properties": {
        "query": {"type": "string"},
        "limits": {"type": "array", "items": {"type": "integer"}}
      },
      "required": ["query", "limits"],
      "additionalProperties": false
    },
    "exec": {
      "argv": ["/usr/local/bin/docs-bridge", "search"],
      "input": "json-stdin"
    }
  }]
}
```

The existing [closed schema subset](../../crates/nexus-validation/src/lib.rs)
is checked at import; unsupported keywords and duplicate keys are rejected.
The tool receives one canonical UTF-8 JSON object (up to 16 KiB) on stdin,
terminated by EOF, with no newline or other framing. No model input is placed
in argv. Fields typed `integer` use plain integer notation on the wire (for
example, `1.0` becomes `1`); use plain integer literals for exact large values.
Approval displays the full command and JSON input, with a separate
24 KiB bound for the escaped display. If it cannot be displayed whole or
matches a secret marker, the invocation is refused rather than truncated.
Invalid invocation parameters report a tool denial without ending the run.
Do not put credentials in manifests or tool input. Cancel, timeout, and
partial-input errors do not claim rollback. Output is still bounded text.

For API import, `manifest` accepts either the JSON object or a JSON document as
a string. The Web client sends the original file text, so malformed or
duplicate keys reach the same strict validator as direct clients. Existing
v1 manifests keep their positional-argument format and behavior.

### Opt-in session process

A v2 manifest can instead include `session_argv`, a fixed absolute executable
and argument list shared by its tools, and set every tool's `exec.input` to
`json-session`. In this mode `exec.argv` holds fixed request arguments, not a
launch command. Each array permits up to 16 entries of 256 bytes each. Import
and approval show both the launcher and the fixed request arguments; calls
still require normal schema validation and are exact-call by default.

The sandboxed launcher receives UTF-8 lines `[sequence, [fixed, input]]` and
returns one line `[sequence, status, text]` per request. Status is `ok`,
`error` (tool failure, keeping the connection), or `closed` (state lost).
Request and reply lines are bounded to 32 and 64 KiB respectively, and reply
text to 16 KiB before the normal tool output budget. The bundled MCP bridge
owns the MCP protocol; this local framing is not MCP or an HTTP listener.

The host starts the process only on an approved invocation, serializes calls
without allowing a backlog, and caps live or retiring workers at eight per
host process. A process belongs to one plugin registration in one live
session. It retains a private temporary directory and home for that lifetime.
The host closes it on session release, revocation, call interruption, protocol
failure, or two minutes of inactivity. It allows bounded graceful transport
shutdown before killing the process group and retaining cleanup ownership.
In particular, Playwright needs EOF to close a browser in its own process
group. Restarting does not restore state or replay interrupted operations.
Existing one-shot manifests keep their previous execution behavior.

## Two Execution Paths

| Path | Registration and execution | Tradeoff |
| --- | --- | --- |
| Built-in Rust tool | Compiled into the host and registered through the tool port | Direct calls and lowest transport overhead; changing code requires rebuilding |
| External tool plugin | Separately launched program connected through a transport adapter | Cross-language extensibility; additional startup, process, and serialization costs |

Both paths implement the [tool contract](../contracts/02-tool.md). Built-in tools must not serialize their calls through an external protocol just to look like plugins. Pi keeps fast in-process extensions alongside MCP for the same reason; only the transport cost differs, not the policy boundary. See the [Pi reference](10-pi-reference.md).

A Rust trait is an in-process implementation interface, not a cross-language ABI. Python, Go, JavaScript, Rust executables, or other programs can participate if they implement a supported language-neutral protocol and their runtime is available.

This document covers tool plugins. Provider plugins, including API relay integrations, use the separate [provider contract](../contracts/01-provider.md) and [relay design](08-api-relay.md). Do not expose relay routing as an executable tool or force provider streams through MCP tool calls.

## External Transport

MCP over stdio is the preferred initial interoperability candidate. Keep it in an optional adapter, outside the domain contract. Select and document supported MCP versions and capabilities before implementation; the project currently claims no MCP compliance.

MCP stdio uses newline-delimited JSON-RPC messages on stdin/stdout, with logs on stderr. Implement the lifecycle and version/capability rules required by the selected protocol revision rather than assuming all versions share the same handshake.

Bound message sizes, pending requests, timeouts, and stderr retention. Drain pipes without unbounded allocation. Malformed frames, unexpected process exits, and unsupported capabilities need explicit outcomes.

Protocol support does not require every optional MCP capability. Do not silently enable sampling, resource fetching, remote transports, or other host actions merely because a plugin asks for them.

## Registration and Discovery

Use explicit user configuration to enable plugins. Do not scan and execute arbitrary repository files, download dependencies, or start every known plugin during startup.

A registration identifies the implementation, namespaced tool names, schemas, required host permissions, and resource limits. Cached descriptions are hints until the active implementation has been checked. Changed schemas or identities invalidate affected approvals.

Tool descriptions and annotations are untrusted metadata, not authorization or proof of read-only behavior. The host controls grants, available tools, and model-visible definitions.

## Process Lifecycle

Start a plugin on demand. Reuse an active process when useful instead of restarting an interpreter for every call, but bound retained processes and evict idle instances according to explicit policy.

Use a direct executable and argument list for plugin launch rather than shell interpolation. Pass only intended environment variables and credentials. The host owns child handles and handles cancellation, timeout, disconnect, and shutdown.

Restarting a plugin must not automatically replay an uncertain tool call. Recovery of a process and recovery of an operation are separate decisions.

## Initial Coding Tools

The coding distribution registers tools for scoped reading, search, patch application, and command execution. They live outside the core loop and use the same policy and outcome contracts as external tools.

Command execution is a high-impact capability, not a safe escape hatch around missing tool permissions. Large command output must remain bounded and visibly report truncation.

Under the default policy, approved project reads/searches are automatic; mutations and command execution require exact-call confirmation. This applies to both native and external executors. A headless consumer without an explicit approval handler receives a denial instead of automatic execution.

V2 session-process tools offer the Web user separate task and session approval actions
without changing existing manifests. An individual tool can override this with
`run_approval: false`; one-shot tools require `run_approval: true` to offer
them. None of these settings grant approval by themselves. An explicit grant
is held in memory for the active run or live session, keyed by the exact tool
identity and policy scope. Subsequent calls may
use different arguments, but each still passes ordinary schema, preview and
dispatch checks. The grant does not authorize other tools, read-only runs or
revoked registrations. Stopping the run ends a task grant; a session grant
can cover later runs in that session but is lost when its runtime is
released. Neither type of grant is restored from history.

## Deferred Mechanisms

Native dynamic-library loading, WASM execution, arbitrary runtime hooks, and automatic plugin installation are deferred. Add them only for a concrete need and after evaluating footprint, compatibility, lifecycle, and trust.

Untrusted plugin isolation is a separate design effort. A subprocess still normally has the user's ambient OS privileges.

## References and Related Documents

- [MCP specification](https://modelcontextprotocol.io/specification)
- [MCP stdio transport](https://modelcontextprotocol.io/specification/2026-07-28/basic/transports/stdio)
- [Tool contract](../contracts/02-tool.md)
- [Configuration](../contracts/05-configuration.md)
- [Security](06-security.md)
- [First-release defaults](decisions/01-first-release-defaults.md)
