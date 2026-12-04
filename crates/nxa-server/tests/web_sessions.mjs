// Run with: node --test crates/nxa-server/tests/web_*.mjs
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import vm from 'node:vm';

class Element {
  constructor(tag, text = '') {
    this.tagName = tag;
    this.data = text;
    this.children = [];
    this.dataset = {};
    this.listeners = {};
    this.disabled = false;
  }
  append(...children) { for (const child of children) this.insertBefore(child, null); }
  insertBefore(child, next) {
    child.remove();
    const index = next ? this.children.indexOf(next) : this.children.length;
    assert.notEqual(index, -1);
    this.children.splice(index, 0, child);
    child.parent = this;
  }
  remove() {
    if (!this.parent) return;
    this.parent.children.splice(this.parent.children.indexOf(this), 1);
    this.parent = null;
  }
  addEventListener(name, callback) { this.listeners[name] = callback; }
  setAttribute(name, value) { this[name] = value; }
  getAttribute(name) { return this[name] ?? null; }
  removeAttribute(name) { delete this[name]; }
  querySelectorAll(selector) {
    const tag = selector.replace(/^\./, '');
    const found = [];
    const visit = (element) => {
      for (const child of element.children) {
        if (child.tagName === tag || child.className === tag) found.push(child);
        visit(child);
      }
    };
    visit(this);
    return found;
  }
  set textContent(text) { this.data = text; this.children = []; }
  get textContent() { return this.data + this.children.map((child) => child.textContent).join(''); }
}

function fixture() {
  const source = readFileSync(new URL('../web/app.js', import.meta.url), 'utf8');
  const storage = new Map();
  const state = {
    connected: true,
    active: false,
    submitting: false,
    connecting: false,
    historyLoading: false,
    runTerminal: false,
    inFlightUnknown: false,
    cancelling: false,
    pendingApprovalSeen: false,
    lastOutcome: null,
    session: null,
    sessionTitle: '',
    sessionProjectId: null,
    selection: { label: 'Demo script' },
    projects: { enabled: true },
    projectChoices: [
      { id: 'proj-a', label: 'Alpha', path: '/alpha' },
      { id: 'proj-b', label: 'Beta', path: '/beta' },
    ],
    projectSelection: null,
    collapsedProjects: new Set(),
    savedSessions: [],
    savedPersistence: true,
    approvals: new Map(),
  };
  const dom = {
    sidebarTree: new Element('div'),
    treeLabel: new Element('span'),
    addProjectSidebar: new Element('button'),
    promptInbox: new Element('div'),
  };
  const context = vm.createContext({
    state,
    dom,
    localStorage: {
      getItem: (key) => storage.has(key) ? storage.get(key) : null,
      setItem: (key, value) => storage.set(key, String(value)),
      removeItem: (key) => storage.delete(key),
    },
    document: {
      createElement: (tag) => new Element(tag),
      createElementNS: (namespaceURI, tag) => Object.assign(new Element(tag), { namespaceURI }),
      createTextNode: (text) => new Element('#text', text),
      getElementById: (id) => dom.sidebarTree.querySelectorAll('div').find(element => element.id === id),
    },
    hidePopoverIfOpen() {}, renderHelperStatus() {},
  });
  vm.runInContext(`
    const node = ${source.slice(source.indexOf('function node('), source.indexOf('function clip('))}
    ${source.slice(source.indexOf('const SESSION_INDEX_KEY'), source.indexOf('function rememberCurrentSession('))}
    ${source.slice(source.indexOf('function describeModelLabel('), source.indexOf('function updateModelDisplay('))}
    ${source.slice(source.indexOf('function selectedOutcome('), source.indexOf('function outcomeTone('))}
    ${source.slice(source.indexOf('function currentSessionStateLabel('), source.indexOf('function updateProjectTreeState('))}
    ${source.slice(source.indexOf('function savedRestorePending('), source.indexOf('function clearSavedView('))}
    ${source.slice(source.indexOf('const COLLAPSED_PROJECTS_KEY'), source.indexOf('function setFormStatus('))}
    ${source.slice(source.indexOf('function renderPromptInbox('), source.indexOf('async function changePromptInbox('))}
  `, context);
  return {
    state,
    dom,
    storage,
    run: () => vm.runInContext('renderSidebarTree()', context),
    evaluate: (code) => vm.runInContext(code, context),
    setIndex: (index) => storage.set('nxa.sessions', JSON.stringify(index)),
  };
}

