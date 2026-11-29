import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import vm from 'node:vm';

const source = readFileSync(new URL('../web/app.js', import.meta.url), 'utf8');
const parser = source.slice(source.indexOf('function composerToken('), source.indexOf('function closeComposerMenu('));
const context = vm.createContext({});
vm.runInContext(parser, context);
const token = (text, start = text.length, end = start) => JSON.parse(vm.runInContext(
  `JSON.stringify(composerToken(${JSON.stringify(text)}, ${start}, ${end}))`, context,
));

test('slash commands only match the command at the head of the draft', () => {
  assert.deepEqual(token(' /mod'), { kind: '/', start: 1, end: 5, query: 'mod' });
  assert.equal(token('read /tmp'), null);
  assert.equal(token('/btw why?'), null);
  assert.equal(token('/model', 3, 6), null);
  assert.equal(token('/model rest', 6), null);
});

test('project references match at a word boundary without capturing email addresses', () => {
  const text = '查看 @src/ma';
  assert.deepEqual(token(text), { kind: '@', start: 3, end: text.length, directory: 'src', query: 'ma' });
  assert.equal(token('person@example.test'), null);
  assert.equal(token('@src/main.rs', 5), null);
  assert.equal(token('@src/main.rs next'), null);
});
