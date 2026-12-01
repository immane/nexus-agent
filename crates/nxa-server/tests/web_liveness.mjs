// Run with: node --test crates/nxa-server/tests/web_*.mjs
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import vm from 'node:vm';

const source = readFileSync(new URL('../web/app.js', import.meta.url), 'utf8');

function fixture() {
  const timers = new Map();
  let nextTimer = 0;
  let healthy = true;
  let gate = null;
  const calls = [];
  const notices = new Map();
  const credentials = [];
  const state = {
    connected: true,
    credential: 'a'.repeat(64),
    connecting: false,
    connectGeneration: 0,
    active: false,
    submitting: false,
    session: null,
    sessionStreams: new Map(),
    healthWatching: false,
    healthTimer: 0,
    healthFailures: 0,
    healthChecking: false,
    serverDown: false,
    connectedStatus: '',
    connectionTone: '',
    runStatus: '',
  };
  const dom = { connectionDetail: { textContent: '' } };
  const context = vm.createContext({
    state,
    dom,
    document: { hidden: false },
    AbortController,
    setTimeout(fn, ms) {
      const id = ++nextTimer;
      timers.set(id, { fn, ms });
      return id;
    },
    clearTimeout(id) { timers.delete(id); },
    setRunStatus(text) { state.runStatus = text; },
    setConnectionStatus(text, tone) {
      state.connectedStatus = text;
      state.connectionTone = tone;
    },
    updateControls() {},
    updateConnectionDetail() { calls.push('detail'); },
    refreshSavedSessions: async () => { calls.push('saved'); },
    resumeIfNeeded: async () => { calls.push('resume'); },
    addNotice(kind, text, key) {
      calls.push(`notice:${key}`);
      const notice = { kind, text, key };
      notices.set(key, notice);
      return notice;
    },
    removeNotice(key) {
      calls.push(`remove:${key}`);
      notices.delete(key);
    },
    api: async (path, options) => {
      calls.push(path);
      credentials.push(options?.credential);
      if (gate) await gate.promise;
      if (!healthy) throw new TypeError('Failed to fetch');
      return { status: 'ok' };
    },
  });
  vm.runInContext(
    source.slice(source.indexOf('/* Connection health */'), source.indexOf('/* Configuration and model choices */')),
    context,
  );
  const next = () => {
    const [id, entry] = [...timers].sort((left, right) => left[1].ms - right[1].ms)[0];
    timers.delete(id);
    return entry;
  };
  return {
    state,
    dom,
    calls,
    notices,
    credentials,
    run: (code) => vm.runInContext(code, context),
    settled: () => new Promise((resolve) => setImmediate(resolve)),
    setHealthy(value) { healthy = value; },
    pause() {
      gate = {};
      gate.promise = new Promise((resolve) => { gate.resolve = resolve; });
    },
    resume() {
      gate.resolve();
      gate = null;
    },
    delays: () => [...timers.values()].map(entry => entry.ms).sort((left, right) => left - right),
    tick() {
      const entry = next();
      entry.fn();
      return entry.ms;
    },
  };
}

test('two missed checks report an unreachable server and a later check restores it', async () => {
  const f = fixture();
  f.run('startConnectionWatch()');
  assert.equal(f.state.healthWatching, true);
  assert.deepEqual(f.delays(), [5000]);

  f.setHealthy(false);
  assert.equal(f.tick(), 5000);
  await f.settled();
  assert.equal(f.state.healthFailures, 1);
  assert.equal(f.state.connectedStatus, '');
  assert.equal(f.state.serverDown, false);
  assert.deepEqual(f.delays(), [5000]);

  assert.equal(f.tick(), 5000);
  await f.settled();
  assert.equal(f.state.serverDown, true);
  assert.equal(f.state.connectedStatus, 'Server unreachable');
  assert.equal(f.state.connectionTone, 'error');
  assert.equal(f.state.runStatus, 'Server unreachable');
  assert.equal(f.dom.connectionDetail.textContent, 'The local nxa server is not responding. Waiting to reconnect…');
  assert.equal(f.notices.has('server-unreachable'), true);
  assert.equal(f.state.connected, true, 'the outage must not discard the session view');
  assert.equal(f.state.credential, 'a'.repeat(64), 'the outage must not discard the token');
  assert.deepEqual(f.credentials, ['', '']);

  f.run('startConnectionWatch()');
  assert.equal(f.state.serverDown, true, 'restarting the watch does not hide an outage');
  assert.equal(f.notices.has('server-unreachable'), true);

  f.setHealthy(true);
  f.tick();
  await f.settled();
  assert.equal(f.state.serverDown, false);
  assert.equal(f.state.connectedStatus, 'Connected');
  assert.equal(f.state.connectionTone, 'ok');
  assert.equal(f.notices.has('server-unreachable'), false);
  assert.ok(f.calls.includes('saved'), 'recovery reloads the saved-session list');
  assert.deepEqual(f.delays(), [5000], 'checks continue after recovery');
});

