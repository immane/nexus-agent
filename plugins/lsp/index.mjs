import { relative } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';
import { fields, insist, integer, object, sourceFile, workspacePath } from '../lib/common.mjs';
import { withRpc } from '../lib/rpc.mjs';

export async function run([server], input, signal) {
  fields(input, ['operation', 'path', 'line', 'column']);
  const references = input.operation === 'references';
  insist(references || input.operation === 'definition', 'Use definition or references.');
  const { path, content } = await sourceFile(input.path);
  insist(path.endsWith('.rs'), 'This adapter accepts Rust source files.');
  const lines = content.split(/\r\n|\n|\r/);
  const line = integer(input.line, 1, lines.length) - 1;
  const character = integer(input.column, 1, lines[line].length + 1) - 1;
  const rootUri = pathToFileURL(process.cwd()).href;
  const uri = pathToFileURL(path).href;
  return withRpc([server], 'lsp', signal, async rpc => {
    const init = await rpc.request('initialize', { processId: process.pid, rootUri,
      capabilities: { general: { positionEncodings: ['utf-16'] } },
      initializationOptions: { cargo: { buildScripts: { enable: false } },
        procMacro: { enable: false }, checkOnSave: false } });
    insist(object(init?.capabilities) && (!init.capabilities.positionEncoding ||
      init.capabilities.positionEncoding === 'utf-16'), 'Expected a UTF-16 language server.');
    await rpc.notify('initialized', {});
    await rpc.notify('textDocument/didOpen', { textDocument: { uri, languageId: 'rust', version: 1, text: content } });
    const reply = await rpc.request(`textDocument/${input.operation}`, {
      textDocument: { uri }, position: { line, character },
      ...(references ? { context: { includeDeclaration: true } } : {}),
    });
    await rpc.notify('textDocument/didClose', { textDocument: { uri } });
    await rpc.request('shutdown', null);
    await rpc.notify('exit');
    const locations = reply == null ? [] : Array.isArray(reply) ? reply : [reply];
    const results = [];
    for (const location of locations) {
      if (results.length === 40) break;
      try {
        const display = relative(process.cwd(), fileURLToPath(location.targetUri ?? location.uri));
        workspacePath(display);
        const start = (location.targetSelectionRange ?? location.range).start;
        results.push({ path: display, line: integer(start.line, 0, 2 ** 31 - 1) + 1,
          column: integer(start.character, 0, 2 ** 31 - 1) + 1 });
      } catch { /* Omit malformed and out-of-workspace locations. */ }
    }
    return { locations: results, omitted: locations.length - results.length };
  });
}