test('desktop selects the last session on a new WebView origin and serializes changes', async () => {
  const source = readFileSync(new URL('../web/app.js', import.meta.url), 'utf8');
  const writes = [];
  const state = { connected: true, connectGeneration: 1, credential: 'test', savedSessions: [
    { session: 'a' }, { session: 'b' },
  ] };
  let cached = null;
  let finishFirst;
  const context = vm.createContext({
    state, CURRENT_SESSION_KEY: 'test',
    localStorage: {
      getItem: () => cached,
      setItem: (_key, id) => { cached = id; },
      removeItem: () => { cached = null; },
    },
    async api(path, { body } = {}) {
      if (path === '/sessions') return { enabled: true, sessions: state.savedSessions, last_session: 'b' };
      assert.equal(path, '/sessions/desktop-selection');
      writes.push(body.session);
      if (writes.length === 1) await new Promise(resolve => { finishFirst = resolve; });
    },
    renderSidebarTree() {}, trimCompletedSessionViews() {},
  });
  const extract = (start, end) => source.slice(source.indexOf(start), source.indexOf(end));
  vm.runInContext(extract('let desktopSelectionWrite =', '/* Connection */')
    + extract('async function refreshSavedSessions(', 'async function deleteSavedSession('), context);
  const run = (code) => vm.runInContext(code, context);
  const restart = await run('refreshSavedSessions()');
  assert.equal(restart, 'b');
  assert.equal(state.savedDesktopSelection, true);
  assert.equal(run('savedSessionToOpen("b")'), 'b');
  assert.equal(run('savedSessionToOpen("from-another-checkout")'), undefined);
  cached = 'stale';
  assert.equal(run('savedSessionToOpen("b")'), 'b');
  run('rememberCurrentSession("a"); rememberCurrentSession("")');
  await Promise.resolve();
  assert.deepEqual(writes, ['a']);
  finishFirst();
  await run('desktopSelectionWrite');
  assert.deepEqual(writes, ['a', null]);
});

test('project tree renders projects with their sessions nested underneath', () => {
  const { state, dom, run, setIndex } = fixture();
  state.connected = false;
  run();
  assert.match(dom.sidebarTree.textContent, /Connect to load projects/);

  state.connected = true;
  state.savedSessions = [
    { session: 'sess-b', title: 'Second task', messages: 4, active: false },
    { session: 'sess-a', title: 'First task', messages: 9, active: false },
  ];
  state.session = 'sess-a';
  state.sessionProjectId = 'proj-a';
  setIndex({ 'sess-a': { project: 'proj-a' }, 'sess-b': { project: 'proj-b' } });
  run();

  const projects = dom.sidebarTree.querySelectorAll('.tree-project');
  assert.equal(projects.length, 2);
  const [alpha, beta] = projects;
  assert.match(alpha.textContent, /Alpha/);
  assert.match(beta.textContent, /Beta/);
  const [first] = alpha.querySelectorAll('.tree-session');
  assert.match(first.textContent, /First task/);
  assert.equal(first.dataset.state, 'current');
  const [second] = beta.querySelectorAll('.tree-session');
  assert.match(second.textContent, /Second task/);
  assert.equal(second.dataset.state, 'idle');
});

