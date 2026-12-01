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
  append(...children) { this.children.push(...children); }
  replaceChildren(...children) { this.children = children; }
  addEventListener(name, callback) { this.listeners[name] = callback; }
  setAttribute(name, value) { this[name] = value; }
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
    },
  });
  vm.runInContext(`
    const node = ${source.slice(source.indexOf('function node('), source.indexOf('function clip('))}
    ${source.slice(source.indexOf('const SESSION_INDEX_KEY'), source.indexOf('function rememberCurrentSession('))}
    ${source.slice(source.indexOf('function describeModelLabel('), source.indexOf('function updateModelDisplay('))}
    ${source.slice(source.indexOf('function selectedOutcome('), source.indexOf('function outcomeTone('))}
    ${source.slice(source.indexOf('function currentSessionStateLabel('), source.indexOf('function syncCurrentSessionTree('))}
    ${source.slice(source.indexOf('function sessionSwitchLocked('), source.indexOf('function updateProjectTreeState('))}
    ${source.slice(source.indexOf('function savedRestorePending('), source.indexOf('function clearSavedView('))}
    ${source.slice(source.indexOf('const COLLAPSED_PROJECTS_KEY'), source.indexOf('function setFormStatus('))}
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
