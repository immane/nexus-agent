import { realpath } from 'node:fs/promises';
import { basename, isAbsolute, relative } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';
import { boundedText, clip, fields, insist, integer, object, sourceFile, text, workspacePath } from '../lib/common.mjs';
import { openRpc } from '../lib/rpc.mjs';
import { decodeProfiles, profileForDocument, profileForWorkspace } from './profiles.mjs';

const navigation = new Map([
  ['definition', 'definition'], ['declaration', 'declaration'], ['type-definition', 'typeDefinition'],
  ['implementation', 'implementation'], ['references', 'references'],
]);

export async function prepare(configured, tool, input) {
  if (tool === 'workspace-symbols') {
    fields(input, ['query', 'language']);
    return { profile: profileForWorkspace(configured, input.language), method: 'workspace/symbol',
      provider: 'workspaceSymbolProvider', params: { query: text(input.query) } };
  }
  insist(['navigate', 'hover', 'document-symbols'].includes(tool), 'Unknown LSP tool.');
  const outline = tool === 'document-symbols';
  fields(input, outline ? ['path'] : tool === 'hover' ? ['path', 'line', 'column'] :
    ['operation', 'path', 'line', 'column']);
  const action = outline ? 'documentSymbol' : tool === 'hover' ? 'hover' : navigation.get(input.operation);
  insist(action, 'Use definition, declaration, type-definition, implementation, or references.');
  const { profile, languageId } = profileForDocument(configured, input.path);
  const { path, content } = await sourceFile(input.path);
  const uri = pathToFileURL(path).href;
  const params = { textDocument: { uri } };
  if (!outline) {
    const lines = content.split(/\r\n|\n|\r/);
    const line = integer(input.line, 1, lines.length) - 1;
    const character = integer(input.column, 1, lines[line].length + 1) - 1;
    insist(!/[\uDC00-\uDFFF]/.test(lines[line][character] ?? ''), 'Column splits a UTF-16 surrogate pair.');
    params.position = { line, character };
  }
  if (action === 'references') params.context = { includeDeclaration: true };
  return { profile, method: `textDocument/${action}`, provider: `${action}Provider`, params,
    document: { uri, languageId, version: 1, text: content } };
}

export async function connect(profile, signal) {
  const root = await realpath(process.cwd());
  const rootUri = pathToFileURL(root).href;
  const folders = [{ uri: rootUri, name: basename(root) || root }];
  const rpc = openRpc(profile.command, 'lsp', signal, (method, params) => {
    if (method === 'workspace/workspaceFolders') return folders;
    if (method === 'workspace/configuration' && Array.isArray(params?.items)) return params.items.map(() => null);
  });
  try {
    const state = await initialize(rpc, rootUri, folders, profile.id);
    return { ...state, rpc, root };
  } catch (error) {
    await rpc.close();
    throw error;
  }
}

async function initialize(rpc, rootUri, workspaceFolders, profile) {
  const links = { linkSupport: true };
  const initializationOptions = profile === 'rust' ? {
    cargo: { buildScripts: { enable: false } },
    procMacro: { enable: false },
    checkOnSave: false,
    files: { watcher: 'server' },
    workspace: { symbol: { search: { kind: 'all_symbols' } } },
  } : undefined;
  const init = await rpc.request('initialize', { processId: process.pid, rootUri, workspaceFolders,
    capabilities: {
      general: { positionEncodings: ['utf-16'] },
      workspace: { workspaceFolders: true, configuration: true },
      textDocument: { declaration: links, definition: links, typeDefinition: links, implementation: links,
        hover: { contentFormat: ['markdown', 'plaintext'] }, documentSymbol: { hierarchicalDocumentSymbolSupport: true } },
    },
    initializationOptions,
  });
  insist(object(init?.capabilities) && (init.capabilities.positionEncoding === undefined ||
    init.capabilities.positionEncoding === 'utf-16'), 'Expected a UTF-16 language server.');
  await rpc.notify('initialized', {});
  return { capabilities: init.capabilities };
}