test('selecting saved or parked sessions changes the highlight without reordering rows', () => {
  const { state, dom, evaluate, setIndex } = fixture();
  state.savedSessions = [
    { session: 'sess-a', title: 'Same title', messages: 4, project: 'proj-a' },
    { session: 'sess-b', title: 'Same title', messages: 4, project: 'proj-a' },
    { session: 'sess-c', title: 'Alpha', messages: 2, project: 'proj-a' },
  ];
  setIndex({ 'sess-b': { title: 'Different local title' } });
  state.parkedSessions = new Map();
  evaluate(`function openSavedSession(id) {
    if (state.session === 'sess-live') {
      state.parkedSessions.set('sess-live', {
        fields: { sessionTitle: 'Live task', sessionProjectId: 'proj-a' }, activity: 'active',
      });
    }
    state.parkedSessions.delete(id);
    state.session = id;
    state.sessionTitle = id === 'sess-live' ? 'Live task' : savedSessionMeta(id)?.title || '';
    state.sessionProjectId = 'proj-a';
    renderSidebarTree();
  }`);
  evaluate("openSavedSession('sess-live')");
  const rows = () => dom.sidebarTree.querySelectorAll('.tree-session');
  const expected = ['sess-a', 'sess-b', 'sess-c', 'sess-live'];
  assert.deepEqual(rows().map(row => row.dataset.session), expected);
  for (const id of ['sess-b', 'sess-c', 'sess-a', 'sess-live']) {
    rows().find(row => row.dataset.session === id).children[0].listeners.click();
    assert.deepEqual(rows().map(row => row.dataset.session), expected);
    assert.deepEqual(rows().filter(row => row.dataset.current).map(row => row.dataset.session), [id]);
  }
  rows()[1].children[0].listeners.click();
  assert.match(rows()[1].textContent, /Different local title/);
});

test('projects collapse without losing session entries', () => {
  const { state, dom, run, setIndex } = fixture();
  state.savedSessions = [{ session: 'sess-a', title: 'First task', messages: 9, active: false }];
  setIndex({ 'sess-a': { project: 'proj-a' } });
  state.collapsedProjects.add('project:proj-a');
  run();

  const [toggle] = dom.sidebarTree.querySelectorAll('.tree-project-toggle');
  const [panel] = dom.sidebarTree.querySelectorAll('.tree-sessions');
  assert.equal(toggle['aria-expanded'], 'false');
  assert.equal(panel.hidden, true);
  assert.match(panel.textContent, /First task/);
});

test('a background sidebar refresh leaves existing click targets attached', () => {
  const { state, dom, run, evaluate } = fixture();
  evaluate('function openSavedSession(id) { state.opened = id; }');
  state.savedSessions = [{ session: 'sess-a', title: 'First task', messages: 9, project: 'proj-a' }];
  run();
  const [project] = dom.sidebarTree.querySelectorAll('.tree-project');
  const [toggle] = project.querySelectorAll('.tree-project-toggle');
  const [open] = project.querySelectorAll('.tree-session-open');
  const [menu] = project.querySelectorAll('.tree-project-menu');
  const [remove] = project.querySelectorAll('.tree-session-delete');
  // Fail even if a renderer detaches the same element and then puts it back.
  for (const selector of ['.tree-project', '.tree-sessions', '.tree-session', '.tree-project-row']) {
    const [element] = dom.sidebarTree.querySelectorAll(selector);
    element.remove = () => assert.fail(`detached existing ${selector}`);
  }
  state.parkedSessions = new Map([['sess-a', { activity: 'approval' }]]);
  state.savedSessions.push({ session: 'sess-b', title: 'Second task', messages: 10, project: 'proj-a' });
  state.submitting = true;
  run();
  assert.equal(toggle.disabled, false, 'expanding a project must not wait for submission');
  state.submitting = false;
  run();
  assert.equal(project.querySelectorAll('.tree-project-toggle')[0], toggle);
  assert.equal(project.querySelectorAll('.tree-project-menu')[0], menu);
  assert.equal(project.querySelectorAll('.tree-session-open')[1], open);
  assert.equal(project.querySelectorAll('.tree-session-delete')[1], remove);
  assert.match(open.title, /Awaiting approval/);
  open.listeners.click();
  assert.equal(state.opened, 'sess-a');
});

