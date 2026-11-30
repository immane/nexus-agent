import assert from 'node:assert/strict';
import { messages } from '../../lib/rpc.mjs';

const framing = process.argv[2];
const expectedLanguages = process.argv.slice(3);
let initialized = false;
let rootUri;
let document;
let opened = 0;
for await (const { method, id, params } of messages(process.stdin, framing)) {
  let result;
  let error;
  switch (method) {
    case 'initialize':
      assert(!initialized);
      rootUri = params.rootUri;
      result = framing === 'lines' ? { protocolVersion: '2025-11-25', capabilities: { tools: {} } }
        : { capabilities: { positionEncoding: 'utf-16', textDocumentSync: { openClose: true },
          definitionProvider: true, referencesProvider: true, typeDefinitionProvider: true,
          implementationProvider: true, hoverProvider: true, documentSymbolProvider: true, workspaceSymbolProvider: true } };
      break;
    case 'notifications/initialized':
    case 'initialized':
      initialized = true;
      continue;
    case 'textDocument/didOpen':
      assert(!document);
      document = params.textDocument;
      if (expectedLanguages.length) assert(expectedLanguages.includes(document.languageId));
      opened++;
      continue;
    case 'textDocument/didClose':
      assert.equal(params.textDocument.uri, document.uri);
      document = undefined;
      continue;
    case 'tools/call':
      assert(initialized);
      result = { isError: params.name === 'failure', content: [
        { type: 'text', text: JSON.stringify(params) }, { type: 'image', data: 'discard' },
      ] };
      break;
    case 'textDocument/definition':
    case 'textDocument/references':
    case 'textDocument/typeDefinition':
      assert(initialized);
      assert.deepEqual(params.position, { line: 0, character: 2 });
      assert.equal(params.textDocument.uri, document.uri);
      const range = { start: { line: 0, character: 2 } };
      result = [method === 'textDocument/typeDefinition'
        ? { targetUri: document.uri, targetSelectionRange: range } : { uri: document.uri, range },
        { uri: 'file:///outside.rs', range: { start: { line: 0, character: 0 } } }];
      break;
    case 'textDocument/implementation':
      error = { code: -32800, message: 'Unavailable' };
      break;
    case 'textDocument/hover':
      result = { contents: { kind: 'plaintext', value: `${opened}: ${document.text.trim()}` } };
      break;
    case 'textDocument/documentSymbol':
      result = [{ name: 'parent', kind: 2, selectionRange: { start: { line: 0, character: 0 } }, children: [
        { name: 'child', kind: 12, selectionRange: { start: { line: 0, character: 2 } } },
      ] }];
      break;
    case 'workspace/symbol': {
      assert(initialized && !document);
      if (params.query === 'disconnect') process.exit(2);
      const uri = new URL('lib.rs', `${rootUri}/`).href;
      const location = { uri, range: { start: { line: 0, character: 2 } } };
      result = Array.from({ length: 41 }, () => ({ name: params.query, kind: 12, location }));
      result.unshift({ name: 'External', kind: 12,
        location: { ...location, uri: new URL('outside.rs', `${rootUri}/`).href } });
      break;
    }
    case 'shutdown':
      result = null;
      break;
    case 'exit':
      process.exit(0);
    default:
      throw new Error(`Unexpected method: ${method}`);
  }
  const body = JSON.stringify({ jsonrpc: '2.0', id, result, error });
  const frame = framing === 'lines' ? `${body}\n` : `Content-Length: ${Buffer.byteLength(body)}\r\n\r\n${body}`;
  for (const fragment of [frame.slice(0, 12), frame.slice(12)]) process.stdout.write(fragment);
}
