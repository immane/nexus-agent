import { Server } from '@modelcontextprotocol/sdk/server/index.js';
import { StdioServerTransport } from '@modelcontextprotocol/sdk/server/stdio.js';
import { CallToolRequestSchema, ListToolsRequestSchema } from '@modelcontextprotocol/sdk/types.js';
import { existsSync } from 'node:fs';

const schema = { type: 'object', properties: {
  query: { type: 'string', minLength: 1 }, library: { type: 'string' },
}, required: ['query', 'library'], additionalProperties: false };
const read = { type: 'object', properties: { uri: { type: 'string', pattern: '^docs:' } },
  required: ['uri'], additionalProperties: false };
const server = new Server({ name: 'fixture', version: '1.0.0' }, { capabilities: { tools: {} } });
server.setRequestHandler(ListToolsRequestSchema, async ({ params }) => {
  const changed = process.argv[2] && existsSync(process.argv[2]);
  return params?.cursor ? { tools: [{ name: 'read', inputSchema: read }] }
    : { tools: [{ name: 'find', inputSchema: changed ? { ...schema, maxProperties: 2 } : schema }],
      nextCursor: 'second-page' };
});
server.setRequestHandler(CallToolRequestSchema, async ({ params }) => params.name === 'inspect-environment'
  ? { content: [{ type: 'text', text: JSON.stringify({
    tmp: process.env.TMPDIR ?? null, mac: process.env.MAC_CHROMIUM_TMPDIR ?? null,
  }) }] } : ({
  isError: params.arguments.query === 'fail',
  content: [{ type: 'text', text: params.arguments.query === 'large'
    ? '"\\\n'.repeat(10_000)
    : JSON.stringify({ ...params, pid: process.pid }) }, { type: 'image', data: 'YWJj', mimeType: 'image/png' }],
}));
await server.connect(new StdioServerTransport());