test('queue refresh preserves actions for waiting prompts and binds them to the right session', () => {
  const { state, dom, evaluate } = fixture();
  evaluate('function changePromptInbox(session, id, resume) { state.action = [session, id, resume]; }');
  state.session = 'sess-a';
  evaluate("renderPromptInbox({ paused: 'Paused', items: [{ id: 'first', input: 'One' }, { id: 'second', input: 'Two' }] })");
  const [, first, second] = dom.promptInbox.children;
  const [resume, remove] = second.children[1].children;
  assert.equal(resume.hidden, true);
  second.remove = () => assert.fail('detached an unchanged prompt');
  evaluate("renderPromptInbox({ paused: 'Paused', items: [{ id: 'second', input: 'Two' }] })");
  assert.equal(first.parent, null);
  assert.equal(dom.promptInbox.children[1], second);
  assert.equal(resume.hidden, false);
  assert.equal(second.children[1].children[1], remove);
  resume.listeners.click();
  assert.deepEqual(Array.from(state.action), ['sess-a', 'second', true]);

  delete second.remove;
  state.session = 'sess-b';
  evaluate("renderPromptInbox({ items: [{ id: 'second', input: 'Different conversation' }] })");
  assert.equal(second.parent, null);
  dom.promptInbox.children[1].children[1].children[1].listeners.click();
  assert.deepEqual(Array.from(state.action), ['sess-b', 'second', false]);
});

test('sessions without a project stay in an unassigned group', () => {
  const { state, dom, run } = fixture();
  state.savedSessions = [{ session: 'sess-c', title: 'Loose task', messages: 2, active: false }];
  run();

  const projects = dom.sidebarTree.querySelectorAll('.tree-project');
  assert.equal(projects.length, 3);
  assert.match(projects[2].textContent, /No project/);
  assert.match(projects[2].textContent, /Loose task/);
});

test('disabled history keeps the current session visible and explains the setting', () => {
  const { state, dom, run } = fixture();
  state.savedPersistence = false;
  state.session = 'sess-live';
  state.sessionTitle = 'Live task';
  state.sessionProjectId = 'proj-a';
  run();

  assert.match(dom.sidebarTree.textContent, /Live task/);
  assert.match(dom.sidebarTree.textContent, /--session-store/);
});

test('live work keeps session navigation available and prevents deleting only the busy session', () => {
  const { state, dom, run, evaluate, setIndex } = fixture();
  state.savedSessions = [{ session: 'sess-a', title: 'Task', messages: 2, active: false }];
  setIndex({ 'sess-a': { project: 'proj-a' } });
  run();
  const [item] = dom.sidebarTree.querySelectorAll('.tree-session');
  assert.equal(item.children[0].disabled, false);
  assert.equal(item.children[1].disabled, false);
  state.parkedSessions = new Map([['sess-a', { activity: 'approval' }]]);
  state.active = true;
  const source = readFileSync(new URL('../web/app.js', import.meta.url), 'utf8');
  const start = source.lastIndexOf('  const savedBusy = sessionSwitchLocked()');
  const end = source.indexOf('  for (const record of state.approvals.values())');
  evaluate(source.slice(start, end));
  assert.equal(Boolean(item.children[0].disabled), false);
  assert.equal(item.children[1].disabled, true);
  run();
  const [waiting] = dom.sidebarTree.querySelectorAll('.tree-session');
  assert.equal(waiting.dataset.state, 'approval');
  assert.match(waiting.children[0].title, /Awaiting approval/);
});

