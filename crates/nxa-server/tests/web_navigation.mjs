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

function fixture(respond, streams) {
  const state = {
    connected: true, session: 'old', selection: { provider: 'local', model: 'fast' },
    connecting: false, historyLoading: false, submitting: false, inFlightUnknown: false,
    sessionProvider: 'local', sessionModel: 'slow', sessionProjectId: 'project-a',
    savedPersistence: true, choices: [], projects: { enabled: true },
    projectChoices: [], savedSessions: [], approvals: new Map(),
    sessionStreams: new Map(), parkedSessions: new Map(), inboxFollowers: new Map(),
    sessionViewGeneration: 0,
    assistantItems: new Map(), reasoningItems: new Map(), tools: new Map(),
    delegateJobs: new Map(), notices: new Map(), noticeKeys: new Set(),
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
    get childNodes() { return this.children; },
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
    stopSessionStream() {}, ensureProjectExpanded() {}, renderSidebarTree() {},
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
    MAX_SSE_FRAME_CHARS: 1024,
    setTimeout(fn) { timers.set(++nextTimer, fn); return nextTimer; },
    clearTimeout(id) { timers.delete(id); },
    addNotice: (_, message, key, action) => {
      const notice = makeNode('div', 'notice', message);
      notice.action = action;
      notices.push(notice);
      return notice;
    },
    node: makeNode, flushText() {}, appendNode(message) {
      messages.push(message);
      dom.conversation.append(message);
    },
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
    ['function sessionSwitchLocked(', 'function updateProjectTreeState('],
    ['async function loadSessionHistory(', 'function renderHistoricalAssistant('],
    ['function currentSavedView(', 'function setSessionTitleFromInput('],
    ['async function ensureSession(', '/* Sending */'],
    ['function inboxImageRetry(', 'async function askSideQuestion('],
    ['async function sendMessage(', '// True when an assistant message'],
  ]) vm.runInContext(source.slice(source.indexOf(start), source.indexOf(end)), context);
  if (streams) {
    Object.assign(context, {
      fetch: streams.fetch, TextDecoder, MAX_STREAM_RETRIES: 2,
      document: { hidden: false },
      removeNotice() {}, markStreamingDone() {},
      appendAssistantText: ({ text }) => messages.push({ session: state.session, text }),
      finishRun: ({ outcome }) => {
        state.active = false;
        state.runTerminal = true;
        state.lastOutcome = outcome;
      },
    });
    for (const [start, end] of [
      ['function inboxMayStartRun(', 'function inboxImageRetry('],
      ['async function attachStream(', '/* Markdown */'],
      ['function showApproval(', '/* Usage */'],
      ['async function fetchSnapshot(', '/* Interface settings */'],
      ['async function cancelRun(', '/* Initial state */'],
    ]) vm.runInContext(source.slice(source.indexOf(start), source.indexOf(end)), context);
  }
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

function streamFixture() {
  const streams = new Map();
  const requests = [];
  return {
    requests,
    fetch: async (path, { signal }) => {
      const body = new ReadableStream({ start(controller) { streams.set(path, { controller, signal }); } });
      requests.push(path);
      return { ok: true, body };
    },
    emit(path, seq, kind, detail = {}) {
      streams.get(path).controller.enqueue(Buffer.from(`data: ${JSON.stringify({ seq, kind, detail })}\n\n`));
    },
    close(path) { streams.get(path).controller.close(); },
    aborted(path) { return streams.get(path).signal.aborted; },
  };
}

test('Windows saved history uses the existing run binding after refresh', async () => {
  const f = fixture(path => {
    if (path.includes('/history?')) return {
      items: [{ sequence: 1, run: 'run-1', kind: 'user' }, { sequence: 2, run: 'run-1', kind: 'assistant' }],
      next_before: 1,
    };
    if (path.endsWith('/inbox')) return { items: [], active_run: 'run-1', recent: [{ run: 'run-1', input: 'synthetic' }] };
    return { session: 'saved', project: 'default' };
  });
  f.state.projects.mode = 'windows-beta';
  f.state.projectChoices = [{ id: 'default' }];
  f.state.savedSessions = [{ session: 'saved', project: 'default', provider: 'local', model: 'old-id', delegation_requested: false }];
  await f.run("openSavedSession('saved')");
  f.tick();
  await f.settled();
  assert.deepEqual(f.rendered.at(-1), [1, 2]);
  assert.equal(f.state.run, 'run-1');
  assert.equal(f.messages.length, 0, 'already recorded prompt is not duplicated');
  assert.deepEqual(JSON.parse(JSON.stringify(f.requests.find(r => r.path.endsWith('/restore')).body)),
    { provider: 'local', model: 'old-id', project: 'default', delegation: false });
  assert(!f.requests.some(r => r.path.endsWith('/runs')));
});