test('one transient failure stays quiet and an active run resumes after recovery', async () => {
  const f = fixture();
  f.state.active = true;
  f.state.session = 'session-a';
  f.run('startConnectionWatch()');

  f.setHealthy(false);
  f.tick();
  await f.settled();
  f.setHealthy(true);
  f.tick();
  await f.settled();
  assert.equal(f.state.serverDown, false);
  assert.equal(f.state.connectedStatus, '');
  assert.equal(f.state.healthFailures, 0);
  assert.equal(f.calls.includes('notice:server-unreachable'), false);

  f.setHealthy(false);
  f.tick();
  await f.settled();
  f.tick();
  await f.settled();
  assert.equal(f.state.serverDown, true);
  assert.equal(f.state.runStatus, '', 'an active run keeps its own status text');

  f.setHealthy(true);
  f.tick();
  await f.settled();
  assert.ok(f.calls.includes('resume'), 'the foreground run is checked again');
});

test('a stopped watch ignores an in-flight result, and hidden pages do not poll', async () => {
  const f = fixture();
  f.run('startConnectionWatch()');
  f.pause();
  f.tick();
  await f.settled();
  assert.equal(f.state.healthChecking, true);

  f.run('stopConnectionWatch()');
  assert.equal(f.state.healthWatching, false);
  f.setHealthy(false);
  f.resume();
  await f.settled();
  assert.equal(f.state.healthFailures, 0);
  assert.equal(f.state.connectedStatus, '');
  assert.deepEqual(f.delays(), []);

  f.run('document.hidden = true; startConnectionWatch()');
  assert.deepEqual(f.delays(), []);
  f.run('document.hidden = false');
  await f.run('checkServerHealth()');
  assert.equal(f.calls.at(-1), '/health');
  assert.deepEqual(f.delays(), [5000]);
});

test('watch wiring pauses with the page and resumes on focus or return', () => {
  assert.match(source, /window\.addEventListener\('pagehide', \(\) => \{[\s\S]{0,80}?stopConnectionWatch\(\)/);
  assert.match(source, /window\.addEventListener\('pageshow', \(event\) => \{[\s\S]{0,120}?startConnectionWatch\(\)/);
  assert.match(source, /document\.addEventListener\('visibilitychange', \(\) => \{[\s\S]{0,400}?checkServerHealth\(\)/);
  assert.match(source, /window\.addEventListener\('focus', \(\) => \{[\s\S]{0,120}?checkServerHealth\(\)/);
  assert.match(source, /function markUnauthorized\(\) \{\n  stopConnectionWatch\(\);/);
  assert.match(source, /function disconnect\(\) \{[\s\S]{0,120}?stopConnectionWatch\(\)/);
  assert.match(source, /setConnectionStatus\('Connected', 'ok'\);\n    updateConnectionDetail\(\);\n    clearServerDown\(\);\n    startConnectionWatch\(\);/);
});

test('a hanging health check aborts after its bounded timeout', async () => {
  const f = fixture();
  f.run('startConnectionWatch()');
  f.run(`api = (path, options) => new Promise((resolve, reject) => {
    options.signal.addEventListener('abort', () => {
      globalThis.probeAborted = true;
      reject(new TypeError('aborted'));
    });
  })`);
  f.tick();
  await f.settled();
  assert.deepEqual(f.delays(), [2500], 'the probe carries its own timeout');
  f.tick();
  await f.settled();
  assert.equal(f.run('Boolean(probeAborted)'), true);
  assert.equal(f.state.healthFailures, 1);
  assert.deepEqual(f.delays(), [5000]);
});
