import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import vm from 'node:vm';

const source = readFileSync(new URL('../web/app.js', import.meta.url), 'utf8');

test('project import matches session IDs, skips unknown projects and never overwrites server bindings', () => {
  const context = vm.createContext({});
  vm.runInContext(source.slice(source.indexOf('function projectImportCandidates('),
    source.indexOf('const projectImportPreview')), context);
  const rows = vm.runInContext(`projectImportCandidates(
    [{session:'a', title:'Same title'}, {session:'b', title:'Same title'},
     {session:'c', project:null}, {session:'d'}],
    [{id:'math', label:'Math'}],
    {a:{project:'math'}, b:{project:'missing'}, c:{project:'math'}, other:{project:'math'}})
  `, context);
  assert.deepEqual(Array.from(rows, row => [row.session, row.project.id]), [['a', 'math']]);
});

test('long histories request only the latest page until explicitly paginated', async () => {
  const paths = [];
  const context = vm.createContext({
    api: async (path) => {
      paths.push(path);
      if (paths.length === 1) return { last_sequence: 700, next_before: 601, items: [{ sequence: 700 }] };
      return { next_before: 3, items: [{ sequence: 3 }, { sequence: 4, content: 'full result' }] };
    },
  });
  vm.runInContext(source.slice(source.indexOf('function loadHistoryPreview('),
    source.indexOf('function renderHistoricalAssistant(')), context);
  const preview = await vm.runInContext(`loadHistoryPreview('/history')`, context);
  assert.deepEqual(paths, ['/history?before=latest&limit=100']);
  assert.deepEqual(Array.from(preview.items, item => item.sequence), [700]);
  assert.equal(preview.cursor, 601);
  const result = await vm.runInContext(`(async () => {
     const page = await loadHistoryPage('/history', 5);
    return mergeHistoryItems([{ sequence: 4 }, { sequence: 9 }], page.items);
  })()`, context);
  assert.equal(paths.at(-1), '/history?before=5&limit=100');
  assert.deepEqual(Array.from(result, item => item.sequence), [3, 4, 9]);
  assert.equal(result[1].content, 'full result');
});

function deferred() {
  let resolve, reject;
  const promise = new Promise((yes, no) => { resolve = yes; reject = no; });
  return { promise, resolve, reject };
}

