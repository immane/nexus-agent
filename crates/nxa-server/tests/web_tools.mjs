// Run with: node --test crates/nxa-server/tests/web_tools.mjs
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import vm from 'node:vm';

// Only the DOM operations used by tool cards; no network or provider is needed.
class Element {
  constructor(tag, text = '') {
    this.tagName = tag;
    this.data = text;
    this.children = [];
    this.dataset = {};
    this.listeners = {};
  }
  append(...children) {
    for (const child of children) child.parent = this;
    this.children.push(...children);
  }
  get lastElementChild() { return this.children.at(-1) ?? null; }
  replaceWith(element) {
    element.parent = this.parent;
    this.parent.children[this.parent.children.indexOf(this)] = element;
    this.parent = null;
  }
  replaceChildren(...children) { this.children = children; }
  setAttribute() {}
  addEventListener(name, callback) { this.listeners[name] = callback; }
  set textContent(text) { this.data = text; this.children = []; }
  get textContent() { return this.data + this.children.map((child) => child.textContent).join(''); }
}

function fixture() {
  const source = readFileSync(new URL('../web/app.js', import.meta.url), 'utf8');
  const conversation = new Element('div');
  const dialog = new Element('dialog');
  const dialogFields = new Map();
  dialog.querySelector = (selector) => {
    if (!dialogFields.has(selector)) dialogFields.set(selector, new Element('div'));
    return dialogFields.get(selector);
  };
  dialog.showModal = () => { dialog.open = true; };
  const requests = [];
  const ticks = [];
  const context = vm.createContext({
    AbortController,
    document: {
      createElement: (tag) => new Element(tag),
      createTextNode: (text) => new Element('#text', text),
      querySelector: () => dialog,
    },
    api: (path, { signal }) => new Promise(resolve => requests.push({ path, signal, resolve })),
    setTimeout: (tick) => ticks.push(tick),
    renderMarkdown: (prose, text) => { prose.textContent = `Markdown: ${text}`; },
    dom: { conversation },
    flushText() {},
    markStreamingDone() {},
    setRunStatus() {},
    removeNotice() {},
    updateSessionDisplay() {},
    updateControls() {},
    queueText: (node, text) => { node.data += text; },
    renderHelperStatus() {},
    formatCompactTokens: (value) => String(value),
  });
  vm.runInContext(`
    const MAX_TOOL_CHARS = 64000;
    const HIDDEN_TOOL_NAMES = new Set(['host_read', 'host_list']);
    const state = { tools: new Map(), delegateJobs: new Map(), approvals: new Map(), run: 'run-1', session: 'session-1', lastSeq: null };
    function appendNode(card) {
      closeCommandGroup(dom.conversation.lastElementChild);
      if (state.historyRender) card.dataset.historySequence = String(state.historyRender.sequence);
      card.isConnected = true;
      dom.conversation.append(card);
    }
    ${source.slice(source.indexOf('function node('), source.indexOf('function setRunStatus('))}
    ${source.slice(source.indexOf('function handleEvent('), source.indexOf('/* Markdown */'))}
    ${source.slice(source.indexOf('function toolPresentation('), source.indexOf('/* Approvals */'))}
    ${source.slice(source.indexOf('function showApproval('), source.indexOf('/* Usage */'))}
  `, context);
  return { cards: conversation.children, dialog, requests, ticks, run: (code) => vm.runInContext(code, context) };
}

test('structured approval exposes the complete input as literal text', () => {
  const { cards, run } = fixture();
  const preview = JSON.stringify({ argv: ['/bin/cat'], stdin: { text: 'x'.repeat(16000) + '<b>end</b>' } });
  run(`showApproval({ approval: 'approval', call: 'call', args_preview: ${JSON.stringify(preview)} })`);
  const details = cards[0].children[2];
  assert.equal(details.open, true);
  assert.equal(details.children[0].textContent, 'Command and complete JSON input');
  assert.equal(details.children[1].textContent, preview);
});