test('after Windows Server restart history opens without silently selecting another model', async () => {
  const f = fixture(() => ({ items: [{ sequence: 1 }], next_before: 1 }));
  f.state.projects.mode = 'windows-beta';
  f.state.projectChoices = [{ id: 'default' }];
  f.state.savedSessions = [{ session: 'saved', project: 'default' }];
  await f.run("openSavedSession('saved')");
  f.tick();
  assert.deepEqual(f.rendered.at(-1), [1]);
  assert(f.state.savedView.needsModel);
  assert.equal(f.state.selection, null);
  assert.equal(f.requests.length, 1);
});

test('two conversations keep independent streams, drafts, approvals and cancellation targets', async () => {
  const streams = streamFixture();
  const a = '/sessions/old/runs/run-a/events';
  const b = '/sessions/saved/runs/run-b/events';
  const f = fixture(path => {
    if (path.includes('/history?')) return { items: [], next_before: 1 };
    if (path.endsWith('/inbox')) return { items: [] };
    if (path.endsWith('/restore')) return { session: 'saved' };
    if (path === '/sessions/saved/runs') return { reply: 'accepted', run: 'run-b' };
    if (path.endsWith('/cancel') || path.endsWith('/approve')) return { reply: 'accepted' };
    assert.fail(`unexpected request: ${path}`);
  }, streams);
  f.run("startDisplayingRun('run-a', 'A')");
  await f.settled();
  f.dom.message.value = 'draft for A';
  await f.run("openSavedSession('saved')");
  f.tick();
  await f.settled();
  f.dom.message.value = 'question for B';
  await f.run('sendMessage()');
  await f.settled();
  assert.deepEqual(streams.requests, [a, b]);
  assert.equal(streams.aborted(a), false);

  streams.emit(a, 1, 'approval-required', { approval: 'approve-a', call: 'call-a' });
  streams.emit(b, 1, 'assistant-text', { text: 'answer for B' });
  await f.settled();
  assert.equal(f.state.parkedSessions.get('old').activity, 'approval');
  assert.equal(f.state.approvals.size, 0);
  assert.equal(f.messages.at(-1).text, 'answer for B');
  await f.run('cancelRun()');
  assert.equal(f.requests.at(-1).path, '/sessions/saved/runs/run-b/cancel');

  await f.run("openSavedSession('old')");
  assert.equal(f.dom.message.value, 'draft for A');
  assert.equal(f.state.run, 'run-a');
  const approval = f.state.approvals.get('approve-a');
  assert.equal(approval.call, 'call-a');
  await f.run("decide(state.approvals.get('approve-a'), true)");
  assert.equal(f.requests.at(-1).path, '/sessions/old/runs/run-a/approve');
  assert.equal(f.requests.at(-1).body.call, 'call-a');
  assert.deepEqual(streams.requests, [a, b], 'switching must not attach competing streams');

  streams.emit(b, 2, 'run-finished', { outcome: 'cancelled' });
  streams.close(b);
  streams.emit(a, 2, 'run-finished', { outcome: 'completed' });
  streams.close(a);
  await f.settled();
  assert.equal(f.state.lastOutcome, 'completed');
  assert.equal(f.state.parkedSessions.get('saved').activity, 'completed');
});

test('the next queued run is observed even if its conversation remains in the background', async () => {
  const streams = streamFixture();
  const first = '/sessions/old/runs/first/events';
  const second = '/sessions/old/runs/second/events';
  const f = fixture(path => {
    if (path === '/sessions/old/inbox') return { items: [], recent: [{ run: 'first' }, { run: 'second', input: 'Follow-up' }] };
    if (path.includes('/history?')) return { items: [], next_before: 1 };
    assert.fail(`unexpected request: ${path}`);
  }, streams);
  f.run("startDisplayingRun('first', 'Original')");
  await f.run("openSavedSession('saved')");
  streams.emit(first, 1, 'run-finished', { outcome: 'completed' });
  streams.close(first);
  await f.settled();
  assert.deepEqual(streams.requests, [first, second]);
  streams.emit(second, 1, 'assistant-text', { text: 'background answer' });
  await f.settled();
  assert.equal(f.state.session, 'saved');
  assert.equal(f.messages.some(message => message.text === 'background answer'), false);
  await f.run("openSavedSession('old')");
  assert.equal(f.state.run, 'second');
  assert.equal(f.messages.at(-1).text, 'background answer');
  assert.deepEqual(streams.requests, [first, second]);
  assert.equal(f.requests.some(r => r.method === 'POST'), false);
  streams.emit(second, 2, 'run-finished', { outcome: 'completed' });
  streams.close(second);
  await f.settled();
});