function fixture(respond) {
  const state = {
    connected: true, session: 'old', selection: { provider: 'local', model: 'fast' },
    connecting: false, historyLoading: false, submitting: false, inFlightUnknown: false,
    sessionProvider: 'local', sessionModel: 'slow', sessionProjectId: 'project-a',
    savedPersistence: true, choices: [], projects: { enabled: true },
    projectChoices: [], savedSessions: [], approvals: new Map(),
  };
  const dom = new Proxy({}, { get(target, key) {
    return target[key] ||= {
      dataset: {}, value: 'draft', childElementCount: 1,
      setAttribute(name, value) { this[name] = value; }, querySelectorAll() { return []; },
    };
  } });
  const requests = [];
  const notices = [];
  const messages = [];
  const rendered = [];
  const statuses = [];
  const timers = new Map();
  let nextTimer = 0;
  const makeNode = (tag, css, text) => ({
    tag, css, text, textContent: text, dataset: {}, children: [], isConnected: true,
    get childElementCount() { return this.children.length; },
    setAttribute() {},
    append(...children) { this.children.push(...children); },
    prepend(...children) { this.children.unshift(...children); },
    replaceChildren(...children) { this.children = children; },
    querySelectorAll() { return []; },
    getBoundingClientRect() { return { top: 0, bottom: 1 }; },
    remove() { this.removed = true; },
    addEventListener(_, listener) { this.click = listener; },
  });
  dom.conversation = makeNode('section');
  dom.main.getBoundingClientRect = () => ({ top: 0 });
  dom.main.scrollTop = 300;
  dom.message.focus = () => {};
  let release;
  let failure;
  const context = vm.createContext({
    state, dom,
    api: async (path, options) => {
      requests.push({ path, ...options });
      if (release) await release.promise;
      if (failure) throw failure;
      if (respond) return respond(path, requests.length, ApiError, options);
      if (path.endsWith('/history?before=latest&limit=100')) return { items: [], next_before: 1 };
      return { session: 'saved' };
    },
    savedSessionMeta: () => ({}), rememberSession() {}, rememberCurrentSession() {},
    stopStream() {}, resetRunState() {}, ensureProjectExpanded() {}, renderSidebarTree() {},
    updateSessionDisplay() {}, populateModels() {}, renderPromptInbox(inbox) { state.inbox = inbox; },
    refreshSavedSessions: async () => {}, setRunStatus: (label) => statuses.push(label),
    projectImageObserver: undefined, observeProjectImages() {},
    plainTitle: (title) => title,
    scrollToBottomSoon() { dom.main.scrollTop = 300; }, updateJumpLatest() {},
    renderHistory(items, content) {
      rendered.push(Array.from(items, item => item.sequence));
      content.replaceChildren(...items.map((item, index) => {
        const article = makeNode('article', '', item.sequence);
        article.dataset.historySequence = String(item.sequence);
        article.getBoundingClientRect = () => {
          const top = index * 100 - dom.main.scrollTop;
          return { top, bottom: top + 100 };
        };
        return article;
      }));
    },
    AbortController,
    setTimeout(fn) { timers.set(++nextTimer, fn); return nextTimer; },
    clearTimeout(id) { timers.delete(id); },
    addNotice: (_, message, key, action) => {
      const notice = makeNode('div', 'notice', message);
      notice.action = action;
      notices.push(notice);
      return notice;
    },
    node: makeNode, flushText() {}, appendNode: message => messages.push(message),
    imageMime: file => file.type === 'image/png' ? file.type : null,
    clearDraftAttachments() { state.attachmentDraft = []; state.attachmentDraftId = null; },
    renderDraftAttachments() {},
    selectDraftSkill(skill) { state.skillDraft = skill; },
    readDraftAttachments: async files => files.map(file => ({ name: file.name, text: 'notes' })),
    crypto: { randomUUID: () => 'submission-1' },
    attachStream: async () => {}, setSessionTitleFromInput() {},
    updateComposerActivity() {}, updateModelDisplay() {}, updateProjectDisplay() {},
    updateConfigBusy() {},
    updateProjectFormControls() {},
    updateSidebarProjectControls() {},
    window: { confirm() { throw new Error('Unexpected confirmation'); } },
  });
  const ApiError = vm.runInContext(
    `${source.slice(source.indexOf('class ApiError'), source.indexOf('async function api('))}\nApiError`,
    context,
  );
  for (const [start, end] of [
    ['async function loadSessionHistory(', 'function renderHistoricalAssistant('],
    ['function currentSavedView(', 'function resetRunState('],
    ['async function ensureSession(', '/* Sending */'],
    ['function inboxImageRetry(', 'async function askSideQuestion('],
    ['async function sendMessage(', '// True when an assistant message'],
  ]) vm.runInContext(source.slice(source.indexOf(start), source.indexOf(end)), context);
  return {
    state, dom, requests, notices, messages, rendered, statuses, run: (code) => vm.runInContext(code, context),
    tick() {
      for (const [id, fn] of [...timers]) if (timers.delete(id)) fn();
    },
    settled: () => new Promise(resolve => setImmediate(resolve)),
    pause() { release = {}; release.promise = new Promise((resolve) => { release.resolve = resolve; }); },
    resume() { release.resolve(); },
    fail() { failure = new Error('offline'); },
  };
}

