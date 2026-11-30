import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { existsSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import test from 'node:test';
import { fileURLToPath } from 'node:url';
import { prepareSchema } from '../schema.mjs';
import { withMcp } from '../client.mjs';
import { run } from '../index.mjs';

const node = process.execPath;
const generator = fileURLToPath(new URL('../../manifest.mjs', import.meta.url));
const peer = fileURLToPath(new URL('./peer.mjs', import.meta.url));

function execute([bin, ...args], input) {
  const result = spawnSync(bin, args, { input: JSON.stringify(input), encoding: 'utf8', timeout: 8000 });
  assert.ifError(result.error);
  return result;
}

test('discover, preflight and invoke only hand-selected tools across two stdio connections', t => {
  const root = mkdtempSync(join(tmpdir(), 'nexus-mcp-'));
  t.after(() => rmSync(root, { recursive: true, force: true }));
  const config = join(root, 'setup.json');
  const changed = join(root, 'changed');
  const dependency = join(root, 'library');
  writeFileSync(dependency, 'dummy dependency');
  const selection = {
    servers: { one: [node, peer, changed], two: [node, peer] },
    tools: [
      { name: 'search', server: 'one', tool: 'find', fixed: { library: 'engineering' },
        requiredFiles: [dependency], runApproval: true },
      { name: 'read', server: 'two', tool: 'read', map: { id: 'uri' },
        inputSchema: { type: 'object', properties: { id: { type: 'string' } }, required: ['id'] },
        example: { id: 'docs:install' } },
    ],
  };
  writeFileSync(config, JSON.stringify(selection));
  const gen = [node, generator, 'mcp-bridge', config];
  const listed = execute([...gen, '--list']);
  assert.equal(listed.status, 0, listed.stderr);
  assert.deepEqual(JSON.parse(listed.stdout).two.map(tool => tool.name), ['find', 'read']);
  assert.equal(execute([...gen, '--check']).status, 0);
  const generated = execute(gen);
  assert.equal(generated.status, 0, generated.stderr);
  const manifest = JSON.parse(generated.stdout);
  assert.equal(manifest.id, 'mcp-bridge');
  assert.deepEqual(manifest.tools.map(tool => tool.name), ['search', 'read']);
  const [search, read] = manifest.tools.map(tool => tool.exec.argv);
  assert.equal(manifest.tools[0].run_approval, true);
  assert.equal(Object.hasOwn(manifest.tools[1], 'run_approval'), false);
  assert.equal(search[search.indexOf('--require-readable') + 1], dependency);
  assert(!Object.hasOwn(manifest.tools[0].input_schema.properties, 'library'));
  for (const [argv, input, expected, alias] of [
    [search, { query: 'literal' }, { query: 'literal', library: 'engineering' }, 'one'],
    [read, { id: 'docs:install' }, { uri: 'docs:install' }, 'two'],
  ]) {
    const call = execute(argv, input);
    assert.equal(call.status, 0, call.stderr);
    const output = JSON.parse(call.stdout);
    assert.equal(output.server, alias);
    assert.equal(output.omittedBlocks, 1);
    assert.deepEqual(JSON.parse(output.text).arguments, expected);
  }
  assert.match(execute(search, { query: 'x', library: 'override' }).stderr, /fixed parameter/);
  assert.match(execute(search, { query: 'x', server: 'other' }).stderr, /do not match/);
  assert.match(execute(read, { id: 'not-a-doc' }).stderr, /do not match/);
  const failed = execute(search, { query: 'fail' });
  assert.equal(failed.status, 1);
  assert.equal(JSON.parse(failed.stdout).tool, 'find');
  const large = execute(search, { query: 'large' });
  assert.equal(large.status, 0, large.stderr);
  assert.equal(JSON.parse(large.stdout).truncated, true);
  assert(Buffer.byteLength(large.stdout) <= 16 * 1024);
  writeFileSync(changed, '');
  assert.match(execute(search, { query: 'x' }).stderr, /schema changed/);
  selection.tools[1].tool = 'not-advertised';
  writeFileSync(config, JSON.stringify(selection));
  assert.match(execute(gen).stderr, /not advertised/);
});

test('an unreadable required dependency prevents even starting the MCP service', async t => {
  const root = mkdtempSync(join(tmpdir(), 'nexus-mcp-dependencies-'));
  t.after(() => rmSync(root, { recursive: true, force: true }));
  const dependency = join(root, 'missing-library');
  const started = join(root, 'started');
  await assert.rejects(run([
    'test', 'find', 'a'.repeat(64), '{}', '{}', '--require-readable', dependency,
    node, '-e', `require('node:fs').writeFileSync(${JSON.stringify(started)},'started')`,
  ], {}, AbortSignal.timeout(5000)), /MCP service not started: required file is unreadable/);
  assert.equal(existsSync(started), false);
});

test('schema preflight refuses unsupported assertions without a valid explicit mapping', () => {
  const schema = { type: 'object', properties: { mode: { type: 'string', enum: ['read'] } }, required: ['mode'] };
  assert.throws(() => prepareSchema(schema, {}), /Unsupported schema keyword/);
  const inputSchema = { type: 'object', properties: { action: { type: 'string' } }, required: ['action'] };
  assert.throws(() => prepareSchema(schema, { inputSchema, map: { action: 'mode' }, example: { action: 'write' } }),
    /does not satisfy/);
  assert.doesNotThrow(() => prepareSchema(schema, { inputSchema, map: { action: 'mode' }, example: { action: 'read' } }));
});

test('SDK bridge times out an unresponsive service during initialization', async () => {
  const signal = AbortSignal.timeout(300);
  await assert.rejects(withMcp([node, '-e', 'process.stdin.resume()'], signal,
    () => assert.fail('The tool callback must not run before initialization.')));
  assert(signal.aborted);
});

test('SDK forwards the caller temporary directory to the stdio service', async () => {
  const signal = AbortSignal.timeout(5000);
  const data = await withMcp([node, peer], signal, (client, options) =>
    client.callTool({ name: 'inspect-environment' }, undefined, options));
  const tmp = process.env.TMPDIR?.startsWith('/') ? process.env.TMPDIR : null;
  assert.deepEqual(JSON.parse(data.content[0].text), { tmp });
});

test('session mode reuses one MCP process across selected tools, but not between sessions', t => {
  const root = mkdtempSync(join(tmpdir(), 'nexus-mcp-session-'));
  t.after(() => rmSync(root, { recursive: true, force: true }));
  const config = join(root, 'setup.json');
  const selection = {
    lifecycle: 'session',
    servers: { one: [node, peer], two: [node, peer] },
    tools: [
      { name: 'search', server: 'one', tool: 'find', fixed: { library: 'engineering' } },
      { name: 'read', server: 'one', tool: 'read', map: { id: 'uri' },
        inputSchema: { type: 'object', properties: { id: { type: 'string' } }, required: ['id'] },
        example: { id: 'docs:install' } },
    ],
  };
  writeFileSync(config, JSON.stringify(selection));
  const gen = [node, generator, 'mcp-bridge', config];
  const generated = execute(gen);
  assert.equal(generated.status, 0, generated.stderr);
  const manifest = JSON.parse(generated.stdout);
  assert.equal(manifest.id, 'mcp-session');
  assert.deepEqual(manifest.session_argv.slice(-2), [node, peer]);
  assert(manifest.tools.every(tool => tool.exec.input === 'json-session'));
  assert(manifest.tools.every(tool => !Object.hasOwn(tool, 'run_approval')));
  const [search, read] = manifest.tools.map(tool => tool.exec.argv);
  const session = (registration, frames) => {
    const [bin, ...args] = registration.session_argv;
    const input = frames.map((frame, index) => JSON.stringify([index + 1, frame])).join('\n') + '\n';
    const result = spawnSync(bin, args, { input, encoding: 'utf8', timeout: 8000 });
    assert.ifError(result.error);
    return { status: result.status, replies: result.stdout.trim().split('\n').map(JSON.parse) };
  };
  const registrations = ['service-first', 'service-second'].map(pluginId => {
    writeFileSync(config, JSON.stringify({ ...selection, pluginId }));
    const result = execute(gen);
    assert.equal(result.status, 0, result.stderr);
    const registration = JSON.parse(result.stdout);
    assert.deepEqual(registration, { ...manifest, id: pluginId });
    return registration;
  });
  const calls = [[search, { query: 'fail' }], [read, { id: 'docs:install' }]];
  const [first, second] = registrations.map(registration => session(registration, calls));
  const pid = reply => JSON.parse(JSON.parse(reply[2]).text).pid;
  for (const result of [first, second]) {
    assert.equal(result.status, 0);
    assert.deepEqual(result.replies.map(reply => reply.slice(0, 2)), [[1, 'error'], [2, 'ok']]);
    assert.equal(pid(result.replies[0]), pid(result.replies[1]));
  }
  assert.notEqual(pid(first.replies[0]), pid(second.replies[0]));

  selection.tools[0].runApproval = false;
  writeFileSync(config, JSON.stringify(selection));
  const optedOut = execute(gen);
  assert.equal(optedOut.status, 0, optedOut.stderr);
  assert.equal(JSON.parse(optedOut.stdout).tools[0].run_approval, false);

  const changed = [...read];
  changed[2] = 'a'.repeat(64);
  const closed = session(manifest, [[changed, { id: 'docs:install' }]]);
  assert.equal(closed.status, 1);
  assert.deepEqual(closed.replies[0].slice(0, 2), [1, 'closed']);
  assert.match(closed.replies[0][2], /schema changed/);

  selection.tools[1].server = 'two';
  writeFileSync(config, JSON.stringify(selection));
  assert.match(execute(gen).stderr, /exactly one server/);
});

test('custom MCP plugin IDs are validated before starting a service', t => {
  const root = mkdtempSync(join(tmpdir(), 'nexus-mcp-id-'));
  t.after(() => rmSync(root, { recursive: true, force: true }));
  const config = join(root, 'setup.json');
  const gen = [node, generator, 'mcp-bridge', config];
  for (const pluginId of [null, '', 'Uppercase', 'under_score', 'line\n', 'x'.repeat(25)]) {
    writeFileSync(config, JSON.stringify({ lifecycle: 'session', pluginId }));
    const result = execute([...gen, '--check']);
    assert.equal(result.status, 1);
    assert.match(result.stderr, /pluginId must contain/);
  }
  writeFileSync(config, JSON.stringify({ pluginId: 'custom-id' }));
  assert.match(execute(gen).stderr, /only supported for session-mode MCP/);
  assert.match(execute([node, generator, 'git-review', config]).stderr, /only supported for session-mode MCP/);
});