test('reopening a run recovers when it was parked during a pending snapshot check', async () => {
  const streams = streamFixture();
  const events = '/sessions/old/runs/first/events';
  const snapshots = [deferred(), deferred()];
  let checks = 0;
  const f = fixture(path => {
    if (path === '/sessions/old/snapshot?run=first') return snapshots[checks++].promise;
    if (path.endsWith('/inbox')) return { items: [] };
    if (path.includes('/history?')) return { items: [], next_before: 1 };
    assert.fail(`unexpected request: ${path}`);
  }, streams);
  f.run("startDisplayingRun('first', 'Original')");
  streams.close(events);
  await f.settled();
  assert.equal(checks, 1);
  await f.run("openSavedSession('saved')");
  assert.equal(f.state.parkedSessions.get('old').activity, 'interrupted');
  await f.run("openSavedSession('old')");
  assert.equal(checks, 2);
  snapshots[0].resolve({ lifecycle: 'finalized', outcome: 'completed' });
  await f.settled();
  assert.equal(f.state.active, true, 'the obsolete request must not change the reopened view');
  snapshots[1].resolve({ lifecycle: 'finalized', outcome: 'completed' });
  await f.settled();
  assert.equal(f.state.active, false);
  assert.equal(f.state.lastOutcome, 'completed');
  assert.deepEqual(streams.requests, [events]);
});

for (const resume of ['tab becomes visible', 'conversation is reopened']) {
  test(`queued runs missed while hidden are picked up when the ${resume}`, async () => {
    const streams = streamFixture();
    const first = '/sessions/old/runs/first/events';
    const second = '/sessions/old/runs/second/events';
    let admitted = false;
    const f = fixture(path => {
      if (path === '/sessions/old/inbox') {
        return admitted
          ? { items: [], active_run: 'second', recent: [{ run: 'first' }, { run: 'second' }] }
          : { items: [{ id: 'queued' }], recent: [{ run: 'first' }] };
      }
      if (path.includes('/history?')) return { items: [], next_before: 1 };
      assert.fail(`unexpected request: ${path}`);
    }, streams);
    f.run("startDisplayingRun('first', 'Original')");
    await f.run("openSavedSession('saved')");
    f.run('document.hidden = true');
    streams.emit(first, 1, 'run-finished', { outcome: 'completed' });
    streams.close(first);
    await f.settled();
    assert.equal(f.state.inboxFollowers.size, 0);
    assert.deepEqual(streams.requests, [first]);

    admitted = true;
    f.run('document.hidden = false');
    if (resume === 'tab becomes visible') {
      f.run('resumeInboxFollowers()');
      await f.settled();
      assert.equal(f.state.session, 'saved');
      assert.deepEqual(streams.requests, [first, second]);
    }
    await f.run("openSavedSession('old')");
    await f.settled();
    assert.equal(f.state.run, 'second');
    assert.deepEqual(streams.requests, [first, second]);
    streams.emit(second, 1, 'run-finished', { outcome: 'completed' });
    streams.close(second);
    await f.settled();
  });
}

test('parked transcript overflow still delivers exact approvals and terminal events', async () => {
  const streams = streamFixture();
  const events = '/sessions/old/runs/first/events';
  const f = fixture(path => {
    if (path.endsWith('/inbox')) return { items: [] };
    if (path.includes('/history?')) return { items: [], next_before: 1 };
    assert.fail(`unexpected request: ${path}`);
  }, streams);
  f.run("startDisplayingRun('first', 'Original')");
  await f.run("openSavedSession('saved')");
  assert.equal(f.dom.disconnect.disabled, true);
  for (let seq = 1; seq <= 6; seq += 1) {
    streams.emit(events, seq, 'assistant-text', { text: 'a'.repeat(900) });
  }
  streams.emit(events, 7, 'approval-required', { approval: 'expired', call: 'call-expired' });
  streams.emit(events, 8, 'tool-finished', { call: 'call-expired', outcome: { status: 'Denied', effect: 'NotStarted' } });
  streams.emit(events, 9, 'approval-required', { approval: 'pending', call: 'call-pending', args_preview: '{"file":"notes.md"}' });
  await f.settled();
  assert.equal(f.state.parkedSessions.get('old').activity, 'approval');
  assert.ok(f.state.parkedSessions.get('old').eventChars <= f.run('MAX_PARKED_EVENT_CHARS'));

  await f.run("openSavedSession('old')");
  assert.equal(f.state.approvals.has('expired'), false);
  const approval = f.state.approvals.get('pending');
  assert.equal(approval.call, 'call-pending');
  assert.equal(approval.argumentDetails.children[1].textContent, '{"file":"notes.md"}');
  assert.match(f.notices.at(-1).textContent, /transcript content was omitted/);

  await f.run("openSavedSession('saved')");
  for (let seq = 10; seq <= 15; seq += 1) {
    streams.emit(events, seq, 'assistant-text', { text: 'b'.repeat(900) });
  }
  streams.emit(events, 16, 'run-finished', { outcome: 'completed' });
  streams.close(events);
  await f.settled();
  assert.equal(f.state.parkedSessions.get('old').activity, 'completed');
  assert.equal(f.state.sessionStreams.has('old'), false);
  assert.equal(Boolean(f.dom.disconnect.disabled), false);
  await f.run("openSavedSession('old')");
  assert.equal(f.state.lastOutcome, 'completed');
});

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
  assert.equal(f.state.active, false);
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