test('history is visible before restore and sending early preserves the draft without auto-submission', async () => {
  const restoring = deferred();
  const f = fixture(path => path.endsWith('/restore') ? restoring.promise
    : path.endsWith('/inbox') ? { items: [] } : { items: [{ sequence: 9 }], next_before: 1 });
  const opening = f.run("openSavedSession('saved')");
  assert.equal(f.dom.main['aria-busy'], 'true');
  assert.equal(f.dom.message.disabled, false);
  f.tick();
  await opening;
  assert.deepEqual(f.rendered, [[9]]);
  assert.equal(f.dom.conversation.hidden, false);
  assert.equal(f.dom.main['aria-busy'], 'false');
  assert.equal(f.dom.send.disabled, false);
  assert.equal(f.statuses.at(-1), 'Ready');
  f.state.attachmentDraft = [{ name: 'notes.md', type: 'text/plain' }];
  f.state.skillDraft = { id: 'review' };
  await f.run('sendMessage()');
  assert.equal(f.dom.message.value, 'draft');
  assert.equal(f.state.attachmentDraft.length, 1);
  assert.equal(f.state.skillDraft.id, 'review');
  assert.equal(f.statuses.at(-1), 'Preparing model…');
  restoring.resolve({ session: 'saved' });
  await f.settled();
  assert.equal(f.statuses.at(-1), 'Ready to send');
  assert.equal(f.dom.message.value, 'draft');
  assert.deepEqual(f.requests.map(r => r.path), [
    '/sessions/saved/history?before=latest&limit=100', '/sessions/saved/restore', '/sessions/saved/inbox',
  ]);
});

test('restore failure stays silent until send and never hides saved history', async () => {
  let attempts = 0;
  const f = fixture((path, _, ApiError) => {
    if (path.endsWith('/restore')) {
      if (++attempts === 1) throw new ApiError(503, 'provider credential is unavailable');
      return { session: 'saved' };
    }
    return { items: [{ sequence: 2 }], next_before: 1 };
  });
  await f.run("openSavedSession('saved')");
  f.tick();
  await f.settled();
  assert.equal(f.state.session, 'saved');
  assert.deepEqual(f.rendered, [[2]]);
  assert.equal(f.notices.length, 0);
  await f.run('sendMessage()');
  assert.match(f.notices.at(-1).text, /provider credential is unavailable/);
  assert.equal(f.dom.message.value, 'draft');
  f.notices.at(-1).action.run();
  f.tick();
  await f.settled();
  assert.equal(f.state.savedView.restoreState, 'ready');
  assert.equal(f.requests.some(r => r.path.endsWith('/runs')), false);
  assert.equal(f.dom.message.value, 'draft');
});

test('upward scrolling loads one older page at a time, preserves the anchor, and retries on demand', async () => {
  const older = deferred();
  let retry = false;
  const f = fixture(path => {
    if (path.includes('before=latest')) return { items: [{ sequence: 5 }, { sequence: 6 }], next_before: 5 };
    if (path.includes('before=5')) return older.promise;
    if (!retry) throw new Error('offline');
    return { items: [{ sequence: 2 }], next_before: 1 };
  });
  await f.run("openSavedSession('saved')");
  f.dom.main.scrollTop = 40;
  f.run('maybeLoadEarlierSavedHistory(40)');
  f.run('maybeLoadEarlierSavedHistory(0, true)');
  assert.equal(f.requests.length, 2, 'a second scroll cannot fetch the same page');
  older.resolve({ items: [{ sequence: 4 }], next_before: 4 });
  await f.settled();
  assert.deepEqual(f.rendered, [[5, 6], [4, 5, 6]]);
  assert.equal(f.dom.main.scrollTop, 140, 'the visible record keeps its screen position');

  f.dom.main.scrollTop = 0;
  f.run('maybeLoadEarlierSavedHistory(0)');
  await f.settled();
  assert.match(f.state.savedView.more.textContent, /Retry/);
  f.run('maybeLoadEarlierSavedHistory(0, true)');
  assert.equal(f.requests.length, 3, 'scrolling does not repeatedly retry a failure');
  retry = true;
  f.state.savedView.more.click();
  await f.settled();
  assert.equal(f.state.savedView.more.hidden, true);
  assert.deepEqual(f.rendered.at(-1), [2, 4, 5, 6]);
});