test('a running session shows its spinner in the delete action slot', () => {
  const { state, dom, run, setIndex } = fixture();
  state.savedSessions = [
    { session: 'sess-a', title: 'Running task', messages: 2, active: true },
    { session: 'sess-b', title: 'Idle task', messages: 1, active: false },
  ];
  setIndex({ 'sess-a': { project: 'proj-a' }, 'sess-b': { project: 'proj-a' } });
  state.session = 'sess-a';
  state.active = true;
  run();
  const rows = () => dom.sidebarTree.querySelectorAll('.tree-session');
  const running = rows().find(row => row.dataset.session === 'sess-a');
  const idle = rows().find(row => row.dataset.session === 'sess-b');
  assert.equal(running.dataset.state, 'active');
  assert.equal(running.querySelectorAll('.tree-session-activity').length, 1);
  assert.equal(running.querySelectorAll('.tree-session-delete').length, 0);
  assert.equal(idle.querySelectorAll('.tree-session-delete').length, 1);

  state.active = false;
  run();
  const settled = rows().find(row => row.dataset.session === 'sess-a');
  assert.equal(settled.querySelectorAll('.tree-session-activity').length, 0);
  assert.equal(settled.querySelectorAll('.tree-session-delete').length, 1);
});

test('the current session swaps its action when a run starts or ends without a sidebar refresh', () => {
  const { state, dom, run, evaluate } = fixture();
  state.savedSessions = [{ session: 'sess-a', title: 'Task', project: 'proj-a' }];
  state.session = 'sess-a';
  state.sessionProjectId = 'proj-a';
  run();

  const [row] = dom.sidebarTree.querySelectorAll('.tree-session');
  const [open, remove] = row.children;
  assert.equal(remove.className, 'tree-session-delete');

  state.active = true;
  evaluate('syncCurrentSessionTree()');
  const [activity] = row.querySelectorAll('.tree-session-activity');
  assert.ok(activity, 'the spinner appears immediately');
  assert.equal(row.children[1], activity);
  assert.equal(row.querySelectorAll('.tree-session-delete').length, 0);
  evaluate('syncCurrentSessionTree()');
  assert.equal(row.children[1], activity, 'unchanged activity stays attached');

  state.active = false;
  state.historyLoading = true;
  evaluate('syncCurrentSessionTree()');
  assert.equal(row.querySelectorAll('.tree-session-activity').length, 0);
  assert.equal(row.children[1].className, 'tree-session-delete');
  assert.equal(row.children[1].disabled, true, 'the restored delete button respects locks');
  assert.equal(row.children[0], open);
});

test('the project menu stays available during runs while removal waits', () => {
  const { state, dom, run, setIndex } = fixture();
  state.savedSessions = [{ session: 'sess-a', title: 'Task', messages: 2, active: false }];
  setIndex({ 'sess-a': { project: 'proj-a' } });
  run();
  const [project] = dom.sidebarTree.querySelectorAll('.tree-project');
  const [menu] = project.querySelectorAll('.tree-project-menu');
  const remove = menu.removeAction;
  assert.equal(Boolean(menu.disabled), false);
  assert.equal(Boolean(remove.disabled), false);

  state.active = true;
  run();
  assert.equal(Boolean(menu.disabled), false, 'the menu opens while a run is active');
  assert.equal(Boolean(remove.disabled), true);
  assert.match(remove.title, /Wait for active work/);

  state.active = false;
  run();
  assert.equal(Boolean(remove.disabled), false);
  assert.equal(remove.title, '');
});

test('without projects the sidebar lists sessions directly under a sessions label', () => {
  const { state, dom, run } = fixture();
  state.projects = { enabled: false };
  state.savedSessions = [{ session: 'sess-c', title: 'Loose task', messages: 2, active: false }];
  run();

  assert.equal(dom.treeLabel.textContent, 'Sessions');
  assert.equal(dom.sidebarTree.querySelectorAll('.tree-project').length, 0);
  const [item] = dom.sidebarTree.querySelectorAll('.tree-session');
  assert.match(item.textContent, /Loose task/);
});

test('session titles drop Markdown markers but keep identifier punctuation', () => {
  const { evaluate } = fixture();
  assert.equal(evaluate("plainTitle('Summarize this project and **run** a tool')"), 'Summarize this project and run a tool');
  assert.equal(evaluate("plainTitle('## Fix `parse_args` in [main](src/main.rs)')"), 'Fix parse_args in main');
  assert.equal(evaluate("plainTitle('rename *.rs files and my_var')"), 'rename *.rs files and my_var');
});
