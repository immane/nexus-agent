import { collect, INPUT_LIMIT, OUTPUT_LIMIT, insist } from './lib/common.mjs';
import { run as checks } from './checks/index.mjs';
import { run as review } from './git-review/index.mjs';
import { run as navigation } from './lsp/index.mjs';
import { run as web } from './docs-fetch/index.mjs';

const plugins = new Map([
  ['checks', checks], ['git-review', review], ['lsp', navigation],
  ['mcp-bridge', async (...args) => (await import('./mcp-bridge/index.mjs')).run(...args)], ['docs-fetch', web],
]);
try {
  const [plugin, ...fixed] = process.argv.slice(2);
  insist(plugins.has(plugin), 'Unknown plugin.');
  const input = await collect(process.stdin, INPUT_LIMIT);
  let value;
  try { value = JSON.parse(new TextDecoder('utf-8', { fatal: true }).decode(input)); }
  catch { throw new Error('Expected one UTF-8 JSON object on stdin.'); }
  const signal = AbortSignal.timeout(plugin === 'lsp' ? 45_000 : 25_000);
  const { failed, ...result } = await plugins.get(plugin)(fixed, value, signal);
  const output = JSON.stringify(result);
  insist(Buffer.byteLength(output) <= OUTPUT_LIMIT, 'Rendered result exceeds its output limit.');
  process.stdout.write(`${output}\n`);
  if (failed) process.exitCode = 1;
} catch (error) {
  const missingMcp = process.argv[2] === 'mcp-bridge' && error.code === 'ERR_MODULE_NOT_FOUND';
  const message = error.name === 'TimeoutError' ? 'Plugin deadline exceeded.'
    : missingMcp ? 'Install MCP dependencies with npm ci in the installed mcp-bridge directory.'
    : error.code ? 'Plugin could not access a required file, executable, or service.'
    : String(error.message).slice(0, 300);
  process.stderr.write(`${JSON.stringify({ error: message })}\n`);
  process.exitCode = 1;
}
