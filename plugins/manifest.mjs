import { constants, createReadStream } from 'node:fs';
import { access, realpath } from 'node:fs/promises';
import { isAbsolute } from 'node:path';
import { fileURLToPath } from 'node:url';
import { collect, fields, insist, INPUT_LIMIT } from './lib/common.mjs';

const obj = (properties, required) => ({ type: 'object', properties, required, additionalProperties: false });
const str = maxLength => ({ type: 'string', minLength: 1, maxLength });
const num = (minimum, maximum) => ({ type: 'integer', minimum, maximum });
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
  switch (id) {
    case 'checks':
      tools = [tool('check', 'Run a fixed Nexus project check: format or validation.',
        obj({ check: str(16) }, ['check']), [await executable(cfg.cargo)])];
      break;
    case 'git-review':
      tools = [tool('review', 'Summarize staged, unstaged and untracked changes (status), or show a staged or unstaged diff for one path.',
        obj({ view: str(16), path: str(2048) }, ['view']), [await executable(cfg.git ?? '/usr/bin/git')])];
      break;
    case 'lsp':
      tools = [tool('navigate', 'Find a Rust definition or references in this workspace; use one-based UTF-16 line and column.',
        obj({ operation: str(16), path: str(2048), line: num(1, 524288), column: num(1, 524288) },
          ['operation', 'path', 'line', 'column']), [await executable(cfg.rustAnalyzer)])];
      break;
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
      tools = (await selectedTools(cfg)).map(spec => tool(spec.name, spec.description, spec.input, spec.argv));
      break;
    }
    default: throw new Error('Unknown plugin.');
  }
  const manifest = JSON.stringify({ version: 2, id, tools });
  insist(tools.every(({ exec }) => exec.argv.length <= 16 && exec.argv.every(arg => arg.length && Buffer.byteLength(arg) <= 256 &&
    !/[\p{Cc}\p{Cf}\p{Zl}\p{Zp}]/u.test(arg))), 'A fixed argv element is invalid or exceeds 256 bytes; shorten paths or MCP selections.');
  insist(Buffer.byteLength(manifest) <= INPUT_LIMIT, 'Manifest exceeds 16 KiB.');
  return manifest;
}

try {
  const [id, path, mode, ...extra] = process.argv.slice(2);
  insist(id && !extra.length && (!mode || (id === 'mcp-bridge' && ['--list', '--check'].includes(mode))),
    'Usage: node plugins/manifest.mjs PLUGIN [config.json] [--list|--check (MCP only)]');
  const cfg = path ? JSON.parse((await collect(createReadStream(path), INPUT_LIMIT)).toString()) : {};
  fields(cfg, ['node', 'cargo', 'git', 'rustAnalyzer', 'servers', 'tools', 'origins']);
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
