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

function composerKeyFixture() {
  const state = { readOnlyNextTask: false };
  const composerPalette = { hidden: true };
  const composerMenu = { rows: [], selected: 0 };
  const actions = [];
  let canChoose = true;
  const context = vm.createContext({
    state, composerPalette, composerMenu,
    canChooseToolsMode: () => canChoose,
    chooseToolsMode(readOnly) { state.readOnlyNextTask = readOnly; actions.push(readOnly ? 'read-only' : 'auto'); },
    closeComposerMenu() { composerPalette.hidden = true; actions.push('close'); },
    acceptComposerOption(index) { actions.push(`accept ${index}`); },
    dom: { composer: { requestSubmit() { actions.push('submit'); } } },
  });
  vm.runInContext(`let leaveComposerOnTab = false;
    ${source.slice(source.indexOf('function handleComposerKeydown('), source.indexOf("dom.message.addEventListener('keydown', handleComposerKeydown)"))}`, context);
  const press = (key, props = {}) => {
    let prevented = false;
    context.event = { key, ...props, preventDefault() { prevented = true; } };
    vm.runInContext('handleComposerKeydown(event)', context);
    return prevented;
  };
  return { press, actions, composerPalette, composerMenu, disable() { canChoose = false; } };
}

test('plain Tab cycles task mode and Escape or Shift+Tab keeps normal keyboard navigation', () => {
  const f = composerKeyFixture();
  assert.equal(f.press('Tab'), true);
  assert.equal(f.press('Tab', { repeat: true }), true);
  assert.equal(f.press('Tab'), true);
  assert.equal(f.press('Tab', { shiftKey: true }), false);
  assert.equal(f.press('Tab', { ctrlKey: true }), false);
  assert.equal(f.press('Tab', { isComposing: true }), false);
  f.press('Escape');
  assert.equal(f.press('Tab'), false);
  assert.equal(f.press('Tab'), true);
  f.disable();
  assert.equal(f.press('Tab'), false);
  assert.deepEqual(f.actions, ['read-only', 'auto', 'read-only']);
});

test('directory completion has priority over task mode and Escape dismisses it before leaving', () => {
  const f = composerKeyFixture();
  f.composerPalette.hidden = false;
  f.composerMenu.rows = [{ directory: true }];
  assert.equal(f.press('Tab'), true);
  assert.equal(f.press('Tab', { repeat: true }), true);
  assert.equal(f.press('Escape'), true);
  assert.equal(f.press('Tab'), false);
  assert.equal(f.press('Enter'), true);
  assert.deepEqual(f.actions, ['accept 0', 'close', 'submit']);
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

test('images up to 10 MiB are unchanged; larger images are resized to JPEG before upload', async () => {
  const encoded = [];
  const draws = [];
  const context = vm.createContext({
    ApiError: Error,
    Image: class {
      naturalWidth = 6000;
      naturalHeight = 3000;
      async decode() {}
    },
    document: { createElement: () => ({
      getContext: () => ({ fillRect() {}, drawImage: (_, x, y, w, h) => draws.push([x, y, w, h]) }),
      toBlob: (callback, type) => callback({ type, size: 250_000 }),
    }) },
    URL: { createObjectURL: () => 'blob:image', revokeObjectURL() {} },
    FileReader: class {
      readAsDataURL(file) {
        encoded.push(file);
        this.result = `data:${file.type};base64,fixture`;
        this.onload();
      }
    },
  });
  vm.runInContext(source.slice(source.indexOf('const MAX_DRAFT_IMAGE_BYTES'), source.indexOf('function setAttachmentStatus(')), context);
  vm.runInContext(source.slice(source.indexOf('function fitImage('), source.indexOf('function composerToken(')), context);
  const limit = 10 * 1024 * 1024;
  context.file = { name: 'screenshot.png', type: 'image/png', size: limit };
  assert.equal((await vm.runInContext('readDraftImage(file)', context)).mime, 'image/png');
  assert.equal(encoded[0], context.file);
  context.file = { ...context.file, size: limit + 1 };
  assert.equal((await vm.runInContext('readDraftImage(file)', context)).mime, 'image/jpeg');
  assert.equal(encoded[1].size, 250_000);
  assert.deepEqual(draws, [[0, 0, 2048, 1024]]);
});

test('editing a rejected image restores the draft only when explicitly requested', () => {
  const state = {
    session: 'one', assistantItems: new Map(), attachmentDraft: [],
    imageRetry: { text: 'original prompt', files: [{ name: 'notes.txt' }] },
  };
  const message = { value: '', focus() {} };
  let edit;
  let status;
  let card;
  const node = (tag) => ({
    tag,
    children: [],
    dataset: {},
    append(...children) { this.children.push(...children); },
    addEventListener: (_, handler) => { if (tag === 'button') edit = handler; },
  });
  const context = vm.createContext({
    state, dom: { message }, node, usageChip() {}, selectedOutcome() {}, retryLabel() {},
    appendNode(element) { card = element; }, updateControls() {}, clearDraftAttachments() { state.attachmentDraft = []; },
    addDraftAttachments(files) { state.attachmentDraft = files; },
    setAttachmentStatus(text) { status = text; },
  });
  vm.runInContext(source.slice(source.indexOf('function appendRunSummary('), source.indexOf('async function verifyTerminalSnapshot(')), context);
  vm.runInContext(`appendRunSummary({ outcome: 'failed', error: { category: 'InvalidInput', message: 'Image rejected' } }, false)`, context);
  assert.equal(card.children[1].tag, 'details');
  assert.notEqual(card.children[1].open, true);
  assert.deepEqual(card.children[1].children.map(child => child.tag), ['summary', 'pre']);
  assert.equal(message.value, '');
  message.value = 'another draft';
  edit();
  assert.equal(message.value, 'another draft');
  assert.match(status, /Clear your current draft/);
  message.value = '';
  state.session = 'two';
  edit();
  assert.equal(message.value, '');
  state.session = 'one';
  edit();
  assert.equal(message.value, 'original prompt');
  assert.deepEqual(state.attachmentDraft, [{ name: 'notes.txt' }]);
  assert.match(status, /Review the draft/);
});