test('task and session approvals are explicit alternatives offered only for eligible tools', async () => {
  const { run } = fixture();
  run(`showApproval({ approval: 'once', call: 'first' });
    showApproval({ approval: 'task', call: 'second', run_tool: true });`);
  assert.equal(run(`state.approvals.get('once').approveRun`), null);
  assert.equal(run(`state.approvals.get('once').approveSession`), null);
  assert.equal(run(`state.approvals.get('task').approve.textContent`), 'Approve once');
  assert.equal(run(`state.approvals.get('task').approveRun.textContent`), 'Allow this tool for this task');
  const body = await run(`(async () => {
    let sent;
    globalThis.api = async (_path, options) => { sent = options.body; return { reply: 'accepted' }; };
    state.connected = true;
    state.session = 'session-1';
    await decide(state.approvals.get('task'), true, 'run-tool');
    return JSON.stringify(sent);
  })()`);
  assert.deepEqual(JSON.parse(body), { approval: 'task', call: 'second', scope: 'run-tool' });
  assert.equal(run(`state.approvals.get('task').root.dataset.decision`), 'approved');
  const sessionBody = await run(`(async () => {
    showApproval({ approval: 'session', call: 'third', run_tool: true });
    let sent;
    globalThis.api = async (_path, options) => { sent = options.body; return { reply: 'accepted' }; };
    await decide(state.approvals.get('session'), true, 'session-tool');
    return JSON.stringify(sent);
  })()`);
  assert.deepEqual(JSON.parse(sessionBody), { approval: 'session', call: 'third', scope: 'session-tool' });
  assert.equal(run(`state.approvals.get('session').result.textContent`), 'This tool is allowed for this session.');
});

test('tool denial closes the pending approval even when the tool never starts', () => {
  const { run } = fixture();
  run(`showApproval({ approval: 'approval', call: 'call' });
    finishTool({ call: 'call', outcome: { status: 'Denied', effect: 'NotStarted', content: 'tool registration was revoked' } });`);
  assert.equal(run(`state.approvals.get('approval').root.dataset.decision`), 'denied');
  assert.equal(run(`state.approvals.get('approval').attempted`), true);
  assert.equal(run(`state.approvals.get('approval').result.textContent`), 'tool registration was revoked');
  assert.equal(run(`state.pendingApprovalSeen`), false);
});

test('Windows read-only transcript renders a read result and a pre-dispatch denial from SSE', () => {
  const { cards, run } = fixture();
  run(`
    state.projects = { mode: 'windows-read-only' };
    handleEvent({ seq: 1, kind: 'tool-started', detail: { call: 'read', tool: 'host_read', args_preview: 'host_read {"path":"a"}' } });
    handleEvent({ seq: 2, kind: 'tool-finished', detail: { call: 'read', outcome: { status: 'Succeeded', content: 'nxa-web-smoke-ok\\r\\n' } } });
    const denied = { call: 'unstarted', outcome: { status: 'Denied', effect: 'NotStarted', content: 'unknown tool' } };
    handleEvent({ seq: 3, kind: 'tool-finished', detail: denied });
    handleEvent({ seq: 4, kind: 'tool-finished', detail: denied });
  `);
  assert.equal(cards.length, 2);
  assert.match(cards[0].textContent, /host_readaCompleted/);
  assert.equal(cards[0].open, false);
  assert.equal(run("state.tools.get('read').outputSection.hidden"), false);
  assert.equal(run("state.tools.get('read').outputText.data"), 'nxa-web-smoke-ok\r\n');
  assert.match(cards[1].textContent, /Tool not runDeniedunknown tool/);
  assert.equal(cards[1].open, true);
  assert.equal(run('state.approvals.size'), 0);
});

test('Unix read cards and unstarted denials keep their existing presentation', () => {
  const { cards, run } = fixture();
  run(`
    state.projects = { mode: 'strict' };
    startTool({ call: 'read', tool: 'host_read' });
    finishTool({ call: 'read', outcome: { status: 'Succeeded', content: 'read bytes' } });
    finishTool({ call: 'unstarted', outcome: { status: 'Denied', effect: 'NotStarted', content: 'unknown tool' } });
  `);
  assert.equal(cards.length, 0);
});

