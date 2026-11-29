// Run with: node --test crates/nexus-server/tests/web_tools.mjs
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
  append(...children) { this.children.push(...children); }
  replaceChildren(...children) { this.children = children; }
  setAttribute() {}
  addEventListener(name, callback) { this.listeners[name] = callback; }
  set textContent(text) { this.data = text; this.children = []; }
  get textContent() { return this.data + this.children.map((child) => child.textContent).join(''); }
}

function fixture() {
  const source = readFileSync(new URL('../web/app.js', import.meta.url), 'utf8');
  const cards = [];
  const context = vm.createContext({
    document: {
      createElement: (tag) => new Element(tag),
      createTextNode: (text) => new Element('#text', text),
    },
    cards,
    flushText() {},
    markStreamingDone() {},
    setRunStatus() {},
    appendNode: (card) => cards.push(card),
    queueText: (node, text) => { node.data += text; },
    renderHelperStatus() {},
    formatCompactTokens: (value) => String(value),
  });
  vm.runInContext(`
    const MAX_TOOL_CHARS = 64000;
    const HIDDEN_TOOL_NAMES = new Set(['host_read', 'host_list']);
    const state = { tools: new Map(), delegateJobs: new Map(), run: 'run-1' };
    ${source.slice(source.indexOf('function node('), source.indexOf('function setRunStatus('))}
    ${source.slice(source.indexOf('function toolPresentation('), source.indexOf('/* Approvals */'))}
  `, context);
  return { cards, run: (code) => vm.runInContext(code, context) };
}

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

test('manual expansion survives success; failures and missing results stay visible', () => {
  const { cards, run } = fixture();
  run(`startTool({ call: 'manual', tool: 'host_exec', args_preview: '{}' });`);
  cards[0].children[0].listeners.click();
  cards[0].open = true;
  run(`finishTool({ call: 'manual', outcome: { status: 'Succeeded' } });`);
  assert.equal(cards[0].open, true);
  run(`startTool({ call: 'failed', tool: 'host_exec', args_preview: '{}' });`);
  cards[1].open = false;
  cards[1].children[0].listeners.click();
  run(`finishTool({ call: 'failed', outcome: { status: 'TimedOut' } });`);
  assert.equal(cards[1].open, true);
  assert.equal(cards[1].dataset.state, 'busy');
  run(`startTool({ call: 'lost', tool: 'host_exec', args_preview: '{}' }); markUnfinishedTools();`);
  assert.equal(cards[2].dataset.state, 'error');
  assert.equal(cards[2].open, true);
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

test('collecting a helper result shows its text, usage, and verified proposal', () => {
  const { cards, run } = fixture();
  run(`state.delegateJobs.set('job-1', { role: 'propose', task: 'tidy parser', state: 'running' })`);
  run(`startTool({ call: 'wait', tool: 'delegate_await', args_preview: 'delegate_await {"job_id":"job-1"}' })`);
  assert.equal(cards[0].children[0].children[0].textContent, 'COLLECT');
  assert.match(cards[0].children[0].textContent, /Propose · tidy parser/);
  run(`finishTool({ call: 'wait', outcome: { status: 'Succeeded', content: JSON.stringify({
    job_id: 'job-1', status: 'completed', input_tokens: 1200, output_tokens: 80,
    proposal: { path: 'src/a.rs', old_text: 'a', new_text: 'b' } }) } })`);
  assert.equal(run(`state.delegateJobs.get('job-1').state`), 'completed');
  assert.match(cards[0].textContent, /Proposed edit · src\/a\.rs/);
  assert.match(cards[0].textContent, /Helper usage 1200 in · 80 out/);
  assert.equal(run(`state.tools.get('wait').outputSection.hidden`), true, 'raw JSON output is replaced');
});

test('unparseable helper output keeps the raw view', () => {
  const { cards, run } = fixture();
  run(`startTool({ call: 'wait', tool: 'delegate_await', args_preview: 'delegate_await {"job_id":"job-9"}' })`);
  run(`finishTool({ call: 'wait', outcome: { status: 'Failed', content: 'parent run stopped' } })`);
  assert.match(cards[0].textContent, /parent run stopped/);
  assert.equal(cards[0].dataset.state, 'error');
});
