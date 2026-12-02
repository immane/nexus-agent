// Run with: node --test crates/nxa-server/tests/web_*.mjs
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';

const css = readFileSync(new URL('../web/app.css', import.meta.url), 'utf8');
const html = readFileSync(new URL('../web/index.html', import.meta.url), 'utf8');
const rules = [...css.replace(/\/\*[\s\S]*?\*\//g, '').matchAll(/([^{}]+)\{([^{}]*)\}/g)]
  .map(([, selectors, body]) => ({ selectors: selectors.trim(), body }));
const rule = (selector) => rules.filter((entry) => entry.selectors === selector).at(-1)?.body ?? '';

test('disabled sidebar actions stay hidden without removing their layout space', () => {
  for (const action of ['.section-add', '.tree-project-add', '.tree-project-menu', '.tree-session-delete']) {
    const disabled = rules.find(({ selectors }) => selectors.split(',').some(selector => selector.trim() === `${action}:disabled`));
    assert.match(disabled?.body ?? '', /visibility:\s*hidden\s*;/, action);
    assert.doesNotMatch(disabled.body, /display:\s*none\s*;/, action);
  }
});

test('a running session spinner shares the delete action geometry', () => {
  assert.match(rule('.tree-session-activity'), /width:\s*24px\s*;/);
  assert.match(rule('.tree-session-activity'), /height:\s*24px\s*;/);
  assert.match(rule('.tree-session-activity'), /margin-right:\s*4px\s*;/);
  assert.match(rule('.tree-session-delete'), /width:\s*24px\s*;/);
  assert.match(rule('.tree-session-delete'), /margin-right:\s*4px\s*;/);
  assert.doesNotMatch(css, /data-state="active"\]\s*\.tree-session-open::after/);
});

test('compact dialogs size to their content instead of the settings frame', () => {
  for (const selector of ['.project-edit-dialog', 'dialog.side-question']) {
    assert.match(rule(selector), /height:\s*fit-content\s*;/, selector);
  }
});

test('Web dialogs share a compact heading with a decorative icon', () => {
  const dialogs = [...html.matchAll(/<dialog\b[^>]*>([\s\S]*?)<\/dialog>/g)];
  assert.ok(dialogs.length >= 4);
  for (const [, content] of dialogs) {
    assert.match(content, /^\s*<header class="dialog-heading">\s*<(?:svg|span) class="dialog-icon\b[^>]*aria-hidden="true"[^>]*>[\s\S]*?<h2\b/);
  }
  const app = readFileSync(new URL('../web/app.js', import.meta.url), 'utf8');
  const projectEdit = app.slice(app.indexOf('function editProjectName('), app.indexOf('async function removeSidebarProject('));
  assert.match(projectEdit, /node\('header', 'dialog-heading'\)/);
  assert.match(projectEdit, /projectActionIcon\('edit'\)/);
  assert.match(rule('.dialog-heading'), /min-height:\s*40px\s*;/);
  assert.match(rule('.dialog-heading h2'), /font-size:\s*14px\s*;/);
  const settingsLayout = rules.filter(({ selectors }) => selectors === '.settings-layout')
    .map(({ body }) => body).join('\n');
  assert.match(settingsLayout, /flex:\s*1\s*;/);
  assert.doesNotMatch(settingsLayout, /height:\s*calc/);
});

test('collapsed command summaries stay on one line and only open summaries wrap', () => {
  assert.match(rule('.tool-target'), /white-space:\s*nowrap\s*;/);
  assert.match(rule('.tool-target'), /text-overflow:\s*ellipsis\s*;/);
  const wrapping = rules.filter(({ selectors, body }) =>
    selectors.includes('.tool-target') && /white-space:\s*pre-wrap\s*;/.test(body));
  assert.equal(wrapping.length, 1);
  assert.ok(wrapping[0].selectors.split(',').every((selector) => selector.includes('[open]')));
});

test('only dropdown controls render without a border', () => {
  assert.match(rule('select'), /border-color:\s*transparent\s*;/);
  assert.doesNotMatch(css, /border-color:\s*transparent\s*!important/);
});

test('dropdown focus uses a fill cue instead of a thick frame', () => {
  assert.match(rule('select:focus'), /outline:\s*none\s*;/);
  assert.match(rule('select:focus'), /box-shadow:\s*none\s*;/);
  assert.match(rule('select:focus'), /background-color:\s*var\(--accent-soft\)\s*;/);
});

test('keyboard focus uses local cues instead of an outer ring', () => {
  assert.match(rule(':focus-visible'), /outline-offset:\s*-2px\s*;/);
  const regions = rule('#main:focus-visible,\n#image-lightbox:focus-visible');
  assert.match(regions, /outline:\s*none\s*;/);
  const scroll = rules.find(({ selectors }) => selectors.includes('.sidebar-scroll, .reasoning-body, pre, .md-table-wrap'));
  assert.match(scroll?.body ?? '', /outline-color:\s*var\(--focus-fallback,\s*transparent\)\s*;/);
  assert.match(scroll.body, /box-shadow:\s*inset 2px 0 var\(--accent\)\s*;/);
  const rows = rules.find(({ selectors }) => selectors.includes('.tree-project-toggle, .tree-session-open, .project-action'));
  assert.match(rows?.body ?? '', /background-color:\s*color-mix\(in srgb, var\(--accent-soft\) 45%, var\(--bg\)\)\s*;/);
  assert.match(rows.body, /box-shadow:\s*inset 3px 0 var\(--accent\)\s*;/);
});

test('framed controls keep their normal border', () => {
  assert.match(rule('button,\nselect,\ninput'), /border:\s*1px solid var\(--line\)\s*;/);
  assert.match(rule('.composer'), /border:\s*1px solid var\(--line\)\s*;/);
});

test('composer only highlights its frame when the message field has focus', () => {
  const composerFocus = rules.filter(({ selectors }) => selectors.startsWith('.composer:has(textarea:focus)'));
  assert.ok(composerFocus.some(({ body }) => /border-color:\s*var\(--accent\)\s*;/.test(body)));
  assert.equal(rule('.composer:focus-within'), '');
  assert.match(rule('.composer textarea:focus-visible'), /outline:\s*none\s*;/);
});

test('appearance options mark the visible label separately from selection', () => {
  for (const selector of [
    '.segmented input:focus-visible + span',
    '.theme-card:has(input:focus-visible) .theme-card-name',
    '.background-tile-apply:focus-visible .background-tile-name',
  ]) {
    assert.match(rule(selector), /text-decoration:\s*underline 2px\s*;/, selector);
  }
  assert.match(css, /@media \(forced-colors: active\) \{[\s\S]*?--focus-fallback:\s*Highlight\s*;/);
});

test('run status uses spare footer space regardless of text length', () => {
  const status = rule('.composer-context > #run-status');
  assert.match(status, /flex:\s*1 1 0px\s*;/);
  assert.match(status, /min-width:\s*0\s*;/);
  assert.match(status, /white-space:\s*nowrap\s*;/);
  assert.match(status, /text-overflow:\s*ellipsis\s*;/);
});

test('conversation results do not blur the backdrop', () => {
  for (const { selectors, body } of rules) {
    if (/\.(?:tool-card|helper-card|approval-card|notice|run-card)\b/.test(selectors)) {
      assert.doesNotMatch(body, /backdrop-filter\s*:/);
    }
  }
});

test('focusing a visually hidden setting cannot scroll the settings dialog out of its frame', () => {
  // `overflow: hidden` boxes remain scrollable by focus; `clip` does not.
  const dialog = rules.filter((entry) => entry.selectors === 'dialog').map((entry) => entry.body).join('\n');
  assert.match(dialog, /overflow:\s*clip\s*;/);
  assert.doesNotMatch(dialog, /overflow:\s*(auto|scroll)\s*;/);
  // Hidden radios are positioned inside their own option, so focus scrolls
  // at most the settings panel that contains them.
  const all = (selector) => rules.filter((entry) => entry.selectors === selector).map((entry) => entry.body).join('\n');
  for (const selector of ['.segmented label', '.settings-content', 'dialog .theme-card']) {
    assert.match(all(selector), /position:\s*relative\s*;/, selector);
  }
});
