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

test('clipboard detection falls back to file items without intercepting plain text', () => {
  const context = vm.createContext({});
  vm.runInContext(source.slice(source.indexOf('function pastedFiles('), source.indexOf('async function readDraftAttachments(')), context);
  assert.equal(vm.runInContext(`pastedFiles({ files: [], items: [{ kind: 'string' }] }).length`, context), 0);
  assert.equal(vm.runInContext(`pastedFiles({ files: [], items: [{ kind: 'file', getAsFile: () => ({ name: 'notes.txt' }) }] })[0].name`, context), 'notes.txt');
});

test('the composer recognizes PNG and JPEG without using model metadata', () => {
  const context = vm.createContext({});
  vm.runInContext(source.slice(source.indexOf('function imageMime('), source.indexOf('function setAttachmentStatus(')), context);
  assert.equal(vm.runInContext(`imageMime({ name: 'Clipboard', type: 'image/png' })`, context), 'image/png');
  assert.equal(vm.runInContext(`imageMime({ name: 'photo.JPG', type: '' })`, context), 'image/jpeg');
  assert.equal(vm.runInContext(`imageMime({ name: 'drawing.svg', type: 'image/svg+xml' })`, context), '');
});

test('attachment reads preserve UTF-8 and reject binary data without sending it', async () => {
  const context = vm.createContext({ TextDecoder, Uint8Array, ApiError: Error });
  vm.runInContext(source.slice(source.indexOf('async function readDraftAttachments('), source.indexOf('function composerToken(')), context);
  const file = (bytes) => `[{ name: 'notes.txt', arrayBuffer: async () => new Uint8Array([${bytes}]).buffer }]`;
  const result = await vm.runInContext(`readDraftAttachments(${file([233, 155, 170, 10, 9])})`, context);
  assert.equal(result[0].text, '雪\n\t');
  assert.equal(result[0].name, 'notes.txt');
  await assert.rejects(vm.runInContext(`readDraftAttachments(${file([0, 65])})`, context));
  await assert.rejects(vm.runInContext(`readDraftAttachments(${file([255, 216])})`, context));
});
