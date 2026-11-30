import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { existsSync, mkdirSync, mkdtempSync, readFileSync, realpathSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import test from 'node:test';
import { fileURLToPath } from 'node:url';

const setup = fileURLToPath(new URL('../lsp/setup.mjs', import.meta.url));
const manifest = fileURLToPath(new URL('../manifest.mjs', import.meta.url));

function fixture(t) {
  const cwd = mkdtempSync(join(tmpdir(), 'nexus-lsp-setup-'));
  t.after(() => rmSync(cwd, { recursive: true, force: true }));
  const bin = join(cwd, 'bin');
  const prefix = join(cwd, 'installed');
  const log = join(cwd, 'npm.json');
  mkdirSync(bin);
  function invoke(script, args) {
    const result = spawnSync(process.execPath, [script, ...args], {
      cwd, env: { ...process.env, PATH: bin, NEXUS_TEST_LOG: log }, encoding: 'utf8', timeout: 5000,
    });
    assert.ifError(result.error);
    return result;
  }
  writeFileSync(join(bin, 'npm'), `#!${process.execPath}
const fs = require('node:fs');
const path = require('node:path');
const args = process.argv.slice(2);
fs.appendFileSync(process.env.NEXUS_TEST_LOG, JSON.stringify(args) + '\\n');
const dest = args[args.indexOf('--prefix') + 1];
if (dest.endsWith('/yaml')) process.exit(13);
const target = path.join(dest, 'node_modules', 'pyright', 'langserver.index.js');
const bin = path.join(dest, 'node_modules', '.bin');
fs.mkdirSync(path.dirname(target), { recursive: true });
fs.mkdirSync(bin, { recursive: true });
fs.writeFileSync(target, '', { mode: 0o755 });
fs.symlinkSync(target, path.join(bin, 'pyright-langserver'));
`, { mode: 0o700 });
  return { cwd, prefix, bin, log, invoke };
}

test('LSP setup detects PATH commands without launching them or installing', t => {
  const { cwd, prefix, bin, log, invoke } = fixture(t);
  const clang = join(bin, 'clangd');
  writeFileSync(clang, `#!/bin/sh\n: > "${join(cwd, 'launched')}"\n`, { mode: 0o700 });
  const result = invoke(setup, ['--profile', 'clang', '--profile', 'python', '--prefix', prefix]);
  assert.equal(result.status, 0, result.stderr);
  assert.deepEqual(JSON.parse(result.stdout), { servers: { clang: [clang] } });
  assert.match(result.stderr, /python: not found/);
  assert(!existsSync(log));
  assert(!existsSync(prefix));
  assert(!existsSync(join(cwd, 'launched')));
});

test('LSP setup installs only confirmed missing profiles, then generates a usable manifest', t => {
  const { cwd, prefix, bin, log, invoke } = fixture(t);
  writeFileSync(join(bin, 'typescript-language-server'), '#!/bin/sh\nexit 1\n', { mode: 0o700 });
  const args = ['--profile', 'typescript', '--profile', 'python', '--prefix', prefix, '--install'];
  const unconfirmed = invoke(setup, args);
  assert.equal(unconfirmed.status, 1);
  assert.match(unconfirmed.stderr, /--yes to confirm/);
  assert(!existsSync(prefix));
  assert(!existsSync(log));

  const installed = invoke(setup, [...args, '--yes']);
  assert.equal(installed.status, 0, installed.stderr);
  const config = JSON.parse(installed.stdout);
  assert.deepEqual(config.servers, {
    typescript: [join(bin, 'typescript-language-server'), '--stdio'],
    python: [realpathSync(process.execPath),
      realpathSync(join(prefix, 'python', 'node_modules', 'pyright', 'langserver.index.js')), '--stdio'],
  });
  const install = JSON.parse(readFileSync(log, 'utf8'));
  assert(install.includes('--ignore-scripts'));
  assert.deepEqual(install.slice(install.indexOf('--') + 1), ['pyright@1.1.414']);
  const path = join(cwd, 'config.json');
  writeFileSync(path, installed.stdout);
  const generated = invoke(manifest, ['lsp', path]);
  assert.equal(generated.status, 0, generated.stderr);
  const argv = JSON.parse(generated.stdout).session_argv;
  assert(argv.join(' ').includes('langserver.index.js'));

  const reused = invoke(setup, [...args, '--yes']);
  assert.equal(reused.status, 0, reused.stderr);
  assert.deepEqual(JSON.parse(reused.stdout), config);
  assert.equal(readFileSync(log, 'utf8').trim().split('\n').length, 1);
});

test('LSP setup does not report a failed install as available or overwrite it on retry', t => {
  const { prefix, log, invoke } = fixture(t);
  const args = ['--profile', 'yaml', '--prefix', prefix, '--install', '--yes'];
  const failed = invoke(setup, args);
  assert.equal(failed.status, 1);
  assert.equal(failed.stdout, '');
  assert.match(failed.stderr, /npm install failed \(13\)/);
  const retried = invoke(setup, args);
  assert.equal(retried.status, 1);
  assert.match(retried.stderr, /Refusing to overwrite/);
  assert.equal(readFileSync(log, 'utf8').trim().split('\n').length, 1);
});
