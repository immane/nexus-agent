import assert from 'node:assert/strict';
import { messages } from '../../lib/rpc.mjs';

const framing = process.argv[2];
let initialized = false;
for await (const { method, id, params } of messages(process.stdin, framing)) {
  let result;
  switch (method) {
    case 'initialize':
      result = framing === 'lines' ? { protocolVersion: '2025-11-25', capabilities: { tools: {} } }
        : { capabilities: { positionEncoding: 'utf-16' } };
      break;
    case 'notifications/initialized':
    case 'initialized':
      initialized = true;
      continue;
    case 'textDocument/didOpen':
    case 'textDocument/didClose':
      continue;
    case 'tools/call':
      assert(initialized);
      result = { isError: params.name === 'failure', content: [
        { type: 'text', text: JSON.stringify(params) }, { type: 'image', data: 'discard' },
      ] };
      break;
    case 'textDocument/definition':
    case 'textDocument/references':
      assert(initialized);
      assert.deepEqual(params.position, { line: 0, character: 2 });
      result = [{ uri: params.textDocument.uri, range: { start: { line: 0, character: 2 } } },
        { uri: 'file:///outside.rs', range: { start: { line: 0, character: 0 } } }];
      break;
    case 'shutdown':
      result = null;
      break;
    case 'exit':
      process.exit(0);
    default:
      throw new Error(`Unexpected method: ${method}`);
  }
  const body = JSON.stringify({ jsonrpc: '2.0', id, result });
  const frame = framing === 'lines' ? `${body}\n` : `Content-Length: ${Buffer.byteLength(body)}\r\n\r\n${body}`;
  for (const fragment of [frame.slice(0, 12), frame.slice(12)]) process.stdout.write(fragment);
}
