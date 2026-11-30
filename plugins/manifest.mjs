import { constants, createReadStream } from 'node:fs';
import { access, realpath } from 'node:fs/promises';
import { isAbsolute } from 'node:path';
import { fileURLToPath } from 'node:url';
import { collect, fields, insist, INPUT_LIMIT } from './lib/common.mjs';
import { configuredProfiles, encodeProfiles } from './lsp/profiles.mjs';

const obj = (properties, required) => ({ type: 'object', properties, required, additionalProperties: false });
const str = maxLength => ({ type: 'string', minLength: 1, maxLength });
const num = (minimum, maximum) => ({ type: 'integer', minimum, maximum });
function checkPluginId(id, cfg) {
  if (!Object.hasOwn(cfg, 'pluginId')) return;
  insist(id === 'mcp-bridge' && cfg.lifecycle === 'session',
    'pluginId is only supported for session-mode MCP plugins.');
  insist(typeof cfg.pluginId === 'string' && /^[a-z0-9-]{1,24}$/.test(cfg.pluginId),
    'pluginId must contain 1–24 lowercase ASCII letters, digits, or hyphens.');
}

async function executable(path) {
  insist(typeof path === 'string' && isAbsolute(path), 'Use an absolute executable path.');
  await access(path, constants.X_OK);
  return path; // Executables such as rustup proxies may depend on the invocation name.
}

