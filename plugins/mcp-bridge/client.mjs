import { Client } from '@modelcontextprotocol/sdk/client/index.js';
import { StdioClientTransport } from '@modelcontextprotocol/sdk/client/stdio.js';
import { insist, text } from '../lib/common.mjs';
import { isAbsolute } from 'node:path';

export async function withMcp(command, signal, use) {
  insist(Array.isArray(command) && command.length > 0 &&
    command.every(arg => typeof arg === 'string' && !/[\p{Cc}\p{Cf}]/u.test(arg)) &&
    isAbsolute(command[0]), 'MCP services require an absolute executable and fixed argv.');
  const client = new Client({ name: 'nexus-mcp-bridge', version: '0.1.0' });
  // The SDK's POSIX environment allowlist omits TMPDIR. Forward only the
  // absolute directory supplied by the launcher, not the full environment.
  const tmp = process.env.TMPDIR;
  const tempEnv = tmp && isAbsolute(tmp) ? {
    TMPDIR: tmp,
    // Chromium on macOS uses this for its private singleton socket.
    ...(process.platform === 'darwin' ? { MAC_CHROMIUM_TMPDIR: tmp } : {}),
  } : undefined;
  const transport = new StdioClientTransport({
    command: command[0], args: command.slice(1), stderr: 'pipe', maxBufferSize: 1024 * 1024,
    env: tempEnv,
  });
  transport.stderr?.resume(); // Server diagnostics can contain private data.
  const options = { signal };
  try {
    await client.connect(transport, options);
    return await use(client, options);
  } finally {
    // connect() can also initiate close on handshake failure. Closing the
    // transport covers a failed spawn as well as normal completion.
    await client.close();
  }
}

export async function listTools(client, options) {
  const tools = new Map();
  const cursors = new Set();
  let bytes = 0;
  let cursor;
  do {
    const page = await client.listTools(cursor === undefined ? {} : { cursor }, options);
    for (const tool of page.tools) {
      text(tool.name, 128);
      insist(!tools.has(tool.name) && tools.size < 256, 'Duplicate tool or MCP tool inventory exceeds 256 entries.');
      bytes += Buffer.byteLength(JSON.stringify(tool));
      insist(bytes <= 2 * 1024 * 1024, 'MCP tool inventory exceeds 2 MiB.');
      tools.set(tool.name, tool);
    }
    cursor = page.nextCursor;
    if (cursor !== undefined) {
      insist(!cursors.has(cursor) && cursors.size < 15, 'Invalid cursor or MCP tool inventory exceeds 16 pages.');
      cursors.add(cursor);
    }
  } while (cursor !== undefined);
  return tools;
}