test('rapid switching ignores old history and bounds restores to the active job and latest selection', async () => {
  const historyA = deferred();
  const restoreA = deferred();
  const f = fixture(path => {
    if (path === '/sessions/a/restore') return restoreA.promise;
    if (path === '/sessions/c/restore') return { session: 'c' };
    if (path.endsWith('/inbox')) return { items: [] };
    if (path.startsWith('/sessions/a/')) return historyA.promise;
    return { items: [{ sequence: path.startsWith('/sessions/c/') ? 3 : 2 }], next_before: 1 };
  });
  const openingA = f.run("openSavedSession('a')");
  f.tick();
  await f.run("openSavedSession('b')");
  await f.run("openSavedSession('c')");
  f.tick();
  assert.equal(f.requests[0].signal.aborted, true);
  assert.deepEqual(f.requests.filter(r => r.method === 'POST').map(r => r.path), ['/sessions/a/restore']);
  historyA.resolve({ items: [{ sequence: 1 }], next_before: 1 });
  await openingA;
  assert.deepEqual(f.rendered, [[2], [3]]);
  restoreA.resolve({ session: 'a', project: 'other' });
  await f.settled();
  assert.equal(f.state.session, 'c');
  assert.equal(f.state.sessionProjectId, null);
  assert.deepEqual(f.requests.filter(r => r.method === 'POST').map(r => r.path), [
    '/sessions/a/restore', '/sessions/c/restore',
  ]);
});

test('reopening the same binding reuses an in-flight restore', async () => {
  const restore = deferred();
  const f = fixture(path => path.endsWith('/restore') ? restore.promise
    : path.endsWith('/inbox') ? { items: [] } : { items: [], next_before: 1 });
  await f.run("openSavedSession('saved')");
  f.tick();
  await f.run("openSavedSession('another')");
  await f.run("openSavedSession('saved')");
  restore.resolve({ session: 'saved' });
  await f.settled();
  assert.equal(f.state.savedView.restoreState, 'ready');
  assert.equal(f.requests.filter(r => r.path.endsWith('/restore')).length, 1);
});

test('a live run is attached only after history is visible and its saved records are not repeated', async () => {
  const history = deferred();
  const f = fixture(path => {
    if (path.endsWith('/restore')) return { session: 'saved' };
    if (path.endsWith('/inbox')) return { active_run: 'live', recent: [{ run: 'live', input: 'existing run' }] };
    return history.promise;
  });
  const opening = f.run("openSavedSession('saved')");
  f.tick();
  await f.settled();
  assert.equal(f.state.active, undefined);
  history.resolve({ items: [{ sequence: 1, run: 'past' }, { sequence: 2, run: 'live' }], next_before: 1 });
  await opening;
  assert.deepEqual(f.rendered, [[1]]);
  assert.equal(f.state.run, 'live');
  assert.equal(f.state.active, true);
  assert.equal(f.messages.length, 1);
  assert.equal(f.requests.some(r => r.path.endsWith('/runs')), false);
});

test('saved server assignments override the selected project and unknown desktop sessions are not rebound', async () => {
  const f = fixture();
  f.state.savedProjectBindings = true;
  f.state.embedded = true;
  f.state.projectSelection = { id: 'current' };
  f.state.projectChoices = [{ id: 'math' }, f.state.projectSelection];
  f.state.savedSessions = [{ session: 'unknown' }, { session: 'saved', project: 'math' }];
  await f.run("openSavedSession('unknown')");
  assert.equal(f.requests.length, 0);
  await f.run("openSavedSession('saved')");
  f.tick();
  await f.settled();
  assert.equal(f.requests.find(r => r.path.endsWith('/restore')).body.project, 'math');
  assert.equal(f.state.sessionProjectId, 'math');
});

