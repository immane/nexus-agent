# Configuration Contract

Status: Implemented subset, revision `1` for operational settings. Provider/model configuration remains a separate revisioned document.

## Effective Configuration

Represent configuration with explicit typed profiles, not an unrestricted runtime map. Relevant groups are:

- Provider profiles: direct or relay implementation, protocol adapter, endpoint, model/mapping, assigned secret reference, known capabilities, conservative overrides.
- Tool registrations: enabled identities/revisions, approved resource scope, effect policy, and limits.
- Plugin launch profiles: executable/arguments, permitted environment, protocol selection, process limits.
- Runtime policy: turn/call/concurrency limits, deadlines, queue/output budgets, approval handling.
- Session policy: automatic local persistence outside the project, explicit restoration, optional explicitly selected ephemeral mode, durability, retention.
- Frontend policy: presentation bounds, refresh behavior, and output sanitization.

The implementation MUST choose one documented representation and revision policy rather than introducing multiple parsers for hypothetical needs.

## Accepted Defaults

- Permit scoped project reads/searches subject to host restrictions; require confirmation for model-directed mutations and all command execution.
- Deny confirmation-required headless calls when no explicit approval handler is configured.
- Save sessions automatically outside the project; begin a new conversation and restore history only on request.
- Provide the full-screen TUI and headless entry point over one runtime.
- Use API profiles and external credential references; browser account login/OAuth is deferred.
- Register existing relay services as provider plugins; local relay execution remains an optional later boundary and never mandatory startup work.

These are product defaults, not names of implemented enum variants, config keys, or CLI switches. Loading history must not reapply old grants or replace the current credential/profile policy implicitly.

## Resolution and Validation

Operational settings resolve as profile built-ins, optional `/etc/nxa/base.jsonc` (or `NXA_BASE_CONFIG`), then ordered repeatable `--config-overlay` files. `--base-config` replaces the base path. Shared profiles are only `tui` and `server`. A file such as `benchmark.jsonc` is an ordinary settings file with the same schema and can be passed through the existing base/overlay options; there is no benchmark-specific path, option, or environment variable. These settings are separate from the provider/model document and are never written back by the TUI. UserConfig remains strict JSON; its migration/save behavior is unchanged.

Revision-1 operational JSONC is a JSON object with `"revision": 1` and optional `defaults`, `profiles`, and `tui` objects. `defaults` and each `profiles.tui` / `profiles.server` object may contain `runtime`, `provider`, `server`, `tools`, `launch`, and `tui` objects. Each layer is partial and omitted fields inherit preceding values, including nested frontend/theme fields. The same shape applies to every file name, including the checked-in [`config/benchmark.jsonc`](../../config/benchmark.jsonc) example; filename extensions do not select a parser. Plain operational JSON remains valid. Existing operational TOML must be converted to JSONC; operational settings have no TOML dependency.

JSONC accepts only JSON plus `//` line comments and `/* */` block comments. Comment recognition is string-safe: comment markers inside JSON strings remain literal content, including escaped quotes and backslashes. Trailing commas and other JSON5 extensions are rejected. For example, a partial layer is:

```jsonc
{
  "revision": 1,
  "defaults": {
    "runtime": {
      "max_tool_output_bytes": 131072
    }
  },
  "profiles": {
    "tui": {
      "runtime": {
        // Override only the TUI turn budget.
        "max_model_turns_per_run": 96
      }
    }
  }
}
```

Top-level `tui` is also supported for shared presentation settings. Within a layer, defaults apply first, then top-level TUI settings, then the selected profile. `tui.theme`, `tui.display`, `tui.input`, and `tui.render` objects are deeply merged with preceding settings before typed deserialization and validation. The checked-in [`config/base.jsonc`](../../config/base.jsonc) lists all default presentation fields.

Every `Limits` field can be overridden: `max_model_turns_per_run`, `max_tool_calls_per_run`, `max_tool_calls_per_turn`, `run_timeout_seconds`, `tool_timeout_seconds`, `retained_context_items`, `max_arg_assembly_bytes`, `max_tool_output_bytes`, `event_data_capacity`, `event_control_capacity`, `max_concurrent_ops`, and `approval_expiry_seconds`. Provider settings include `connect_timeout_seconds` (10), `context_discovery_timeout_seconds` (10), `fallback_call_timeout_seconds` (600), and `retry_backoff_seconds` ([1, 2, 5, 10, 30, 60]). All provider deadlines must be between 1 and 86,400 seconds, matching adapter validation. Retry arrays contain 1–8 nondecreasing delays, each between 1 and 3,600 seconds.

