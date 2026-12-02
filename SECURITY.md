# Security Policy

## Supported versions

nxa is in the `0.4.0` beta series and has no stable release. Security fixes
target `main`; older releases and experimental builds do not receive separate
security maintenance. Scoped milestone acceptance, CI, and benchmark results
are not evidence of production or cross-platform security readiness.

## Reporting a vulnerability

Do not report suspected vulnerabilities in a public issue, discussion, or
pull request. Use **Report a vulnerability** on the
[repository's Security page](https://github.com/immane/nxa/security) when
private reporting is available. Otherwise, use any private contact method
listed on the [maintainer's profile](https://github.com/immane) to request
a channel before sharing technical details.

Include, where possible:

- the affected version or commit, OS and architecture, frontend, and relevant
  tool, plugin, or network settings;
- the expected protection, observed behavior, and potential impact;
- a minimal reproduction using synthetic data or a disposable workspace; and
- relevant logs or screenshots with secrets, private source, and personal data removed.

Please allow time for investigation and coordinate disclosure with the
maintainer. There is no published response-time guarantee or bug bounty.

## Scope and safe testing

Report issues in behavior that ships, such as authentication, approval or
scope enforcement, credential handling, provider data routing, or unsafe
rendering of untrusted model and tool output. Draft designs are not security
guarantees. Test only systems, accounts, endpoints, and data you own or have
explicit permission to use. Prefer disposable workspaces and local mocks;
avoid destructive actions, denial of service, and access to other users' data.
Report third-party dependency issues upstream as well, and describe their
nxa-specific impact in the private report here.

## Security boundaries and limitations

- **Local server.** HTTP is unencrypted and binds to `127.0.0.1`. Real tools
  or configured providers require authentication. The bearer token grants
  server-wide API access, including session inspection, tool approvals, and
  configuration changes; loopback does not isolate other local processes.
  The Web client can remember the token in same-origin browser storage. Use
  a trusted profile and do not expose or forward the service to other users
  or networks.
- **Local tools.** Development mode does not prompt for project/temp file
  operations or sandboxed commands with project/temp write scope. Built-in
  file access or declared command writes outside those roots require approval.
  Development-mode commands can read beyond the project; known credential-path
  protections are not exhaustive. `--strict-tools` narrows reads and requires
  confirmation for mutations and commands. A project root is not an OS
  sandbox. Local `host_exec` refuses to run without a working OS sandbox.
  The recorded [macOS and Linux checks](docs/tasks/08-architecture-migration.md)
  cover specific cases, not general hostile-code containment. Cancellation does
  not undo changes or establish that every descendant has terminated.
- **Tool networking.** Local tool networking is on by default, even in strict
  mode. Online tools can reach services on the host or local network and can
  transmit data they can read. `--network disabled` restricts tool networking,
  not provider requests or discovery. See the
  [tool network notes](QUICKSTART.md#tool-network-access) for platform limits.
- **Plugins and Helpers.** Web and desktop can enable
  [local command plugins](docs/design/04-tool-plugins.md), including an optional
  bridge to selected local MCP tools. Use only trusted executables and services;
  approval and the command sandbox do not make them safe to run as hostile
  code. Plugin task and session grants are scoped to one tool and are not
  restored from history. [Edit Helpers](docs/tasks/15-writable-helpers.md)
  require explicit per-task opt-in and may patch only assigned project files.
  Their reservations coordinate nxa's built-in mutations, not editors, shells,
  or other processes.
- **Experimental containers.** The opt-in backend mounts the selected
  workspace read/write and is not a validated isolation boundary. Docker
  Desktop and benchmark results do not verify native Linux host/LAN,
  metadata, DNS/IPv6, or public-egress behavior. Use only disposable workspaces
  without secrets or valuable data. See the
  [container validation notes](containers/README.md#validation-status).
- **Credentials and workspace data.** Provider requests may include prompts,
  attachments, source, and tool results. Use only endpoints authorized to
  receive that data. Stored provider keys are in an owner-only plaintext file,
  not an encrypted vault. Treat saved sessions, reports, and benchmark
  artifacts as sensitive and redact them before sharing.