test('model selection remains available during a run and changes the next task only', async () => {
  const f = fixture();
  f.state.active = true;
  f.run('updateControls()');
  assert.equal(f.dom.modelTrigger.disabled, false);
  assert.equal(f.dom.model.disabled, false);
  assert.equal(f.state.sessionModel, 'slow');
  f.state.active = false;
  await f.run('ensureSession()');
  assert.equal(f.requests[0].path, '/sessions/old/restore');
  assert.deepEqual(JSON.parse(JSON.stringify(f.requests[0].body)), {
    provider: 'local', model: 'fast', project: 'project-a',
  });
  assert.equal(f.state.session, 'old');
  assert.equal(f.state.sessionModel, 'fast');
  await f.run('ensureSession()');
  assert.equal(f.requests.length, 1);
});

test('failed model switches preserve the binding and missing persistence is explicit', async () => {
  const f = fixture();
  f.fail();
  await assert.rejects(f.run('ensureSession()'), /offline/);
  assert.equal(f.state.sessionModel, 'slow');
  f.state.savedPersistence = false;
  await assert.rejects(f.run('ensureSession()'), /requires --session-store/);
  assert.equal(f.requests.length, 1);
});

test('turning teamwork off is sent as a binding and rebinds an idle saved session', async () => {
  const f = fixture();
  f.state.sessionModel = 'fast';
  f.state.sessionDelegation = true;
  f.state.teamwork = false;
  await f.run('ensureSession()');
  assert.equal(f.requests[0].path, '/sessions/old/restore');
  assert.equal(f.requests[0].body.delegation, false);
  assert.equal(f.state.sessionDelegation, false);
  await f.run('ensureSession()');
  assert.equal(f.requests.length, 1, 'an unchanged binding is not restored again');

  f.state.session = null;
  f.state.projectSelection = { id: 'project-a' };
  await f.run('ensureSession()');
  assert.equal(f.requests[1].path, '/sessions');
  assert.equal(f.requests[1].body.delegation, false);
});

test('sending immediately shows one pending user message and confirms it after restoring an expired session', async () => {
  const f = fixture((_, attempt, ApiError) => {
    if (attempt === 1) throw new ApiError(404, 'unknown session');
    if (attempt === 2) return { session: 'old', delegation: false };
    return { reply: 'accepted', run: 'next-run' };
  });
  Object.assign(f.state, { sessionModel: 'fast', teamwork: false, sessionDelegation: false });

  f.pause();
  const pending = f.run('sendMessage()');
  const status = f.messages[0].children[0].children[1];
  assert.equal(f.dom.message.value, '');
  assert.equal(status.text, 'Sending…');
  assert.equal(f.messages[0].children[1].text, 'draft');
  f.dom.message.value = 'next draft';
  f.resume();
  await pending;

  assert.deepEqual(f.requests.map(({ path }) => path), [
    '/sessions/old/runs', '/sessions/old/restore', '/sessions/old/runs',
  ]);
  assert.deepEqual(JSON.parse(JSON.stringify(f.requests[1].body)), {
    provider: 'local', model: 'fast', project: 'project-a', delegation: false,
  });
  assert.equal(f.requests[2].body, f.requests[0].body);
  assert.equal(f.requests[2].body.submission_id, 'submission-1');
  assert.equal(f.state.session, 'old');
  assert.equal(f.state.run, 'next-run');
  assert.equal(f.dom.message.value, 'next draft');
  assert.equal(f.messages.length, 1);
  assert.equal(status.removed, true);
  assert.deepEqual(f.notices, []);
});