Server lifecycle settings use `defaults.server` or `profiles.server.server`: `max_connections` defaults to 64 (range 1–64), `max_sessions` to 128 (1–128), `session_idle_seconds` to 1800, and `session_cleanup_interval_seconds` to 60 (durations 1–86,400 seconds). Admission caps may be reduced but cannot exceed the existing hard ceilings. Pending session reservations count toward admission. Settings are installed before session creation and are not hot-reloaded. Idle expiry is rechecked during removal; active work, streams, external owners, and concurrent activity still prevent eviction. Eligible sessions are removed on a subsequent periodic cleanup pass, not exactly at the expiry instant. Bind address, authentication, and tool policy are unchanged.

`server.exploration_models` is an optional array of additional configured model
IDs allowed for read-only Explore jobs in bound local Web/desktop projects and
live local TUI sessions. The default is empty: only the parent's bound model is
allowed. An alternate model must be requested explicitly, and enabling a model
on another provider permits sending the child brief and its project read
results to that provider. The TUI reads the active profile's `server` section;
set `defaults.server` or `profiles.tui.server` to allow alternate TUI child
models.

Tool settings use `defaults.tools` or `profiles.tui.tools` / `profiles.server.tools`. `list_entry_limit` defaults to 10,000 (range 1–10,000); `search_file_bytes` defaults to 1,048,576 bytes per file (range 1–1,048,576). These are startup snapshots, not model-call arguments. Strict, development, and container file tools apply the same reductions without changing scope, protected paths, or approval policy. Listing beyond its entry budget reports truncation; enumeration precedes sorting, so no sorted-prefix guarantee is made. Search beyond its file budget reports truncation and omits an incomplete trailing UTF-8 character while retaining the valid prefix. Each search also stops after 100,000 scanned directory entries or 268,435,456 total bytes read, whichever comes first; results found before the stop are returned with `[search stopped: scan budget reached]` or `[search stopped: read budget reached]`. Windows listing accepts the configured entry limit without an additional platform ceiling. Worker protocol version 2 carries mandatory validated budgets; stale workload images must be rebuilt and fail explicitly instead of ignoring reductions. See [container compatibility](../../containers/README.md#worker-protocol-compatibility).

`tools.network_access` is a boolean, default `true` (changed from the previous implicit offline local default). Explicit `--network enabled|disabled` in TUI/server overrides the operational layers before session construction and effective-config output; duplicate flags and non-boolean JSON values, including `null`, fail. False disables external IP networking for tool subprocesses, not provider networking or discovery. Local online exec shares host reachability; container online exec retains the experimental public-egress policy. Disabled containers use a gateway with `--network none` and local-only readiness. Network policy belongs to the session owner and is deliberately omitted from v2 file-worker budget messages; this addition requires no worker protocol/image rebuild. User provider/model configuration and Web mutations cannot change it. See [network boundaries](../design/16-tool-network-access.md).

Launch defaults use `defaults.launch` or the selected profile’s `launch`: `execution` (`local`/`container`), `strict_tools`, `tools_root`, `server_port`, `server_tools` (`fake`/`real`), `session_store`, and `auth_token_env` (environment-variable name only). Explicit CLI options take precedence. A missing field or JSON `null` is treated as omitted and inherits the preceding layer; `null` does not clear an inherited value. `server_port` is a `u16` (0–65535); `server_tools`, `server_port`, `session_store`, and `auth_token_env` affect only the server, while `execution`, `strict_tools`, and `tools_root` are consumed by the frontends that support them. Relative `tools_root` and `session_store` paths are interpreted from the process working directory. Path strings must be nonempty, at most 4096 bytes, and contain no NUL; environment-variable names must be 1–128 ASCII letters, digits, or underscores. Container image references remain in the existing user configuration or CLI and retain their existing startup validation. Launch values are startup defaults; strict mode can only be tightened by configuration, and authorization/workspace validation remains in the existing execution paths. Configuration stores no bearer-token value.

Both frontends accept `--check-config` and `--print-effective-config`. Effective output is plain JSON with `runtime`, `provider`, `server`, `tools`, `launch`, and `tui` objects, without comments. This diagnostic output is the resolved operational-configuration snapshot, including the explicit tool-network CLI override, not other final startup arguments or user-config image selection. Unknown keys, duplicate keys, unsupported revisions, malformed files, and invalid values (including inactive profiles) fail explicitly. Files are limited to 65,536 bytes, enforced during bounded reads before parsing. An absent conventional system base is allowed; an explicitly configured base or overlay that cannot be read is an error.

Validate revisions, selected profiles, numeric bounds, references, and incompatible settings before dispatch. Unknown mandatory settings fail explicitly. Deferred secrets or integrations may report not-ready status, but startup must not pretend unsafe or invalid configuration is ready for execution.

Bound configuration size and processing. Do not perform network discovery, package installation, repository-wide scanning, or plugin launch during ordinary configuration loading.

## Credentials

Use secret references such as named environment variables or approved secret-store entries. Resolve credentials only for the selected integration when needed. Never serialize secret values into session history, debug dumps, or public errors.

The authenticated Web provider API may add or replace a stored credential for an
existing or new provider id. The value is written to `credentials.json` beside
the server's configured document, never into the configuration document or its
redacted summary. The file is strictly parsed before replacement, written
atomically with owner-only permissions on Unix, and limited to 16 KiB per value.
On first save, missing configuration directories are created with owner-only
permissions on Unix; existing directory permissions are unchanged.
Values containing control characters are refused so they cannot alter HTTP
headers. Provider deletion removes an owned stored entry when it is no longer
referenced; a provider still named by a model is refused. Credential cleanup
failure after configuration deletion is reported explicitly rather than hidden.

External plugins receive only explicitly allowed environment and credentials. A host provider secret is not implicitly available to every tool. A missing credential should produce a safe actionable failure, not silent fallback to another service.

A relay receives only the credential reference assigned to its profile. Do not embed secret values in stored endpoints or forward another provider's key automatically. Endpoint/routing changes require destination, compatibility, and credential-scope validation. No network authentication, relay probing, or local-relay launch belongs in ordinary startup configuration loading.

## Limits

The implemented operational settings cover all runtime `Limits` fields listed above, provider deadlines/retry backoff, server admission/lifecycle settings, tool list/search budgets, and typed frontend presentation settings. Omitted values retain their code-defined profile defaults.

User overrides remain subject to host validation and policy. Zero, negative, overflowing, or incompatible values require defined semantics; they cannot accidentally disable a safety limit. Large legitimate workloads may use explicitly increased budgets without changing global defaults.

## Snapshots and Changes

Capture a consistent effective configuration for each run and approval. Treat tool identity/schema and relevant policy revisions as part of approval validity.

Configuration changes MUST NOT silently alter an active call's arguments or capabilities. Revocation takes effect before subsequent dispatch, and affected pending approvals are invalidated. Replacing a plugin implementation or widening scope requires explicit revalidation/authorization.

A frontend or plugin cannot change host policy by emitting content. Loading an old session does not restore old grants automatically.

### Current user-config save behavior

Server and TUI write the user-config document through one update path: take
a cross-process lock (`.nxa-config.lock` beside the file), re-read the latest
document, apply the single intended change, save with atomic replacement and
refresh the in-memory copy. Their concurrent edits therefore combine instead
of the last rename silently discarding the other's change. `nxa config` takes
the same lock only for its final check and replacement, and refuses to save if
the file changed while the user was editing. Waiting for the lock is bounded to
about two seconds and then reports that the configuration is busy. If the
latest document cannot be read, the change is kept in memory and reported as
unsaved; nothing is written. Stored-credential writes take the same lock in
their own directory. In-memory copies are refreshed only when that process
writes; reads between writes can still see an older document.

The packaged Windows Beta commits the same provider/model document and a
separate credential map together in a private Local AppData snapshot. It
publishes a fresh name and retires the previous file by handle. Explicit
external provider documents stay read-only.

A model's `name` is optional in the provider document. An omitted or
blank name displays the model `id` and sends that ID to the provider.
If the vendor ID differs from the local ID (for example, it contains
punctuation not allowed in local IDs), set the vendor name explicitly.

The shared revision-2 user config may also contain `container_images`, an object
with optional `gateway` and `workload` local Docker image references. References
are validated as bounded nonempty strings, not as immutable digests, because
local tags are resolved to Docker image IDs at container startup. CLI image
flags override their respective config fields. Startup only inspects local
images; it never pulls or builds them.

### Provider task reasoning effort

The optional `task_reasoning_effort` field is supported at the user-config root,
on a provider, and on a model entry. It controls newly generated task thinking,
not display or historical replay. The default is inheritance at every level:
old documents retain their existing behavior and no new field is sent on the
wire merely because this feature exists.

| Value | Meaning |
| --- | --- |
| omitted or `"inherit"` | Inherit the next lower-priority setting; at the root, preserve adapter defaults |
| `"low"` | Request thinking at low effort; boolean-only models may simply enable thinking |
| `"none"` | Request no thinking output, where the model permits it |

Resolution order is **selected model entry > provider > global > adapter
default**. Existing provider overrides therefore retain priority over a new
global choice. When no model entry id is selected, only provider/global values
are used; vendor names are not guessed to match model entry ids. The canonical
saved representation omits inherited fields. Explicit `null`, non-string values,
and other strings are rejected in stored documents.

For example, adding `"task_reasoning_effort": "none"` to a single model entry
affects only that model's new bindings, without changing other providers. Putting
the same field at the root supplies a global fallback to all inheriting models.
Leave it omitted (or `"inherit"`) to keep the current installation unchanged.

Only detected Ollama Chat Completions endpoints currently support this fallback;
explicit provider/model overrides require `"adapter": "direct"` and
`"protocol": "chat_completions"`. An effective global override on an unsupported
selected adapter also fails explicitly, rather than being silently ignored.
The adapter enforces endpoint support. The fallback applies only when a request has no
explicit reasoning hint. Summary requests retain their explicit hint regardless
of these settings.
Neither setting guarantees a strict reasoning-token or time bound, and no
measured performance or task-quality improvement is claimed. The independent
`show_reasoning` preference only controls local display of returned reasoning;
it does not enable or disable model thinking.

The redacted configuration summary includes each field only when configured.
`POST /config/thinking` requires exactly one `task_reasoning_effort` field and
sets the global choice. Provider/model updates through `POST /config/providers`
and `POST /config/models` preserve an omitted field. Explicit `"inherit"` or
`null` clears an API override (unlike stored documents, which omit unset fields).
Authenticated Web Settings exposes the global choice and provider/model
overrides. Configuration writes retain the existing save-failure behavior:
an error reports failed durability even if the in-memory update is already live.

Changes apply to new Web sessions; existing adapter bindings are unchanged.
The TUI resolves the same precedence from its per-run selection snapshot;
restart it to load external configuration-file edits. Historical accepted
reasoning remains archived and encoded by the existing adapter behavior.

### Provider availability

The optional provider-level `enabled` boolean defaults to `true`; the saved
document omits the field when enabled so existing documents keep their shape.
Setting it to `false` keeps the provider, its models, endpoint, and credential
configured, but new session selection is refused with a static diagnostic. The
redacted summary always reports the effective flag. Web and TUI resolution both
enforce it. Disabling a provider does not alter sessions that are already bound
to it, and an update that omits the flag preserves the previous value.

For Ollama 0.32.14, the OpenAI compatibility conversion maps `"none"` to
`think=false`; model support and actual compliance must still be verified.
References: [versioned conversion source](https://github.com/ollama/ollama/blob/v0.32.14/openai/openai.go)
and [thinking controls](https://docs.ollama.com/capabilities/thinking).

## Compatibility and Privacy

Version stored configuration independently from provider and external-plugin protocols. Explain migrations and reject unsupported required formats instead of inferring them.

Safe configuration summaries MUST redact secrets and sensitive launch arguments. Do not send local configuration files or diagnostics to a provider merely to explain a configuration error.

## Required Tests

Cover precedence, invalid bounds, oversized input, missing/deferred secrets, incompatible profiles, revocation, changed tool identities, secret redaction, controlled plugin environments, and offline startup without plugin execution.

Verify accepted defaults, isolated relay credentials, manual-only history restoration, and denial of headless confirmation-required calls without a handler. Concise implementation must retain validation of mutable policy at dispatch rather than spreading repeated immutable checks across adapters.

## Related Documents

- [Execution design](../design/02-execution.md)
- [Tool plugin design](../design/04-tool-plugins.md)
- [Performance design](../design/05-performance.md)
- [Security design](../design/06-security.md)
- [API relay design](../design/08-api-relay.md)
- [TUI and headless design](../design/07-tui.md)