test('exec starts compact, shows safely quoted argv and keeps complete output', () => {
  const { cards, run } = fixture();
  run(`startTool({ call: 'exec', tool: 'host_exec', args_preview: JSON.stringify({ argv: ['echo', "it's a test"] }) });`);
  assert.match(cards[0].textContent, /echo 'it'\\''s a test'/);
  assert.equal(cards[0].dataset.kind, 'exec');
  assert.equal(cards[0].open, false);
  assert.equal(cards[0].children[0].children[0].textContent, 'RUN');
  run(`updateToolOutput({ call: 'exec', preview: 'first chunk' });`);
  assert.match(cards[0].textContent, /first chunk/);
  run(`finishTool({ call: 'exec', outcome: { status: 'Succeeded', content: 'final output' } });`);
  assert.equal(cards[0].open, false);
  assert.equal(cards[0].dataset.state, 'ok');
  assert.match(cards[0].textContent, /final output/);
  assert.doesNotMatch(cards[0].textContent, /first chunk/);
});

test('exec output strips split terminal sequences and renders final output as literal text', () => {
  const { run } = fixture();
  run(`startTool({ call: 'exec', tool: 'host_exec' });`);
  const preview = (text) => run(`updateToolOutput({ call: 'exec', preview: ${JSON.stringify(text)} });`);
  const output = () => run(`state.tools.get('exec').outputText.data`);
  preview('...\x1b');
  preview('[41;');
  preview('37mF\x1b[0m\t14 / 14\n\x1b]8;;https://example.test\x1b');
  preview('\\<script>literal</script>\x1b]8;;\x07\x1b[2J');
  assert.equal(output(), '...F\t14 / 14\n<script>literal</script>');

  preview('\x1b]unfinished');
  const final = '\x1b[41;37mF\x1b[0m\nThere was 1 failure:\n\x1b[31\nActual assertion';
  run(`finishTool({ call: 'exec', outcome: { status: 'Failed', content: ${JSON.stringify(final)} } });`);
  assert.equal(output(), 'F\nThere was 1 failure:\n\nActual assertion');
});

test('long commands keep their entire summary in standalone and grouped RUN cards', () => {
  const { cards, run } = fixture();
  const script = `echo ${'a'.repeat(900)}\necho end`;
  const argv = ['bash', '-lc', script];
  run(`startTool({ call: 'first', tool: 'host_exec', args_preview: JSON.stringify(${JSON.stringify({ argv })}) });`);
  const firstSummary = cards[0].children[0];
  assert.equal(firstSummary.children[0].textContent, 'RUN');
  assert.equal(firstSummary.children[1].textContent, `bash -lc '${script}'`);

  const secondScript = script.replace('end', 'second');
  const nextArgs = { argv: ['bash', '-lc', secondScript] };
  run(`startTool({ call: 'second', tool: 'host_exec', args_preview: JSON.stringify(${JSON.stringify(nextArgs)}) });`);
  const groupSummary = cards[0].children[0];
  assert.equal(groupSummary.children[0].textContent, 'RUN');
  assert.equal(groupSummary.children[1].textContent, `bash -lc '${secondScript}'`);
});

test('command output filtering does not alter non-command tool results', () => {
  const { run } = fixture();
  const content = '\x1b[31mliteral file content';
  run(`startTool({ call: 'other', tool: 'host_write' });`);
  run(`finishTool({ call: 'other', outcome: { status: 'Succeeded', content: ${JSON.stringify(content)} } });`);
  assert.equal(run(`state.tools.get('other').outputText.data`), content);
});

test('write and patch start compact and render literal content and a proposed diff', () => {
  const { cards, run } = fixture();
  run(`startTool({ call: 'write', tool: 'host_write', args_preview: JSON.stringify({ path: 'src/main.rs', content: '<script>unsafe()</script>\\nsecond line' }) });`);
  assert.equal(cards[0].dataset.kind, 'write');
  assert.equal(cards[0].open, false);
  assert.equal(cards[0].children[0].children[0].textContent, 'WRITE');
  assert.match(cards[0].textContent, /src\/main.rs/);
  const content = cards[0].children[1].children[0].children[1];
  assert.equal(content.children.length, 2);
  assert.equal(content.children[0].textContent, '<script>unsafe()</script>');
  run(`startTool({ call: 'patch', tool: 'host_patch', args_preview: JSON.stringify({ path: 'test.txt', old_text: 'before', new_text: 'after' }) });`);
  const sections = cards[1].children[1].children;
  const diff = sections[0].children[1];
  assert.equal(cards[1].open, false);
  assert.equal(cards[1].children[0].children[0].textContent, 'EDIT');
  assert.equal(diff.className, 'tool-diff');
  assert.equal(diff.children[0].className, 'tool-diff-line removed');
  assert.equal(diff.children[0].textContent, '- before');
  assert.equal(diff.children[1].className, 'tool-diff-line added');
  assert.equal(diff.children[1].textContent, '+ after');
});

test('diff preserves context, handles insertion/deletion and bounds large previews', () => {
  const { run } = fixture();
  assert.equal(run(`toolPatchDiff('same\\nbefore\\nend', 'same\\nafter\\nend').rows.map(row => row.text).join('\\n')`),
    '  same\n- before\n+ after\n  end');
  assert.equal(run(`toolPatchDiff('', 'new').rows[0].text`), '+ new');
  assert.equal(run(`toolPatchDiff('old', '').rows[0].text`), '- old');
  assert.equal(run(`toolPatchDiff('same', 'same').unchanged`), true);
  assert.equal(run(`toolPatchDiff('x'.repeat(64001), 'new').truncated`), true);
  assert.equal(run(`toolPatchDiff('old', '<script>unsafe()</script>').rows[1].text`), '+ <script>unsafe()</script>');
  assert.equal(run(`toolPresentation('host_write', undefined).kind`), 'write');
  assert.equal(run(`toolPresentation('host_patch', undefined).kind`), 'patch');
});

test('only successful edits with a visible diff open automatically', () => {
  const { cards, run } = fixture();
  run(`startTool({ call: 'ok', tool: 'host_patch', args_preview: '{"path":"file","old_text":"old","new_text":"new"}' });
    finishTool({ call: 'ok', outcome: { status: 'Succeeded' } });
    startTool({ call: 'failed', tool: 'host_patch' });
    startTool({ call: 'lost', tool: 'host_patch' });
    startTool({ call: 'missing', tool: 'host_patch' });
    finishTool({ call: 'missing', outcome: { status: 'Succeeded' } });
    startTool({ call: 'unchanged', tool: 'host_patch', args_preview: '{"path":"file","old_text":"same","new_text":"same"}' });
    finishTool({ call: 'unchanged', outcome: { status: 'Succeeded' } });`);
  assert.equal(cards[0].open, true);
  cards[1].open = true;
  run(`finishTool({ call: 'failed', outcome: { status: 'Failed' } }); markUnfinishedTools();`);
  assert.equal(cards[1].open, false);
  assert.equal(cards[2].open, false);
  assert.equal(cards[3].open, false);
  assert.equal(cards[4].open, false);
});

test('withheld write previews explain the limit and show the result instead', () => {
  const { cards, run } = fixture();
  run(`startTool({ call: 'large', tool: 'host_write' });`);
  assert.equal(cards[0].children[0].children[0].textContent, 'WRITE');
  const target = cards[0].children[0].children[1];
  assert.equal(target.textContent, 'Preview unavailable');
  assert.equal(target.dataset.unavailable, 'true');
  assert.match(cards[0].textContent, /did not provide an argument preview/);
  run(`finishTool({ call: 'large', outcome: { status: 'Succeeded', content: 'wrote 505 bytes' } });`);
  assert.equal(target.textContent, 'wrote 505 bytes');
  assert.equal(target.dataset.unavailable, undefined);
  assert.equal(target.title, 'wrote 505 bytes');
});

test('withheld exec previews never show stdout as the command', () => {
  const { cards, run } = fixture();
  run(`startTool({ call: 'exec', tool: 'host_exec' });`);
  run(`finishTool({ call: 'exec', outcome: { status: 'Succeeded', content: 'some stdout' } });`);
  assert.equal(cards[0].children[0].children[1].textContent, 'Command preview unavailable');
  assert.doesNotMatch(cards[0].children[0].textContent, /some stdout/);
});

test('unavailable exec arguments retain raw previews without guessing a command', () => {
  const { cards, run } = fixture();
  run(`startTool({ call: 'broken', tool: 'host_exec', args_preview: '{"argv":[' });`);
  assert.equal(cards[0].dataset.kind, 'exec');
  assert.match(cards[0].textContent, /Command preview unavailable/);
  assert.match(cards[0].textContent, /Raw arguments · host_exec/);
  assert.match(cards[0].textContent, /\{"argv":\[/);
  run(`startTool({ call: 'custom', tool: 'custom_tool', args_preview: '{"value":42}' });`);
  assert.equal(cards[1].dataset.kind, 'generic');
});

test('runtime tool-name-prefixed previews produce exec and file summaries', () => {
  const { cards, run } = fixture();
  run(`startTool({ call: 'exec', tool: 'host_exec', args_preview: 'host_exec {"argv":["cat","Cargo.toml"]}' });`);
  assert.match(cards[0].children[0].textContent, /RUNcat Cargo.toml/);
  run(`startTool({ call: 'write', tool: 'host_write', args_preview: 'host_write {"path":"new.txt","content":"hello"}' });`);
  assert.equal(cards[1].dataset.kind, 'write');
  assert.match(cards[1].textContent, /new.txt/);
  run(`startTool({ call: 'mismatch', tool: 'host_exec', args_preview: 'other_tool {"argv":["false"]}' });`);
  assert.match(cards[2].textContent, /Command preview unavailable/);
});

test('host search summarizes the literal query and scope without guessing missing previews', () => {
  const { cards, run } = fixture();
  run(`startTool({ call: 'search', tool: 'host_search', args_preview:
    'host_search ' + JSON.stringify({ query: '<script>\\nneedle', path: 'src/tests' }) });`);
  const [label, target] = cards[0].children[0].children;
  assert.equal(label.textContent, 'SEARCH');
  assert.equal(target.textContent, '"<script>\\nneedle" in src/tests');
  assert.equal(cards[0].open, false);
  assert.equal(run(`toolPresentation('host_search', '{"path":".","query":"needle"}').target`),
    '"needle" in project root');
  run(`startTool({ call: 'missing', tool: 'host_search', args_preview: '{"query":' });`);
  assert.equal(cards[1].children[0].children[1].textContent, 'Search preview unavailable');
});

test('command outcomes never change the user’s disclosure choice', () => {
  const { cards, run } = fixture();
  run(`startTool({ call: 'manual', tool: 'host_exec', args_preview: '{}' });`);
  cards[0].open = true;
  run(`finishTool({ call: 'manual', outcome: { status: 'Succeeded' } });`);
  assert.equal(cards[0].open, true);
  run(`state.run = 'run-2'; startTool({ call: 'failed', tool: 'host_exec', args_preview: '{}' });
    finishTool({ call: 'failed', outcome: { status: 'Failed' } });`);
  assert.equal(cards[1].open, false);
  assert.match(cards[1].children[0].textContent, /Failed/);
});

test('adjacent commands share one collapsed row and summarize running and unsuccessful calls', () => {
  const { cards, run } = fixture();
  run(`startTool({ call: 'first', tool: 'host_exec' }); finishTool({ call: 'first', outcome: { status: 'Failed' } });
    startTool({ call: 'second', tool: 'host_exec', args_preview: '{"argv":["echo","second"]}' });`);
  assert.equal(cards.length, 1);
  const [group] = cards;
  const [summary, body] = group.children;
  assert.equal(group.className, 'command-group');
  assert.equal(group.open, false);
  assert.equal(group.dataset.state, 'running');
  assert.equal(summary.children[0].textContent, 'RUN');
  assert.equal(summary.children[1].textContent, 'echo second');
  assert.equal(summary.children[1].hidden, false);
  assert.equal(summary.children[2].textContent, 'Running · 1 not completed');
  assert.equal(body.children[0].open, false);
  group.open = true;
  run(`finishTool({ call: 'second', outcome: { status: 'Succeeded' } });`);
  assert.equal(summary.children[1].hidden, false, 'keep the preview between commands');
  run(`startTool({ call: 'third', tool: 'host_exec', args_preview: '{"argv":["echo","third"]}' });`);
  assert.equal(summary.children[1].textContent, 'echo third');
  run(`markUnfinishedTools(); markUnfinishedTools();`);
  assert.equal(group.open, true);
  assert.equal(group.dataset.state, 'error');
  assert.equal(summary.children[0].textContent, 'RUN 3 commands');
  assert.equal(summary.children[1].hidden, true);
  assert.equal(summary.children[2].textContent, '2 not completed');
  assert.match(body.children[2].children[0].textContent, /No final result received/);
  assert.equal(body.children[2].open, false);
  run(`appendNode(node('p', '', 'A progress update')); startTool({ call: 'fourth', tool: 'host_exec' });`);
  assert.equal(cards.length, 3);
  assert.equal(cards[2].dataset.kind, 'exec');
});

test('saved command groups preserve history anchors without crossing runs', () => {
  const { cards, run } = fixture();
  run(`state.historyRender = { target: dom.conversation, run: 'saved-1', sequence: 15 };
    startTool({ call: 'first', tool: 'host_exec' });
    state.historyRender.sequence = 17;
    startTool({ call: 'second', tool: 'host_exec' });
    state.historyRender.run = 'saved-2';
    state.historyRender.sequence = 21;
    startTool({ call: 'third', tool: 'host_exec' });`);
  assert.equal(cards.length, 2);
  assert.equal(cards[0].dataset.historySequence, '15');
  assert.equal(cards[0].dataset.historySequenceEnd, '17');
  assert.equal(cards[1].dataset.historySequence, '21');
});

test('a non-command row ends the command sequence before the run ends', () => {
  const { cards, run } = fixture();
  run(`for (const call of ['first', 'second']) {
      startTool({ call, tool: 'host_exec' });
      finishTool({ call, outcome: { status: 'Succeeded' } });
    }
    startTool({ call: 'write', tool: 'host_write' });`);
  assert.equal(cards[0].children[0].children[0].textContent, 'RUN 2 commands');
  assert.equal(cards[1].dataset.kind, 'write');
});

test('helper tools show the delegated task and record the running job', () => {
  const { cards, run } = fixture();
  run(`startTool({ call: 'start', tool: 'delegate_start', args_preview: 'delegate_start {"role":"explore","task":"find the parser","delivery":"steer"}' })`);
  assert.equal(cards[0].dataset.kind, 'delegate');
  assert.equal(cards[0].children[0].children[0].textContent, 'HELPER');
  assert.match(cards[0].children[0].textContent, /Explore · find the parser/);
  assert.match(cards[0].textContent, /Delivery: steer/);
  run(`finishTool({ call: 'start', outcome: { status: 'Succeeded', content: '{"job_id":"job-1","status":"accepted"}' } })`);
  assert.match(cards[0].children[0].textContent, /Started/);
  assert.equal(run(`state.delegateJobs.get('job-1').state`), 'running');
  assert.equal(run(`state.delegateJobs.get('job-1').run`), 'run-1');
});

test('Collect shows helper usage and can inspect a verified proposal as a diff', () => {
  const { cards, dialog, requests, run } = fixture();
  run(`startTool({ call: 'start', tool: 'delegate_start', args_preview: '{"role":"propose","task":"tidy parser"}' });
    finishTool({ call: 'start', outcome: { status: 'Succeeded', content: '{"job_id":"job-1","status":"accepted"}' } });`);
  run(`startTool({ call: 'wait', tool: 'delegate_await', args_preview: 'delegate_await {"job_id":"job-1"}' })`);
  assert.equal(cards[1].children[0].children[0].textContent, 'COLLECT');
  assert.match(cards[1].children[0].textContent, /Propose · tidy parser/);
  run(`finishTool({ call: 'wait', outcome: { status: 'Succeeded', content: JSON.stringify({
    job_id: 'job-1', status: 'completed', input_tokens: 1200, output_tokens: 80,
    proposal: { path: 'src/a.rs', old_text: 'a', new_text: 'b' } }) } })`);
  assert.equal(run(`state.delegateJobs.get('job-1').state`), 'completed');
  assert.match(cards[1].textContent, /Proposed edit · src\/a\.rs/);
  assert.match(cards[1].textContent, /Helper usage 1200 in · 80 out/);
  assert.equal(run(`state.tools.get('wait').outputSection.hidden`), true, 'raw JSON output is replaced');
  const inspect = run(`state.tools.get('wait').resultSlot.children[0].children[0].children[1]`);
  assert.equal(inspect.textContent, 'Inspect');
  inspect.listeners.click();
  assert.equal(dialog.open, true);
  assert.match(dialog.querySelector('#helper-response-markdown').textContent, /- a\+ b/);
  assert.equal(requests.length, 0);
});

test('Helper card and Markdown dialog update from the same job until it settles', async () => {
  const { cards, dialog, requests, ticks, run } = fixture();
  run(`startTool({ call: 'start', tool: 'delegate_start',
      args_preview: '{"role":"explore","task":"read\\\\n the parser…","task_preview":true}' });
    finishTool({ call: 'start', outcome: { status: 'Succeeded', content: '{"job_id":"job-1","status":"accepted"}' } });`);
  const card = cards[0];
  assert.match(card.children[0].textContent, /Explore · read the parser…/);
  assert.match(card.textContent, /Task preview/i);
  assert.equal(requests.length, 0, 'collapsed helpers do not fetch previews');

  card.open = true;
  card.listeners.toggle();
  assert.equal(requests[0].path, '/sessions/session-1/runs/run-1/helpers/job-1');
  const response = run(`state.delegateJobs.get('job-1').response`);
  requests[0].resolve({ status: 'running', text: '**partial**', truncated: false });
  await new Promise(setImmediate);
  assert.equal(response.text.textContent, '**partial**');
  assert.match(card.children[0].textContent, /Running/);

  const expand = run(`state.tools.get('start').resultSlot.children[0].children[0].children[1]`);
  assert.equal(expand.textContent, 'Inspect');
  assert.equal(expand.className, 'helper-inspect');
  expand.listeners.click();
  assert.equal(dialog.open, true);
  const markdown = dialog.querySelector('#helper-response-markdown');
  assert.equal(markdown.textContent, 'Markdown: **partial**');
  card.open = false;
  card.listeners.toggle();
  ticks.shift()();
  await new Promise(setImmediate);
  assert.equal(requests.length, 2, 'the open dialog keeps the same watcher alive');
  requests[1].resolve({ status: 'completed', text: '## Final', truncated: false });
  await new Promise(setImmediate);
  assert.equal(markdown.textContent, 'Markdown: ## Final');
  assert.equal(response.text.textContent, '## Final');
  assert.match(card.children[0].textContent, /Completed/);
  assert.equal(ticks.length, 0);
});

test('Collect inspects the final Markdown and ignores a late helper preview', async () => {
  const { cards, dialog, requests, run } = fixture();
  run(`startTool({ call: 'start', tool: 'delegate_start' });
    finishTool({ call: 'start', outcome: { status: 'Succeeded', content: '{"job_id":"job-1","status":"accepted"}' } });`);
  assert.match(cards[0].children[0].textContent, /Job job-1 · Task preview unavailable/);
  cards[0].open = true;
  cards[0].listeners.toggle();
  run(`startTool({ call: 'wait', tool: 'delegate_await', args_preview: '{"job_id":"job-1"}' });
    finishTool({ call: 'wait', outcome: { status: 'Succeeded',
       content: '{"job_id":"job-1","status":"completed","text":"**final reply**"}' } });`);
  assert.equal(requests[0].signal.aborted, true);
  requests[0].resolve({ status: 'running', text: 'stale reply' });
  await new Promise(setImmediate);
  assert.equal(run(`state.delegateJobs.get('job-1').response.text.textContent`), '**final reply**');
  assert.match(cards[0].children[0].textContent, /Completed/);
  const inspect = run(`state.tools.get('wait').resultSlot.children[0].children[0].children[1]`);
  assert.equal(inspect.textContent, 'Inspect');
  inspect.listeners.click();
  assert.equal(dialog.querySelector('#helper-response-markdown').textContent, 'Markdown: **final reply**');
  assert.equal(requests.length, 1, 'Collect does not start a live watcher');
});

test('Edit Inspect tracks unconfirmed effects and Collect shows known patches without a reply', async () => {
  const { cards, dialog, requests, ticks, run } = fixture();
  run(`startTool({ call: 'start', tool: 'delegate_start', args_preview: '{"role":"edit","task":"Update UI"}' });
    finishTool({ call: 'start', outcome: { status: 'Succeeded', content: '{"job_id":"job-1","status":"accepted"}' } });`);
  assert.match(cards[0].textContent, /Edit · Update UI/);
  const inspect = run(`state.tools.get('start').resultSlot.children[0].children[0].children[1]`);
  inspect.listeners.click();
  const row = {path: '<b>ui</b>.rs', applied_patches: 1, last_outcome: 'unconfirmed'};
  requests[0].resolve({status: 'cancelled', text: '', edits: [row]});
  await new Promise(setImmediate);
  assert.match(dialog.querySelector('#helper-response-edits').textContent, /<b>ui<\/b>.rs · 1 patch applied · unconfirmed/);
  ticks.shift()();
  await new Promise(setImmediate);
  const settled = {...row, last_outcome: 'conflict'};
  requests[1].resolve({status: 'cancelled', text: '', edits: [settled]});
  await new Promise(setImmediate);
  assert.match(dialog.querySelector('#helper-response-edits').textContent, /1 patch applied · conflict/);
  run(`startTool({ call: 'wait', tool: 'delegate_await', args_preview: '{"job_id":"job-1"}' });
    finishTool({ call: 'wait', outcome: {status: 'Succeeded', content: JSON.stringify(
      ${JSON.stringify({ job_id: 'job-1', status: 'failed', text: '', edits: [settled] })}
    )} });`);
  assert.match(cards[1].textContent, /Host-observed file effects.*1 patch applied · conflict/);
  assert.equal(run(`state.tools.get('wait').outputSection.hidden`), true);
});

test('failed or unfinished Helper starts keep the user’s disclosure choice', () => {
  const { cards, run } = fixture();
  run(`for (const call of ['closed', 'opened', 'unfinished']) startTool({ call, tool: 'delegate_start' });`);
  cards[1].open = true;
  cards[1].children[0].listeners.click();
  run(`for (const call of ['closed', 'opened']) finishTool({ call, outcome: { status: 'Failed', content: 'child could not start' } });
    markUnfinishedTools();`);
  assert.deepEqual(cards.map(card => card.open), [false, true, false]);
  assert.ok(cards.every(card => card.dataset.state === 'error'));
});

test('unparseable helper output keeps the raw view', () => {
  const { cards, run } = fixture();
  run(`startTool({ call: 'wait', tool: 'delegate_await', args_preview: 'delegate_await {"job_id":"job-9"}' })`);
  run(`finishTool({ call: 'wait', outcome: { status: 'Failed', content: 'parent run stopped' } })`);
  assert.match(cards[0].textContent, /parent run stopped/);
  assert.equal(cards[0].dataset.state, 'error');
});