for (const { name, fail, requests, message, unknown = false, saved = true } of [
  { name: 'missing saved history', fail: (attempt, E) => new E(404,
    attempt === 1 ? 'unknown session' : 'saved session was not found'),
  requests: 2, message: /saved session was not found/ },
  { name: 'failed restore connection', fail: (attempt, E) => attempt === 1
    ? new E(404, 'unknown session') : new Error('offline'),
  requests: 2, message: /Could not restore the session/ },
  { name: 'disabled persistence', fail: (_, E) => new E(404, 'unknown session'),
    requests: 1, message: /Copy your draft before starting a new session/, saved: false },
  { name: 'a second expiration', fail: (attempt, E) => attempt === 2
    ? null : new E(404, 'unknown session'),
  requests: 3, message: /unknown session/ },
  { name: 'an unrelated 404', fail: (_, E) => new E(404, 'unknown route'),
    requests: 1, message: /unknown route/ },
  { name: 'an uncertain submission', fail: () => new Error('offline'),
    requests: 1, message: /Do not resend blindly/, unknown: true },
  { name: 'an invalid acknowledgment', fail: () => null,
    requests: 1, message: /Do not resend blindly/, unknown: true },
  { name: 'an uncertain retry', fail: (attempt, E) => {
    if (attempt === 1) return new E(404, 'unknown session');
    return attempt === 3 ? new Error('offline') : null;
  }, requests: 3, message: /Do not resend blindly/, unknown: true },
]) {
  test(`${name} handles the pending draft without further submissions`, async () => {
    const f = fixture((_, attempt, ApiError) => {
      const error = fail(attempt, ApiError);
      if (error) throw error;
      return { session: 'old' };
    });
    Object.assign(f.state, { sessionModel: 'fast', savedPersistence: saved });
    await f.run('sendMessage()');

    assert.equal(f.requests.length, requests);
    assert.equal(f.dom.message.value, '');
    assert.equal(f.state.session, 'old');
    assert.equal(f.state.inFlightUnknown, unknown);
    assert.equal(f.state.submitting, false);
    assert.match(f.notices[0].text, message);
    if (unknown) {
      assert.equal(f.messages[0].children[0].children[1].textContent, 'Submission unknown');
      assert.equal(f.notices[0].children.length, 0);
    } else {
      assert.equal(f.messages[0].removed, true);
      const [restore, feedback] = f.notices[0].children;
      assert.equal(restore.text, 'Restore draft');
      f.dom.message.value = 'new draft';
      restore.click();
      assert.match(feedback.textContent, /Clear your current draft/);
      assert.equal(f.dom.message.value, 'new draft');
      f.dom.message.value = '';
      restore.click();
      assert.equal(f.dom.message.value, 'draft');
    }
  });
}

test('an explicit rejection can restore the original attachment and skill without sending again', async () => {
  const f = fixture((_, attempt, ApiError) => {
    if (attempt === 2) throw new ApiError(409, 'Skill is no longer available');
    return {};
  });
  const files = [{ name: 'notes.txt', type: 'text/plain' }];
  const skill = { id: 'user:example' };
  Object.assign(f.state, { sessionModel: 'fast', attachmentDraft: files, skillDraft: skill });
  const sending = f.run('sendMessage()');
  assert.equal(f.state.skillDraft, null);
  assert.equal(f.state.attachmentDraft.length, 0);
  assert.match(f.messages[0].children[1].text, /Attached: notes.txt/);
  await sending;
  assert.equal(f.requests[0].body.files[0].name, 'notes.txt');
  assert.equal(f.requests[1].body.skill_id, skill.id);
  f.notices[0].children[0].click();
  assert.equal(f.state.attachmentDraft, files);
  assert.equal(f.state.skillDraft, skill);
  assert.equal(f.requests.length, 2);
});

test('sidebar width stays within its limits and leaves half the window for the conversation', () => {
  const context = vm.createContext({});
  vm.runInContext(source.slice(source.indexOf('const SIDEBAR_WIDTH_KEY'), source.indexOf('function viewportCssWidth(')), context);
  const clamp = (width, viewport) => vm.runInContext(`clampSidebarWidth(${width}, ${viewport})`, context);
  assert.equal(clamp(379.4, 1440), 379);
  assert.equal(clamp(100, 1440), 200);
  assert.equal(clamp(900, 1440), 480);
  assert.equal(clamp(450, 800), 400);
  assert.equal(clamp(300, 300), 200);
  assert.equal(clamp(NaN, 1440), null);
});