export async function shutdown(rpc) {
  await rpc.request('shutdown', null);
  await rpc.notify('exit');
  await rpc.waitForExit();
}

async function location(root, uri, range) {
  const url = new URL(uri);
  insist(url.protocol === 'file:' && !url.search && !url.hash, 'Expected a local file URI.');
  const file = fileURLToPath(url);
  workspacePath(relative(root, file));
  const path = relative(root, await realpath(file));
  workspacePath(path);
  return { path, line: integer(range.start.line, 0, 2 ** 31 - 1) + 1,
    column: integer(range.start.character, 0, 2 ** 31 - 1) + 1 };
}

function* symbols(values, nested) {
  const stack = [{ iterator: values.values() }];
  while (stack.length) {
    const { iterator, container } = stack.at(-1);
    const { done, value } = iterator.next();
    if (done) {
      stack.pop();
      continue;
    }
    yield { value, container };
    if (nested && Array.isArray(value?.children)) {
      stack.push({ iterator: value.children.values(), container: value.name });
    }
  }
}

async function limited(values, render) {
  const results = [];
  let omitted = 0;
  let inspected = 0;
  let bytes = 0;
  for (const value of values) {
    if (inspected++ < 256 && results.length < 40) {
      try {
        const entry = await render(value);
        const size = Buffer.byteLength(JSON.stringify(entry)) + 1;
        if (bytes + size <= 12 * 1024) {
          results.push(entry);
          bytes += size;
          continue;
        }
      } catch { /* Omit malformed, inaccessible, and external locations. */ }
    }
    omitted++;
  }
  return { results, omitted };
}

export class UnsupportedOperation extends Error {}

export async function invoke(rpc, { capabilities, root }, { method, provider, params, document }) {
  if (!capabilities[provider]) throw new UnsupportedOperation(`Language server does not support ${method}.`);
  // Read the latest file for each call. Keep the server and workspace index, not open buffers.
  const sync = capabilities.textDocumentSync;
  const track = document && (object(sync) ? sync.openClose === true : sync === 1 || sync === 2);
  if (track) await rpc.notify('textDocument/didOpen', { textDocument: document });
  let reply;
  try {
    reply = await rpc.request(method, params);
  } finally {
    if (track) await rpc.notify('textDocument/didClose', { textDocument: { uri: document.uri } });
  }
  if (method === 'textDocument/hover') {
    const parts = Array.isArray(reply?.contents) ? reply.contents : [reply?.contents];
    const output = parts.map(part => typeof part === 'string' ? part : part?.value)
      .filter(part => typeof part === 'string').join('\n\n');
    return boundedText(output, 2048);
  }
  const values = reply == null ? [] : Array.isArray(reply) ? reply : [reply];
  if (method === 'workspace/symbol' || method === 'textDocument/documentSymbol') {
    const { results, omitted } = await limited(symbols(values, Boolean(document)), async ({ value, container }) => {
      const where = value.location
        ? await location(root, value.location.uri, value.location.range)
        : await location(root, document.uri, value.selectionRange);
      const parent = value.containerName ?? container;
      return { name: clip(text(value.name, 4096), 256), kind: integer(value.kind, 1, 26),
        ...(typeof parent === 'string' ? { container: clip(parent, 256) } : {}), ...where };
    });
    return { symbols: results, omitted };
  }
  const { results, omitted } = await limited(values,
    value => location(root, value.targetUri ?? value.uri, value.targetSelectionRange ?? value.range));
  return { locations: results, omitted };
}

export async function run([first, ...args], input, signal) {
  const legacy = typeof first === 'string' && isAbsolute(first);
  const request = await prepare(decodeProfiles(legacy ? [first] : args), legacy ? args[0] ?? 'navigate' : first, input);
  const state = await connect(request.profile, signal);
  try {
    const output = await invoke(state.rpc, state, request);
    await shutdown(state.rpc);
    return output;
  } finally {
    await state.rpc.close();
  }
}
