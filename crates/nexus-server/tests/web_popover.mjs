// Run with: node --test crates/nexus-server/tests/web_*.mjs
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import vm from 'node:vm';

function fixture() {
  const source = readFileSync(new URL('../web/app.js', import.meta.url), 'utf8');
  const start = source.indexOf('const popoverSupported =');
  const end = source.indexOf('function renderContextMeter(', start);
  assert.ok(start >= 0 && end > start);
  const context = vm.createContext({
    document: {
      documentElement: { classList: { add() {} } },
      querySelector: () => null,
      querySelectorAll: () => [],
      addEventListener() {},
    },
    HTMLElement: { prototype: {} },
    Event,
  });
  vm.runInContext(source.slice(start, end), context);
  return context;
}

function panel(context) {
  const classes = new Set();
  const events = [];
  return {
    classList: {
      add(name) { classes.add(name); },
      remove(name) { classes.delete(name); },
      contains(name) { return classes.has(name); },
    },
    dispatchEvent(event) { events.push(event.newState); },
    classes,
    events,
  };
}

test('popover fallback does not require the native selector', () => {
  const context = fixture();
  assert.equal(vm.runInContext('popoverSupported', context), false);
  const element = panel(context);
  assert.doesNotThrow(() => vm.runInContext('popoverIsOpen', context)(element));
  assert.equal(vm.runInContext('popoverIsOpen', context)(element), false);

  vm.runInContext('openFallbackPopover', context)(element);
  assert.equal(element.classes.has('popover-fallback-open'), true);
  assert.equal(vm.runInContext('popoverIsOpen', context)(element), true);
  assert.deepEqual(element.events, ['open']);

  vm.runInContext('hidePopoverIfOpen', context)(element);
  assert.equal(element.classes.has('popover-fallback-open'), false);
  assert.deepEqual(element.events, ['open', 'closed']);
});
