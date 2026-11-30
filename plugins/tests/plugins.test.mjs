import assert from 'node:assert/strict';
import { execFileSync, spawnSync } from 'node:child_process';
import { mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import test from 'node:test';
import { fileURLToPath } from 'node:url';
import { fetchDoc, target } from '../docs-fetch/index.mjs';
import { messages, withRpc } from '../lib/rpc.mjs';

const node = process.execPath;
const entry = fileURLToPath(new URL('../run.mjs', import.meta.url));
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
  for (const operation of ['definition', 'references']) {
    const result = invoke(['lsp', wrapper], { operation, path: 'lib.rs', line: 1, column: 3 }, cwd);
    assert.equal(result.status, 0, result.stderr);
    assert.deepEqual(JSON.parse(result.stdout), { locations: [{ path: 'lib.rs', line: 1, column: 3 }], omitted: 1 });
  }
});

test('RPC timeout stops a peer that does not answer', async () => {
  await assert.rejects(withRpc([node, '-e', 'process.stdin.resume()'], 'lines',
    AbortSignal.timeout(100), rpc => rpc.request('initialize', {})));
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
