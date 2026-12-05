//! `nxa-server`: loopback HTTP frontend for the agent runtime (M0-test scope).
//!
//! TEST-ONLY. This crate transports the same runtime command/event port the
//! TUI uses over plain HTTP/1.1 on loopback, with server-sent events for the
//! live stream. It is never real configuration: the demo wiring uses
//! scripted [`nxa_fakes`] doubles (no provider credentials, no network
//! egress beyond loopback, ephemeral sessions by default), and the server binds
//! `127.0.0.1` only. Real tools and configured providers require a bearer
//! credential; only the test-only fake demo may use APIs unauthenticated.
//! The built-in static web shell and health endpoint are public. The
//! credential holder can submit, approve, and cancel. Do not expose this
//! server to a network.
//! The binary caps concurrent connection threads at 64; sessions are capped
//! at 128 and excess creation is rejected (`503`) rather than evicting
//! runtime state. Requests have a 60-second total read deadline and writes
//! have a 30-second timeout. These are resource bounds, not caller
//! authentication or product security guarantees. Session removal and
//! independent pending cross-run event bounds remain unresolved. Usage
//! attribution is capped at 128 outstanding runs; new bound-model runs receive
//! `503` until terminal events release entries. SSE subscriptions for unknown
//! or no-longer-retained runs receive `404` before attaching.
//! The binary sweeps sessions idle for 30 minutes once per minute, but only
//! when no request/subscriber owns them and the runtime is confirmed finalized
//! or has never started. Completed usage is settled before a subsequent run
//! replaces the retained snapshot and during safe session reclamation.
//! Cross-run SSE retention is bounded to 4,096 events / 1 MiB plus one
//! 2 MiB overflow reserve per session; saturated streams close with a
//! backpressure comment and run admission returns `409` until drained.
//!
//! `--session-store DIRECTORY` explicitly opens a private [`nxa_session::FileSessionStore`]
//! before listening; failure aborts startup without falling back to memory.
//! [`Server::set_session_store`] attaches one shared [`nxa_runtime::SessionStoreHandle`]
//! to all subsequently created runtimes. This retains original accepted source
//! items and tool-operation records (including their full contents), not just
//! summaries. Use a dedicated private directory, for example
//! `nxa-server --session-store run/session-store`. Omit the option to preserve
//! memory-only behavior. This does not add session listing or restore HTTP APIs.
//!
//! # Protocol (v1, unstable, test-only)
//!
//! - `GET /health` -> `{"status":"ok"}`.
//! - `POST /sessions` -> `201 {"session": "<id>"}`. One
//!   [`nxa_runtime::Runtime`] per
//!   session: sessions never alias runs, calls, or approvals, and a second
//!   session is never blocked by the first. An optional
//!   `{"provider": "<id>", "model": "<id>"}` body binds the session to a
//!   configured provider served by the real OpenAI-compatible adapter;
//!   without it the session serves the demo script. An optional
//!   `"project":"<id>"` binds the session's local tools to an admitted
//!   project root; `"default"` selects the startup `--tools-root`. Unknown
//!   identities fail before any run is minted, and a missing credential
//!   fails without network touch.
//! - On the authenticated Windows desktop, `POST /sessions/desktop-selection`
//!   accepts `{"session":"<id>"}` or `{"session":null}` and returns `204`.
//!   This remembers a view for the startup checkout only. `GET /sessions`
//!   exposes it as `last_session` when present in the saved listing, or
//!   `null` otherwise; neither route restores a runtime or an approval.
//! - `POST /sessions/{sid}/runs` with `{"input": "...", "profile?": "..."}`
//!   -> `201 {"reply":"Accepted","run":"..."}` on acceptance,
//!   `409` while the session's run slot is busy, `400` on invalid input.
//!   Storage refusals return `503` with a safe `error` message. An unresolved
//!   write requires reopening the store and restoring history, not blind retry.
//! - `GET /sessions/{sid}/snapshot?run=<rid>` -> `200` with the bounded
//!   snapshot, or the reply status (`404` for unknown runs).
//! - `POST /sessions/{sid}/runs/{rid}/cancel` -> the runtime reply.
//! - `POST /sessions/{sid}/runs/{rid}/approve` (or `/deny`) with
//!   `{"approval": "<aid>", "call": "<cid>"}`: the exact runtime identity
//!   collected from the `approval-required` event. The server never infers
//!   or completes identities; mismatches are rejected (`404`) or reported
//!   (`409`) by the runtime, exactly as over the in-process port.
//!   Approval additionally accepts `"scope":"session-directory"` for
//!   the runtime-published directory in development mode (default: once).
//! - `GET /sessions/{sid}/runs/{rid}/events` -> `text/event-stream`. One
//!   subscriber per session at a time (`409` while one is attached); each
//!   event is emitted once as `data: {...}` with the per-run sequence in
//!   `id:`, a `: ping` comment every idle window, and the connection closes
//!   after that run's terminal event. Sync history first via `/snapshot`:
//!   the stream only carries events from attach time. Delivered sequences
//!   stay contiguous even when the runtime dropped presentation events or
//!   exhausted its control budget, so the stream cannot signal that loss
//!   itself: after the terminal event, query `/snapshot` and treat
//!   `content_truncated: true` as an incomplete event record.
//!
//! Enum names in JSON are the Rust `Debug` forms and are NOT a stable
//! contract. Error bodies are static diagnostics; rejected input is never
//! echoed.
//!
//! # Dependency justification
//!
//! # User configuration
//!
//! The server holds one [`nxa_config::UserConfig`], installed by
//! [`Server::set_config`] together with the file it is saved to.
//! [`Server::new`] alone starts from the empty default document with no
//! path, so every configuration-dependent route behaves as not-ready
//! rather than guessing an identity.
//!
//! - `GET /config` -> `200` with the redacted summary: providers, models,
//!   favourites, and recents. Credential *references* (variable names) are
//!   included because the document cannot hold a value.
//! - Provider/model selection is fixed at `POST /sessions` session creation.
//!   Submit may omit those fields or repeat the exact binding; conflicting
//!   values and live selections on a demo session are `400`. A selected
//!   provider whose credential does not resolve is `503` during creation.
//!   An accepted run records its bound model and, at terminal completion,
//!   marks that model recently used and saves the file. A failed save is
//!   logged and never changes the run's outcome.
//! - `POST /config/favourites` with `{"id": "<model id>"}` -> `200` with
//!   the resulting list; `400` for an unknown model, `409` for a full list,
//!   `500` when the save fails.
//! - `DELETE /config/favourites/{mid}` -> `200` with the resulting list;
//!   `404` for an id that is not a favourite. The transport admits
//!   `DELETE` alongside `GET` and `POST`, so this route is reachable.
//! - `POST /config/providers` and `POST /config/models` add or replace one
//!   validated entry by identity. Credential bodies carry an environment or
//!   stored-reference name only, never a value. Optional context fields retain
//!   their previous values when omitted. The reply is the redacted summary.
//!   Changes affect newly created sessions; existing runtimes keep their
//!   original adapters and tool roots.
//! - `GET /projects` reports whether local real tools are enabled, the tool
//!   mode, the reserved startup workspace, and admitted project roots. It
//!   exposes no project paths in fake or container mode.
//!   `network_access` reports the startup tool-network setting (`null` for
//!   fake tools and Windows read/list-only mode); it does not describe
//!   provider networking or a live toggle.
//! - `POST /projects` with `{"name":"...","path":"/absolute/dir"}` admits one
//!   existing canonical directory. The filesystem root, home/ancestor paths,
//!   and known credential directories are refused. `DELETE /projects/{id}`
//!   removes an unused project and refuses the startup workspace or a root
//!   still referenced by a retained session. Projects are stored in
//!   `projects.json` next to the user configuration with owner-only
//!   permissions; no path is persisted when no configuration path exists.
//!
//! # Dependency justification
//!
//! `serde_json` only encodes/decodes the HTTP API. `tokio` only drives the
//! runtime port from blocking connection threads (`rt`, `rt-multi-thread`,
//! `time`, `sync`, `macros`); sockets stay plain blocking `std::net` I/O,
//! so there is intentionally no `net`/`io-util` async I/O and no HTTP
//! framework. `nxa-fakes` supplies the test-only demo wiring.
//! `nxa-tools` supplies opt-in real filesystem and sandboxed exec tools.
//! `--tools real` defaults to development mode with `--tools-root` as the
//! project (default: working directory): project/temp operations are automatic,
//! external file access requires approval/session directory grants, and exec
//! has broad non-protected reads but bounded writes and no network.
//! `--strict-tools` retains jailed reads and approval-required writes/exec.
//! `nxa-config` owns the configuration document, its strict parse, its
//! atomic save, and credential *references*; the server resolves a
//! reference at submit time and never handles the value beyond that
//! single lookup.

#![forbid(unsafe_code)]

mod attachments;
mod auth;
pub mod http;
pub mod json;
#[cfg(unix)]
mod project_picker;
pub use nxa_config::projects;
pub mod server;
mod web;

pub use server::{Server, Session, ToolsMode};
