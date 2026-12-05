import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import test from 'node:test';
import vm from 'node:vm';

const source = readFileSync(new URL('../web/app.js', import.meta.url), 'utf8');
const start = source.indexOf('function installWindowsWindowControls(');
const end = source.indexOf('function runningStandalone(', start);

function fixture(query, hasBridge = true) {
  const sent = [];
  const buttons = Object.fromEntries(['minimize', 'toggle-maximize', 'close'].map(action => [action, {
    addEventListener(_, callback) { this.click = callback; },
    setAttribute(name, value) { this[name] = value; },
  }]));
  const bridge = {
    postMessage(value) { sent.push(value); },
    addEventListener(_, callback) { this.receive = callback; },
  };
  const controls = {
    hidden: true, dataset: {},
    querySelector(selector) { return buttons[selector.split('"')[1]]; },
  };
  const classes = new Set();
  const context = vm.createContext({
    params: new URLSearchParams(query), bridge: hasBridge ? bridge : null,
    controls, root: { classList: classes },
  });
  vm.runInContext(source.slice(start, end), context);
  vm.runInContext('installWindowsWindowControls(params, bridge, controls, root)', context);
  return { controls, bridge, buttons, sent, classes };
}

test('Windows desktop shows window actions and follows native maximize/restore state', () => {
  const { controls, bridge, buttons, sent, classes } = fixture('desktop=app&window=windows');
  assert.equal(controls.hidden, false);
  assert.ok(classes.has('windows-desktop'));
  for (const button of Object.values(buttons)) button.click();
  assert.deepEqual(sent, ['nxa-window:state', 'nxa-window:minimize',
    'nxa-window:toggle-maximize', 'nxa-window:close']);
  bridge.receive({ data: 'nxa-window:maximized' });
  assert.equal(controls.dataset.maximized, 'true');
  assert.equal(buttons['toggle-maximize']['aria-label'], 'Restore window');
  bridge.receive({ data: 'unrecognized' });
  assert.equal(controls.dataset.maximized, 'true');
  bridge.receive({ data: 'nxa-window:restored' });
  assert.equal(controls.dataset.maximized, 'false');
});

test('macOS, browser, and a URL without the native bridge leave the controls hidden', () => {
  for (const args of [['desktop=app'], ['window=windows'], ['desktop=app&window=windows', false]]) {
    const { controls, sent, classes } = fixture(...args);
    assert.equal(controls.hidden, true);
    assert.deepEqual(sent, []);
    assert.equal(classes.size, 0);
  }
});
