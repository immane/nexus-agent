import assert from 'node:assert/strict';
import { execFileSync, spawn, spawnSync } from 'node:child_process';
import { once } from 'node:events';
import { mkdtempSync, rmSync, symlinkSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { createInterface } from 'node:readline';
import test from 'node:test';
import { fileURLToPath } from 'node:url';
import { fetchDoc, target } from '../docs-fetch/index.mjs';
import { messages, withRpc } from '../lib/rpc.mjs';

const node = process.execPath;
const entry = fileURLToPath(new URL('../run.mjs', import.meta.url));
const generator = fileURLToPath(new URL('../manifest.mjs', import.meta.url));
const peer = fileURLToPath(new URL('./fixtures/peer.mjs', import.meta.url));

function workspace(t) {
  const root = mkdtempSync(join(tmpdir(), 'nexus-plugins-'));
  t.after(() => rmSync(root, { recursive: true, force: true }));
  return root;
}

function invoke(args, input, cwd) {
  const result = spawnSync(node, [entry, ...args], { input: JSON.stringify(input), cwd, encoding: 'utf8', timeout: 4000 });
  assert.ifError(result.error);
  return result;
}

test('LSP uses UTF-16 positions and omits external results', t => {
  const cwd = workspace(t);
  const wrapper = join(cwd, 'lsp');
  writeFileSync(wrapper, `#!/bin/sh\nexec "${node}" "${peer}" lsp\n`, { mode: 0o700 });
  writeFileSync(join(cwd, 'lib.rs'), '😀function\n');
  for (const operation of ['definition', 'references', 'type-definition']) {
    const result = invoke(['lsp', wrapper], { operation, path: 'lib.rs', line: 1, column: 3 }, cwd);
    assert.equal(result.status, 0, result.stderr);
    assert.deepEqual(JSON.parse(result.stdout), { locations: [{ path: 'lib.rs', line: 1, column: 3 }], omitted: 1 });
  }
});

test('LSP manifest reuses one server, reads current files and bounds results', { timeout: 6000 }, async t => {
  const cwd = workspace(t);
  const outside = join(workspace(t), 'secret.rs');
  const wrapper = join(cwd, 'lsp');
  const source = join(cwd, 'lib.rs');
  const config = join(cwd, 'lsp.json');
  writeFileSync(wrapper, `#!/bin/sh\nexec "${node}" "${peer}" lsp\n`, { mode: 0o700 });
  writeFileSync(source, '😀first\n');
  writeFileSync(outside, 'not a workspace file');
  symlinkSync(outside, join(cwd, 'outside.rs'));
  writeFileSync(config, JSON.stringify({ rustAnalyzer: wrapper }));
  const manifest = JSON.parse(execFileSync(node, [generator, 'lsp', config], { encoding: 'utf8' }));
  assert.equal(manifest.id, 'lsp');
  const [bin, ...args] = manifest.session_argv;
  const child = spawn(bin, args, { cwd, stdio: ['pipe', 'pipe', 'inherit'] });
  t.after(() => { if (child.exitCode === null) child.kill('SIGTERM'); });
  const exited = once(child, 'close');
  const lines = createInterface({ input: child.stdout })[Symbol.asyncIterator]();
  let sequence = 0;
  async function call(name, input) {
    const tool = manifest.tools.find(tool => tool.name === name);
    assert.equal(tool.exec.input, 'json-session');
    const id = ++sequence;
    child.stdin.write(`${JSON.stringify([id, [tool.exec.argv, input]])}\n`);
    const frame = await lines.next();
    assert(!frame.done, 'Expected a plugin reply');
    const [replyId, status, output] = JSON.parse(frame.value);
    assert.equal(replyId, id);
    return { status, output: status === 'ok' ? JSON.parse(output) : output };
  }

  const position = { path: 'lib.rs', line: 1, column: 3 };
  assert.equal((await call('hover', { ...position, column: 2 })).status, 'error');
  assert.equal((await call('hover', { ...position, path: 'outside.rs' })).status, 'error');
  assert.deepEqual(await call('hover', position), { status: 'ok', output: { text: '1: 😀first', truncated: false } });
  writeFileSync(source, '😀updated\n');
  assert.deepEqual(await call('hover', position), { status: 'ok', output: { text: '2: 😀updated', truncated: false } });
  assert.match((await call('navigate', { ...position, operation: 'declaration' })).output, /does not support/);
  assert.match((await call('navigate', { ...position, operation: 'implementation' })).output, /refused/);
  assert.deepEqual(await call('document-symbols', { path: 'lib.rs' }), { status: 'ok', output: {
    symbols: [
      { name: 'parent', kind: 2, path: 'lib.rs', line: 1, column: 1 },
      { name: 'child', kind: 12, container: 'parent', path: 'lib.rs', line: 1, column: 3 },
    ],
    omitted: 0,
  } });
  const symbols = await call('workspace-symbols', { query: 'First' });
  assert.equal(symbols.status, 'ok');
  assert.equal(symbols.output.symbols.length, 40);
  assert.equal(symbols.output.omitted, 2);
  assert(symbols.output.symbols.every(symbol => symbol.name === 'First' && symbol.path === 'lib.rs'));
  child.stdin.end();
  assert.deepEqual(await exited, [0, null]);

  writeFileSync(config, JSON.stringify({ rustAnalyzer: wrapper, lifecycle: 'one-shot' }));
  const oneShot = JSON.parse(execFileSync(node, [generator, 'lsp', config], { encoding: 'utf8' }));
  assert.equal(oneShot.session_argv, undefined);
  const hover = oneShot.tools.find(tool => tool.name === 'hover').exec;
  assert.equal(hover.input, 'json-stdin');
  const result = invoke(hover.argv.slice(2), position, cwd);
  assert.equal(result.status, 0, result.stderr);
  assert.deepEqual(JSON.parse(result.stdout), { text: '1: 😀updated', truncated: false });

  const failed = spawnSync(bin, args, { cwd, encoding: 'utf8', timeout: 4000,
    input: `${JSON.stringify([1, [['workspace-symbols'], { query: 'disconnect' }]])}\n` });
  assert.ifError(failed.error);
  assert.equal(failed.status, 1);
  const [id, status, output] = JSON.parse(failed.stdout);
  assert.equal(id, 1);
  assert.equal(status, 'closed');
  assert.match(output, /closed without a result/);
});

test('LSP multiplexes configured languages and isolates a failed server', t => {
  const cwd = workspace(t);
  const config = join(cwd, 'lsp.json');
  const settings = { servers: {
    rust: [node, peer, 'lsp', 'rust'],
    typescript: [node, peer, 'lsp', 'typescriptreact', 'javascript'],
    python: [node, '-e', 'process.exit(3)'],
  } };
  writeFileSync(config, JSON.stringify(settings));
  for (const [file, body] of Object.entries({ 'lib.rs': 'Rust', 'app.tsx': 'TSX', 'helper.mjs': 'JavaScript', 'run.py': 'Python' })) {
    writeFileSync(join(cwd, file), body);
  }
  const manifest = JSON.parse(execFileSync(node, [generator, 'lsp', config], { encoding: 'utf8' }));
  const search = manifest.tools.find(tool => tool.name === 'workspace-symbols');
  assert.deepEqual(search.input_schema.required, ['query', 'language']);
  const requests = [
    ['hover', { path: 'lib.rs' }],
    ['hover', { path: 'app.tsx' }],
    ['workspace-symbols', { query: 'Test' }],
    ['hover', { path: 'helper.mjs' }],
    ['hover', { path: 'run.py' }],
    ['hover', { path: 'lib.rs' }],
    ['workspace-symbols', { query: 'Test', language: 'rust' }],
    ['hover', { path: 'unknown.ext' }],
  ];
  const input = requests.map(([name, params], i) => JSON.stringify([i + 1, [[name],
    name === 'hover' ? { ...params, line: 1, column: 1 } : params]])).join('\n') + '\n';
  const [bin, ...args] = manifest.session_argv;
  const result = spawnSync(bin, args, { cwd, encoding: 'utf8', input, timeout: 4000 });
  assert.ifError(result.error);
  assert.equal(result.status, 0, result.stderr);
  const replies = result.stdout.trim().split('\n').map(line => JSON.parse(line));
  assert.deepEqual(replies.map(([id, status]) => [id, status]),
    ['ok', 'ok', 'error', 'ok', 'error', 'ok', 'ok', 'error'].map((status, i) => [i + 1, status]));
  for (const [i, text] of [[0, '1: Rust'], [1, '1: TSX'], [3, '2: JavaScript'], [5, '2: Rust']]) {
    assert.equal(JSON.parse(replies[i][2]).text, text);
  }
  assert.match(replies[2][2], /Set language/);
  assert.match(replies[4][2], /^python:/);
  assert.equal(JSON.parse(replies[6][2]).symbols[0].name, 'Test');
  assert.match(replies[7][2], /No configured language server/);

  writeFileSync(config, JSON.stringify({ ...settings, lifecycle: 'one-shot' }));
  const oneShot = JSON.parse(execFileSync(node, [generator, 'lsp', config], { encoding: 'utf8' }));
  const hover = oneShot.tools.find(tool => tool.name === 'hover');
  const response = invoke(hover.exec.argv.slice(2), { path: 'app.tsx', line: 1, column: 1 }, cwd);
  assert.equal(response.status, 0, response.stderr);
  assert.equal(JSON.parse(response.stdout).text, '1: TSX');
});

test('LSP evicts only the least recently used server when the session pool is full', t => {
  const cwd = workspace(t);
  const files = { rust: 'lib.rs', typescript: 'app.ts', python: 'main.py', go: 'main.go', clang: 'main.c' };
  const config = join(cwd, 'lsp.json');
  writeFileSync(config, JSON.stringify({ servers: Object.fromEntries(
    Object.keys(files).map(profile => [profile, [node, peer, 'lsp']])) }));
  for (const file of Object.values(files)) writeFileSync(join(cwd, file), file);
  const manifest = JSON.parse(execFileSync(node, [generator, 'lsp', config], { encoding: 'utf8' }));
  const [bin, ...args] = manifest.session_argv;
  const sequence = ['rust', 'typescript', 'python', 'go', 'rust', 'clang', 'rust', 'typescript'];
  const input = sequence.map((profile, i) =>
    JSON.stringify([i + 1, [['hover'], { path: files[profile], line: 1, column: 1 }]])).join('\n') + '\n';
  const result = spawnSync(bin, args, { cwd, encoding: 'utf8', input, timeout: 6000 });
  assert.ifError(result.error);
  assert.equal(result.status, 0, result.stderr);
  const replies = result.stdout.trim().split('\n').map(line => JSON.parse(line));
  assert.deepEqual(replies.map(([, status, output]) => {
    assert.equal(status, 'ok', output);
    return JSON.parse(output).text;
  }), ['1: lib.rs', '1: app.ts', '1: main.py', '1: main.go', '2: lib.rs', '1: main.c', '3: lib.rs', '1: app.ts']);
});

test('RPC timeout stops a peer that does not answer', async () => {
  await assert.rejects(withRpc([node, '-e', 'process.stdin.resume()'], 'lines',
    AbortSignal.timeout(100), rpc => rpc.request('initialize', {})));
});

test('RPC drains server messages while the client has no pending request', async () => {
  const peerCode = `
    process.stdout.write(JSON.stringify({ jsonrpc: '2.0', id: 'peer', method: 'workspace/applyEdit' }) + '\\n');
    require('node:readline').createInterface({ input: process.stdin }).once('line', line => {
      const reply = JSON.parse(line);
      process.exit(reply.id === 'peer' && reply.error?.code === -32601 ? 0 : 1);
    });
  `;
  const exit = await withRpc([node, '-e', peerCode], 'lines', AbortSignal.timeout(1500), rpc => rpc.waitForExit());
  assert.deepEqual(exit, { code: 0, killedBy: null });
});

test('RPC rejects oversized and incomplete frames', async () => {
  const large = messages([Buffer.from('Content-Length: 1048577\r\n\r\n')], 'lsp');
  await assert.rejects(large.next(), /content length/);
  const partial = messages([Buffer.from('{"jsonrpc":"2.0"')], 'lines');
  await assert.rejects(partial.next(), /Incomplete/);
});

test('project checks take only fixed actions and propagate failure', t => {
  const cwd = workspace(t);
  const wrapper = join(cwd, 'cargo');
  writeFileSync(wrapper, '#!/bin/sh\nprintf "%s\\n" "$@"\n[ "$1" = fmt ]\n', { mode: 0o700 });
  const ok = invoke(['checks', wrapper], { check: 'format' }, cwd);
  assert.equal(ok.status, 0);
  assert.equal(JSON.parse(ok.stdout).stdout.text, 'fmt\n--all\n--\n--check\n');
  const fail = invoke(['checks', wrapper], { check: 'validation' }, cwd);
  assert.equal(fail.status, 1);
  assert.equal(JSON.parse(fail.stdout).status, 'failed');
  assert.equal(invoke(['checks', wrapper], { check: 'publish' }, cwd).status, 1);
});

test('change review separates index, working tree and untracked content', t => {
  const cwd = workspace(t);
  const git = (...args) => execFileSync('/usr/bin/git', args, { cwd, stdio: 'pipe' });
  git('init', '-q');
  const file = 'with spaces.txt';
  writeFileSync(join(cwd, file), 'staged\n');
  git('add', '--', file);
  writeFileSync(join(cwd, file), 'worktree\n');
  writeFileSync(join(cwd, 'new.txt'), 'untracked\n');
  const args = ['git-review', '/usr/bin/git'];
  const output = JSON.parse(invoke(args, { view: 'status' }, cwd).stdout);
  assert.match(output.staged.text, /A\s+with spaces/);
  assert.match(output.unstaged.text, /M\s+with spaces/);
  assert.match(output.untracked.text, /new.txt/);
  assert.match(JSON.parse(invoke(args, { view: 'unstaged', path: file }, cwd).stdout).diff.text, /\+worktree/);
  assert.equal(invoke(args, { view: 'staged', path: '../outside' }, cwd).status, 1);
});

test('web docs revalidates redirect targets and extracts bounded text', async () => {
  const origins = ['https://docs.example'];
  const url = target('https://docs.example/page', origins);
  const signal = AbortSignal.timeout(1000);
  const request = async current => current.pathname === '/page'
    ? new Response(null, { status: 302, headers: { location: '/article' } })
    : new Response('<h1>hello &amp; world</h1><script>discard</script>', { headers: { 'content-type': 'text/html' } });
  assert.deepEqual(await fetchDoc(url, origins, signal, request),
    { source: 'https://docs.example/article', text: 'hello & world', truncated: false });
  await assert.rejects(fetchDoc(url, origins, signal,
    async () => new Response(null, { status: 302, headers: { location: 'https://elsewhere.example/' } })), /origins/);
  await assert.rejects(fetchDoc(url, origins, signal,
    async () => new Response('x'.repeat(512 * 1024 + 1))), /size limit/);
});