async function generate(id, cfg) {
  const node = await executable(cfg.node ?? await realpath(process.execPath));
  const entry = fileURLToPath(new URL('./run.mjs', import.meta.url));
  const tool = (name, description, input_schema, fixed) => ({
    name, description, input_schema, exec: { argv: [node, entry, id, ...fixed], input: 'json-stdin' },
  });
  let tools;
  let session_argv;
  insist(cfg.lifecycle === undefined || (id === 'mcp-bridge' && cfg.lifecycle === 'session') ||
    (id === 'lsp' && ['session', 'one-shot'].includes(cfg.lifecycle)), 'Invalid lifecycle for this plugin.');
  switch (id) {
    case 'checks':
      tools = [tool('check', 'Run a fixed Nexus project check: format or validation.',
        obj({ check: str(16) }, ['check']), [await executable(cfg.cargo)])];
      break;
    case 'git-review':
      tools = [tool('review', 'Summarize staged, unstaged and untracked changes (status), or show a staged or unstaged diff for one path.',
        obj({ view: str(16), path: str(2048) }, ['view']), [await executable(cfg.git ?? '/usr/bin/git')])];
      break;
    case 'lsp': {
      insist(cfg.rustAnalyzer === undefined || cfg.servers === undefined, 'Use either rustAnalyzer or servers, not both.');
      const legacy = cfg.servers === undefined;
      const profiles = configuredProfiles(cfg.servers ?? { rust: [cfg.rustAnalyzer] });
      for (const { command } of profiles.values()) await executable(command[0]);
      const fixed = legacy ? [profiles.get('rust').command[0]] : encodeProfiles(profiles);
      const position = { path: str(2048), line: num(1, 524288), column: num(1, 524288) };
      const specs = [
        ['navigate', 'Find a definition, declaration, type-definition, implementation, or references. Selects the configured server by file type. Use one-based UTF-16 coordinates.',
          obj({ operation: str(16), ...position }, ['operation', 'path', 'line', 'column'])],
        ['hover', 'Show type and documentation at a one-based UTF-16 cursor position. Selects the server by file type.',
          obj(position, ['path', 'line', 'column'])],
        ['document-symbols', 'List symbols in a workspace file, with their locations and containing symbols.',
          obj({ path: str(2048) }, ['path'])],
        ['workspace-symbols', `Search indexed workspace symbols by name. ${profiles.size > 1 ? 'Set language to ' : 'Configured profile: '}${[...profiles.keys()].join(', ')}.`,
          obj({ query: str(256), language: str(24) }, profiles.size > 1 ? ['query', 'language'] : ['query'])],
      ];
      if (cfg.lifecycle === 'one-shot') {
        tools = specs.map(spec => tool(...spec, legacy ? [fixed[0], spec[0]] : [spec[0], ...fixed]));
      } else {
        const launcher = fileURLToPath(new URL('./lsp/session.mjs', import.meta.url));
        session_argv = [node, launcher, ...fixed];
        tools = specs.map(([name, description, input_schema]) => ({
          name, description, input_schema, exec: { argv: [name], input: 'json-session' },
        }));
      }
      break;
    }
    case 'docs-fetch': {
      const origins = cfg.origins ?? ['https://nodejs.org', 'https://doc.rust-lang.org', 'https://docs.rs'];
      insist(Array.isArray(origins) && origins.length && origins.length <= 8 &&
        origins.every(value => {
          const url = new URL(value);
          return url.protocol === 'https:' && url.origin === value;
        }), 'Use exact HTTPS origins without paths or credentials.');
      tools = [tool('fetch', 'Read public documentation from an explicitly allowed HTTPS origin.',
        obj({ url: str(2048) }, ['url']), origins)];
      break;
    }
    case 'mcp-bridge': {
      const { selectedTools } = await import('./mcp-bridge/setup.mjs');
      if (cfg.lifecycle === 'session') {
        insist(Array.isArray(cfg.tools) && new Set(cfg.tools.map(spec => spec?.server)).size === 1,
          'A session MCP manifest must select tools from exactly one server.');
      }
      const selected = await selectedTools(cfg);
      if (cfg.lifecycle === 'session') {
        const bridge = fileURLToPath(new URL('./mcp-bridge/session.mjs', import.meta.url));
        session_argv = [node, bridge, ...selected[0].command];
        tools = selected.map(({ name, description, input, fixed }) => ({
          name, description, input_schema: input, exec: { argv: fixed, input: 'json-session' },
        }));
      } else {
        tools = selected.map(spec => tool(spec.name, spec.description, spec.input, [...spec.fixed, ...spec.command]));
      }
      for (const [index, spec] of selected.entries()) {
        if (spec.runApproval !== undefined) tools[index].run_approval = spec.runApproval;
      }
      break;
    }
    default: throw new Error('Unknown plugin.');
  }
  const manifestId = id === 'mcp-bridge' && session_argv ? cfg.pluginId ?? 'mcp-session' : id;
  const manifest = JSON.stringify({ version: 2, id: manifestId, session_argv, tools });
  const commands = tools.map(({ exec }) => exec.argv);
  if (session_argv) commands.push(session_argv);
  insist(commands.every(argv => argv.length <= 16 && argv.every(arg => arg.length && Buffer.byteLength(arg) <= 256 &&
    !/[\p{Cc}\p{Cf}\p{Zl}\p{Zp}]/u.test(arg))), 'A fixed argv element is invalid or exceeds 256 bytes; shorten paths or MCP selections.');
  insist(Buffer.byteLength(manifest) <= INPUT_LIMIT, 'Manifest exceeds 16 KiB.');
  return manifest;
}

try {
  const [id, path, mode, ...extra] = process.argv.slice(2);
  insist(id && !extra.length && (!mode || (id === 'mcp-bridge' && ['--list', '--check'].includes(mode))),
    'Usage: node plugins/manifest.mjs PLUGIN [config.json] [--list|--check (MCP only)]');
  const cfg = path ? JSON.parse((await collect(createReadStream(path), INPUT_LIMIT)).toString()) : {};
  fields(cfg, ['node', 'cargo', 'git', 'rustAnalyzer', 'servers', 'tools', 'origins', 'lifecycle', 'pluginId']);
  checkPluginId(id, cfg);
  if (mode === '--list') {
    const { discover } = await import('./mcp-bridge/setup.mjs');
    console.log(JSON.stringify(await discover(cfg), null, 2));
  } else {
    const manifest = await generate(id, cfg);
    console.log(mode === '--check' ? 'MCP preflight passed; no manifest imported and no tool invoked.' : manifest);
  }
} catch (error) {
  console.error(error.code === 'ERR_MODULE_NOT_FOUND' ? 'Install the MCP plugin dependencies with npm ci in plugins/mcp-bridge.'
    : error.code ? 'Cannot access the configuration or start/contact a configured service.' : String(error.message).slice(0, 300));
  process.exitCode = 1;
}
