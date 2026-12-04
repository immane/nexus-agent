// Run with: node --test crates/nxa-server/tests/web_*.mjs
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import vm from 'node:vm';

test('project settings display reported tool networking without guessing old-server defaults', () => {
  const source = readFileSync(new URL('../web/app.js', import.meta.url), 'utf8');
  const state = { projects: { enabled: true, mode: 'development', projects: [] } };
  const dom = Object.fromEntries(['projectName', 'projectPath', 'addProject', 'chooseProjectFolder', 'projectsNote', 'projectStatus']
    .map(key => [key, {}]));
  dom.projectList = {
    children: [],
    replaceChildren() { this.children = []; },
    append(child) { this.children.push(child); },
  };
  dom.projectForm = { setAttribute() {} };
  const context = vm.createContext({
    state, dom, configModeLabel: () => 'Development tools',
    node: (tag, _class, text) => ({ tag, text }),
  });
  vm.runInContext(source.slice(source.indexOf('function renderProjectsList('), source.indexOf('function renderProviderList(')), context);
  for (const [value, label] of [[undefined, 'not reported'], [true, 'enabled (host reachability)'], [false, 'disabled']]) {
    state.projects.network_access = value;
    vm.runInContext('renderProjectsList()', context);
    assert.ok(dom.projectsNote.textContent.includes(`tool network ${label}`));
  }
  state.connected = true;
  state.projects = { enabled: true, mode: 'windows-read-only', projects: [], network_access: null };
  vm.runInContext('renderProjectsList()', context);
  assert.match(dom.projectsNote.textContent, /Windows read\/list only.*command execution is unavailable/);
  assert.equal(dom.addProject.disabled, true);
  assert.equal(dom.chooseProjectFolder.disabled, true);
  for (const [access, label] of [[true, 'public egress and host loopback'], [false, 'disabled (including loopback)']]) {
    state.projects = { enabled: true, mode: 'windows-beta', projects: [], network_access: access, automatic_creation: true };
    vm.runInContext('renderProjectsList()', context);
    assert.match(dom.projectsNote.textContent, /Windows Beta \(MXC\).*Commands require approval.*hard links/);
    assert.match(dom.projectsNote.textContent, /create new files automatically in the project/);
    assert.ok(dom.projectsNote.textContent.includes(`tool network ${label}`));
    assert.equal(dom.addProject.disabled, true);
    assert.equal(dom.chooseProjectFolder.disabled, true);
  }
  state.projects.automatic_commands = true;
  vm.runInContext('renderProjectsList()', context);
  assert.match(dom.projectsNote.textContent, /PowerShell commands run automatically through MXC/);
  delete state.projects.automatic_creation;
  delete state.projects.automatic_commands;
  vm.runInContext('renderProjectsList()', context);
  assert.match(dom.projectsNote.textContent, /Creating files requires approval/);
  assert.match(dom.projectsNote.textContent, /Commands require approval/);
  state.projects = { enabled: false, mode: 'container', network_access: false };
  vm.runInContext('renderProjectsList()', context);
  assert.ok(dom.projectsNote.textContent.includes('Tool network disabled'));
  state.projects = { enabled: false, mode: 'fakes' };
  vm.runInContext('renderProjectsList()', context);
  assert.deepEqual(dom.projectList.children, []);
  state.projects.desktop_project_picker = true;
  vm.runInContext('renderProjectsList()', context);
  assert.match(dom.projectsNote.textContent, /Local tools are off/);
  assert.deepEqual(dom.projectList.children, [
    { tag: 'a', text: 'Open Project…', href: 'nxa://open-project' },
  ]);
});

test('settings categories select one panel, retain form drafts and reset scrolling', () => {
  const html = readFileSync(new URL('../web/index.html', import.meta.url), 'utf8');
  const source = readFileSync(new URL('../web/app.js', import.meta.url), 'utf8');
  const ids = [...html.matchAll(/data-settings-section="([^"]+)"/g)].map((match) => match[1]);
  assert.ok(ids.includes('plugins-block'));
  assert.equal(new Set(ids).size, ids.length);
  const dom = {
    settingsButtons: ids.map((id) => ({
      dataset: { settingsSection: id },
      attributes: {},
      setAttribute(key, value) { this.attributes[key] = value; },
      removeAttribute(key) { delete this.attributes[key]; },
    })),
    settingsPanels: ids.map((id) => {
      assert.ok(html.includes(`id="${id}"`));
      assert.ok(html.includes(`aria-controls="${id}"`));
      return { id, hidden: id !== 'appearance-panel', draft: 'unsaved form value' };
    }),
    settingsContent: { scrollTop: 200 },
  };
  const context = vm.createContext({ dom });
  vm.runInContext(source.slice(source.indexOf('function selectSettingsSection('), source.indexOf('/* Wiring */')), context);
  for (const id of ids) {
    dom.settingsContent.scrollTop = 200;
    vm.runInContext(`selectSettingsSection(${JSON.stringify(id)})`, context);
    assert.deepEqual(dom.settingsPanels.filter((panel) => !panel.hidden).map((panel) => panel.id), [id]);
    assert.deepEqual(dom.settingsButtons.filter((button) => button.attributes['aria-current'] === 'page')
      .map((button) => button.dataset.settingsSection), [id]);
    assert.equal(dom.settingsContent.scrollTop, 0);
    assert.ok(dom.settingsPanels.every((panel) => panel.draft === 'unsaved form value'));
  }
  vm.runInContext(`selectSettingsSection('unknown')`, context);
  assert.equal(dom.settingsPanels.find((panel) => !panel.hidden).id, ids.at(-1));
});

test('missing plugin settings elements do not abort module wiring', () => {
  const source = readFileSync(new URL('../web/app.js', import.meta.url), 'utf8');
  const context = vm.createContext({ document: { querySelector: () => null } });
  assert.doesNotThrow(() => vm.runInContext(
    source.slice(source.indexOf('const pluginFile ='), source.indexOf('dom.openSettings.addEventListener')),
    context,
  ));
});

test('plugin settings import manifest data and enable only on explicit action', async () => {
  const source = readFileSync(new URL('../web/app.js', import.meta.url), 'utf8');
  const element = (text = '') => ({
    textContent: text, children: [], listeners: {},
    setAttribute(name, value) { this[name] = value; },
    addEventListener(kind, handler) { this.listeners[kind] = handler; },
    append(...children) { this.children.push(...children); },
    replaceChildren() { this.children = []; },
  });
  const parts = Object.fromEntries(['file', 'status', 'items'].map(id => [`#plugin-${id}`, element()]));
  const calls = [];
  let directoryGrant = null;
  const manifest = { id: 'fixture', version: 2, tools: [
    { name: 'one', description: '<b>literal</b>', exec: { argv: ['/bin/cat'], input: 'json-stdin' },
      input_schema: { type: 'object' } },
  ] };
  const context = vm.createContext({
    document: { querySelector: id => parts[id] },
    node: (_, __, text) => element(text),
    api: async (path, { body }) => {
      calls.push({ path, action: body?.action });
      if (body?.action === 'set-read-directory') directoryGrant = body.directory;
      return { read_directory_supported: true,
        items: [{ manifest, enabled: body?.action === 'enable', read_directory: directoryGrant }] };
    },
  });
  vm.runInContext(source.slice(source.indexOf('const pluginFile ='), source.indexOf('dom.openSettings.addEventListener')), context);
  context.file = manifest;
  await vm.runInContext(`loadPlugins(async () => ({ action: 'import', manifest: file }))`, context);
  const [row] = parts['#plugin-items'].children;
  assert.match(row.children[0].textContent, /Disabled/);
  assert.equal(row.children[1].textContent, 'one: <b>literal</b>');
  assert.match(row.children[2].textContent, /json-stdin/);
  assert.match(row.children[3].textContent, /"type": "object"/);
  assert.deepEqual(calls, [{ path: '/plugins', action: 'import' }]);
  const input = row.children.find(child => child['aria-label'] === 'External read-only directory');
  input.value = '/Applications/Google Chrome.app';
  row.children.find(child => child.textContent === 'Save read-only directory').listeners.click();
  assert.equal(directoryGrant, '/Applications/Google Chrome.app');
  await new Promise(resolve => setImmediate(resolve));
  const reviewed = parts['#plugin-items'].children[0];
  assert(reviewed.children.some(child => child.textContent === directoryGrant));
  reviewed.children.find(child => child.textContent === 'Enable').listeners.click();
  assert.deepEqual(calls.at(-1), { path: '/plugins', action: 'enable' });
});

function thinkingFixture(config = {}) {
  const source = readFileSync(new URL('../web/app.js', import.meta.url), 'utf8');
  const html = readFileSync(new URL('../web/index.html', import.meta.url), 'utf8');
  const dom = Object.fromEntries([...source.slice(0, source.indexOf('const state =')).matchAll(/(\w+): document.querySelector\(/g)]
    .map(([, key]) => [key, {
      value: '', dataset: {}, options: [], disabled: false, textContent: '', listeners: {},
      addEventListener(type, listener) { this.listeners[type] = listener; },
      setAttribute(name, value) { this[name] = value; },
      focus() {},
      querySelectorAll() { return []; },
    }]));
  const sections = [...html.matchAll(/data-settings-section="([^"]+)"/g)].map(([, id]) => id);
  dom.settingsPanels = sections.map((id) => ({ id, hidden: id !== 'appearance-panel' }));
  dom.settingsButtons = sections.map((id) => ({
    dataset: { settingsSection: id }, setAttribute() {}, removeAttribute() {},
  }));
  dom.settingsContent = { scrollTop: 0 };
  const state = {
    connected: true, credential: 'test-token', thinkingSaving: false, approvals: new Map(),
    config: {
      providers: [{ id: 'local', display_name: 'Local', adapter: 'direct', protocol: 'chat_completions',
        endpoint: 'http://localhost:11434/v1', credential: { env: 'LOCAL_KEY' }, default_model: 'qwen' }],
      models: [{ id: 'fast', provider: 'local', name: 'qwen' }],
      ...config,
    },
  };
  const requests = [];
  let failure = null;
  let release;
  let wait = null;
  let discard = true;
  const context = vm.createContext({
    dom, state,
    confirm: () => discard,
    fetch: async (path, options) => {
      const body = options.body === undefined ? undefined : JSON.parse(options.body);
      requests.push({ path, ...options, body });
      if (wait) await wait;
      if (failure) return { ok: false, status: failure.status, json: async () => ({ error: failure.message }) };
      const summary = JSON.parse(JSON.stringify(state.config));
      if (options.method === 'DELETE') {
        const id = decodeURIComponent(path.split('/').at(-1));
        const collection = path.startsWith('/config/models/') ? 'models' : 'providers';
        summary[collection] = summary[collection].filter((entry) => entry.id !== id);
      } else if (path === '/config/thinking') {
        if (body.task_reasoning_effort === 'inherit') delete summary.task_reasoning_effort;
        else summary.task_reasoning_effort = body.task_reasoning_effort;
      } else {
        const entries = path === '/config/providers' ? summary.providers : summary.models;
        const entry = { ...body };
        delete entry.api_token;
        if (entry.task_reasoning_effort === 'inherit') delete entry.task_reasoning_effort;
        const original = path.startsWith('/config/models/') ? decodeURIComponent(path.split('/').at(-1)) : entry.id;
        if (entries === summary.models && !entry.name) entry.name = entry.id;
        const index = entries.findIndex((item) => item.id === original);
        if (index < 0) entries.push(entry);
        else entries[index] = entry;
      }
      return { ok: true, json: async () => summary };
    },
    setFormStatus(element, message, status) { element.textContent = message; element.dataset.state = status; },
    optionalCount(element) { return element.value ? Number(element.value) : null; },
    markUnauthorized() { state.connected = false; },
    renderProjectsList() {}, renderSidebarTree() {}, renderProviderList() {}, renderModelList() {},
    updateProjectDisplay() {}, updateModelDisplay() {}, updateSidebarProjectControls() {},
    updateComposerActivity() {}, updateConnectionDetail() {}, populateModels() {}, updateSessionDisplay() {},
  });
  const run = (code) => vm.runInContext(code, context);
  run(source.slice(source.indexOf('class ApiError '), source.indexOf('function markUnauthorized(')));
  run(source.slice(source.indexOf('function updateProjectFormControls('), source.indexOf('function renderProviderList(')));
  run(source.slice(source.indexOf('const PROVIDER_PRESETS ='), source.indexOf('function populateModels(')));
  run(source.slice(source.indexOf('function updateControls('), source.indexOf('function resetRunState(')));
  run(source.slice(source.indexOf('function sessionSwitchLocked('), source.indexOf('function updateProjectTreeState(')));
  run(source.slice(source.indexOf('function selectSettingsSection('), source.indexOf('/* Wiring */')));
  run(source.slice(source.indexOf("dom.newProvider.addEventListener('click'"), source.indexOf('/* Composer palette */')));
  run('resetProviderForm(); resetModelForm(); renderConfigEditors({ hydrateThinking: true }); updateControls();');
  return {
    dom, state, requests, run,
    submit: (form) => dom[form].listeners.submit({ preventDefault() {} }),
    fail(status, message) { failure = { status, message }; },
    pause() { wait = new Promise((resolve) => { release = resolve; }); },
    resume() { release(); },
    allowDiscard(value) { discard = value; },
  };
}

test('provider presets fill an editable draft without writing or overwriting another provider', () => {
  const f = thinkingFixture({ providers: [{ id: 'openai', credential: { stored: 'openai-2' } }] });
  f.dom.newProvider.listeners.click();
  f.run("applyProviderPreset('openai')");
  assert.equal(f.dom.providerId.value, 'openai-3');
  assert.equal(f.dom.providerCredentialName.value, 'openai-3');
  f.dom.providerId.value = 'work-openai';
  f.dom.providerId.listeners.input();
  assert.equal(f.dom.providerCredentialName.value, 'work-openai');
  f.dom.providerCredentialKind.value = 'env';
  f.dom.providerCredentialKind.listeners.change();
  assert.equal(f.dom.providerCredentialName.value, 'OPENAI_API_KEY');
  f.allowDiscard(false);
  f.run("applyProviderPreset('anthropic')");
  assert.equal(f.dom.providerEndpoint.value, 'https://api.openai.com/v1');
  f.allowDiscard(true);
  f.run("applyProviderPreset('anthropic')");
  assert.equal(f.dom.providerProtocol.value, 'anthropic_messages');
  assert.equal(f.requests.length, 0);
});

test('local Ollama preset needs no API key but a changed endpoint is not given a placeholder', async () => {
  const f = thinkingFixture();
  f.run("applyProviderPreset('ollama')");
  f.dom.providerDefaultModel.value = 'qwen';
  f.dom.providerEndpoint.value = 'https://ollama.example.com/v1';
  await f.submit('providerForm');
  assert.equal(f.requests.length, 0);
  assert.match(f.dom.providerStatus.textContent, /Enter an API key/);
  f.dom.providerEndpoint.value = 'http://127.0.0.1:11434/v1';
  await f.submit('providerForm');
  assert.equal(f.requests[0].body.api_token, 'ollama');
  assert.equal(f.dom.providerPresets.hidden, true);
  f.dom.providerAddModel.listeners.click();
  assert.equal(f.dom.modelProvider.value, 'ollama');
  assert.equal(f.dom.modelName.value, 'qwen');
  assert.equal(f.dom.modelId.value, 'qwen');
  assert.equal(f.dom.modelForm.hidden, false);
  assert.equal(f.requests.length, 1);
});

test('thinking controls hydrate omitted defaults without writes or copying inherited settings', () => {
  for (const effort of [undefined, 'low', 'none']) {
    const fixture = thinkingFixture(effort === undefined ? {} : { task_reasoning_effort: effort });
    const { dom, state, requests, run } = fixture;
    const before = JSON.stringify(state.config);
    assert.equal(dom.taskThinking.value, effort ?? 'inherit');
    run("editProvider('local'); editModel('fast');");
    assert.equal(dom.providerTaskThinking.value, 'inherit');
    assert.equal(dom.modelTaskThinking.value, 'inherit');
    assert.equal(JSON.stringify(state.config), before);
    assert.equal(requests.length, 0);
  }
});

test('provider and model editors preserve explicit thinking and reset new forms to inherit', () => {
  const { dom, state, requests, run } = thinkingFixture({ task_reasoning_effort: 'none' });
  for (const effort of ['low', 'none', undefined]) {
    state.config.providers[0].task_reasoning_effort = effort;
    state.config.models[0].task_reasoning_effort = effort;
    run("editProvider('local'); editModel('fast');");
    assert.equal(dom.providerTaskThinking.value, effort ?? 'inherit');
    assert.equal(dom.modelTaskThinking.value, effort ?? 'inherit');
    dom.newProvider.listeners.click();
    dom.newModel.listeners.click();
    assert.equal(dom.providerTaskThinking.value, 'inherit');
    assert.equal(dom.modelTaskThinking.value, 'inherit');
  }
  assert.equal(requests.length, 0);
});

test('global thinking saves low, off and explicit inherit using authenticated API and canonical config', async () => {
  const { dom, state, requests, submit } = thinkingFixture();
  for (const effort of ['low', 'none', 'inherit']) {
    dom.taskThinking.value = effort;
    await submit('thinkingForm');
    const request = requests.at(-1);
    assert.equal(request.path, '/config/thinking');
    assert.equal(request.method, 'POST');
    assert.deepEqual(request.body, { task_reasoning_effort: effort });
    assert.equal(request.headers.Authorization, 'Bearer test-token');
    assert.equal(request.headers['Content-Type'], 'application/json');
    assert.equal(state.config.task_reasoning_effort, effort === 'inherit' ? undefined : effort);
    assert.equal(Object.hasOwn(state.config, 'task_reasoning_effort'), effort !== 'inherit');
    assert.equal(dom.taskThinking.value, effort);
    assert.equal(dom.thinkingStatus.dataset.state, 'ok');
  }
});

test('provider and model thinking overrides save and clear without changing inherited defaults', async () => {
  const { dom, state, requests, submit, run } = thinkingFixture({ task_reasoning_effort: 'low' });
  for (const scope of ['provider', 'model']) {
    const entries = scope === 'provider' ? 'providers' : 'models';
    for (const effort of ['low', 'none', 'inherit']) {
      run(scope === 'provider' ? "editProvider('local')" : "editModel('fast')");
      dom[`${scope}TaskThinking`].value = effort;
      await submit(`${scope}Form`);
      assert.equal(requests.at(-1).path, scope === 'provider' ? '/config/providers' : '/config/models/fast');
      assert.equal(requests.at(-1).body.task_reasoning_effort, effort);
      assert.equal(state.config[entries][0].task_reasoning_effort, effort === 'inherit' ? undefined : effort);
      assert.equal(Object.hasOwn(state.config[entries][0], 'task_reasoning_effort'), effort !== 'inherit');
      assert.equal(state.config.task_reasoning_effort, 'low');
      assert.equal(dom[`${scope}Status`].dataset.state, 'ok');
    }
  }
});

test('models can be renamed with a blank vendor name and deleted after confirmation', async () => {
  const f = thinkingFixture();
  f.run("editModel('fast')");
  assert.equal(f.dom.deleteModel.hidden, false);
  f.dom.modelId.value = 'renamed';
  f.dom.modelName.value = '';
  await f.submit('modelForm');
  assert.equal(f.requests.at(-1).path, '/config/models/fast');
  assert.equal(f.requests.at(-1).body.name, '');
  assert.equal(f.state.config.models.length, 1);
  assert.equal(f.state.config.models[0].name, 'renamed');
  f.allowDiscard(false);
  await f.dom.deleteModel.listeners.click();
  assert.equal(f.requests.length, 1);
  f.allowDiscard(true);
  await f.dom.deleteModel.listeners.click();
  assert.equal(f.requests.at(-1).path, '/config/models/renamed');
  assert.equal(f.requests.at(-1).method, 'DELETE');
  assert.equal(f.state.config.models.length, 0);
  assert.equal(f.dom.deleteModel.hidden, true);
});

test('unrelated provider and model saves preserve the global thinking draft across panel changes', async () => {
  for (const scope of ['provider', 'model']) {
    const { dom, state, requests, submit, run } = thinkingFixture({ task_reasoning_effort: 'low' });
    run("selectSettingsSection('thinking-form')");
    dom.taskThinking.value = 'none';
    run(`selectSettingsSection('${scope}s-block')`);
    run(scope === 'provider' ? "editProvider('local')" : "editModel('fast')");
    await submit(`${scope}Form`);
    run("selectSettingsSection('thinking-form')");
    assert.equal(dom.settingsPanels.find((panel) => !panel.hidden).id, 'thinking-form');
    assert.equal(dom.taskThinking.value, 'none');
    assert.equal(state.config.task_reasoning_effort, 'low');
    assert.equal(requests.length, 1);
    await submit('thinkingForm');
    assert.equal(requests.at(-1).path, '/config/thinking');
    assert.equal(requests.at(-1).body.task_reasoning_effort, 'none');
    assert.equal(state.config.task_reasoning_effort, 'none');
    assert.equal(dom.taskThinking.value, 'none');
  }
});

test('explicit connection hydration replaces a thinking draft with the loaded setting', () => {
  const { dom, state, requests, run } = thinkingFixture({ task_reasoning_effort: 'low' });
  dom.taskThinking.value = 'none';
  run('renderConfigEditors({ hydrateThinking: true })');
  assert.equal(dom.taskThinking.value, 'low');
  dom.taskThinking.value = 'none';
  delete state.config.task_reasoning_effort;
  run('renderConfigEditors({ hydrateThinking: true })');
  assert.equal(dom.taskThinking.value, 'inherit');
  assert.equal(requests.length, 0);
});

test('thinking save disables controls, prevents duplicate saves and does not write until confirmed', async () => {
  const fixture = thinkingFixture();
  const { dom, state, requests, submit } = fixture;
  fixture.pause();
  dom.taskThinking.value = 'none';
  const before = state.config;
  const saving = submit('thinkingForm');
  assert.equal(dom.saveThinking.disabled, true);
  assert.equal(dom.taskThinking.disabled, true);
  assert.equal(dom.thinkingStatus.dataset.state, 'busy');
  assert.equal(state.config, before);
  await submit('thinkingForm');
  assert.equal(requests.length, 1);
  fixture.resume();
  await saving;
  assert.equal(dom.saveThinking.disabled, false);
  assert.equal(dom.taskThinking.disabled, false);
  assert.equal(state.config.task_reasoning_effort, 'none');
});

test('provider API tokens save only with a stored reference and clear after success', async () => {
  const { dom, state, requests, submit, run } = thinkingFixture();
  run("editProvider('local')");
  dom.providerCredentialKind.value = 'stored';
  dom.providerCredentialKind.listeners.change();
  dom.providerCredentialName.value = 'local';
  dom.providerApiToken.value = 'secret-token';
  await submit('providerForm');
  const request = requests.at(-1);
  assert.equal(request.path, '/config/providers');
  assert.equal(request.body.credential.stored, 'local');
  assert.equal(request.body.api_token, 'secret-token');
  assert.equal(dom.providerApiToken.value, '');
  assert.equal(dom.deleteProvider.hidden, false);
  assert.equal(Object.hasOwn(state.config.providers[0], 'api_token'), false);
  assert.equal(dom.providerStatus.dataset.state, 'ok');

  run("editProvider('local')");
  dom.providerCredentialKind.value = 'env';
  dom.providerCredentialKind.listeners.change();
  dom.providerCredentialName.value = 'LOCAL_KEY';
  await submit('providerForm');
  assert.equal(Object.hasOwn(requests.at(-1).body, 'api_token'), false);
  assert.equal(dom.providerTokenField.hidden, true);
});

test('editors separate list, create and edit modes and protect unsaved drafts', () => {
  const f = thinkingFixture();
  assert.equal(f.dom.providerForm.hidden, true);
  assert.equal(f.dom.modelForm.hidden, true);
  f.dom.newProvider.listeners.click();
  assert.equal(f.dom.providerForm.hidden, false);
  assert.equal(f.dom.providerEditorMode.textContent, 'NEW PROVIDER');
  assert.equal(f.dom.saveProvider.textContent, 'Create provider');
  f.dom.providerDisplay.value = 'Draft connection';
  f.dom.providerForm.listeners.input();
  f.allowDiscard(false);
  f.run("editProvider('local')");
  assert.equal(f.dom.providerDisplay.value, 'Draft connection');
  f.dom.cancelProvider.listeners.click();
  assert.equal(f.dom.providerForm.hidden, false);
  f.allowDiscard(true);
  f.dom.cancelProvider.listeners.click();
  assert.equal(f.dom.providerForm.hidden, true);
  assert.equal(f.dom.providerForm.dataset.dirty, 'false');
  f.run("editProvider('local')");
  assert.equal(f.dom.providerEditorMode.textContent, 'EDIT PROVIDER');
  assert.equal(f.dom.providerId.readOnly, true);
  assert.equal(f.dom.saveProvider.textContent, 'Save changes');
  f.dom.newModel.listeners.click();
  assert.equal(f.dom.modelForm.hidden, false);
  assert.equal(f.dom.modelAdvanced.open, false);
  f.dom.modelForm.listeners.change();
  f.allowDiscard(false);
  f.run("editModel('fast')");
  assert.equal(f.dom.modelEditorMode.textContent, 'NEW MODEL');
  f.allowDiscard(true);
  f.run("editModel('fast')");
  assert.equal(f.dom.modelEditorMode.textContent, 'EDIT MODEL');
});

test('new entries cannot silently replace an existing provider or model ID', async () => {
  const f = thinkingFixture();
  f.dom.newProvider.listeners.click();
  f.dom.providerId.value = 'local';
  await f.submit('providerForm');
  assert.match(f.dom.providerStatus.textContent, /already exists/);
  f.dom.newModel.listeners.click();
  f.dom.modelId.value = 'fast';
  await f.submit('modelForm');
  assert.match(f.dom.modelStatus.textContent, /already exists/);
  assert.equal(f.requests.length, 0);
});

test('saving freezes editors, prevents duplicate writes, preserves failures and clears successful drafts', async () => {
  const f = thinkingFixture();
  f.run("editProvider('local')");
  f.dom.providerForm.listeners.input();
  f.pause();
  const pending = f.submit('providerForm');
  assert.equal(f.dom.providerFields.disabled, true);
  assert.equal(f.dom.modelFields.disabled, true);
  assert.equal(f.dom.newProvider.disabled, true);
  assert.equal(f.dom.cancelProvider.disabled, true);
  assert.equal(f.dom.saveThinking.disabled, true);
  assert.equal(f.dom.saveProvider.textContent, 'Saving…');
  await f.submit('providerForm');
  await f.submit('thinkingForm');
  f.dom.newProvider.listeners.click();
  assert.equal(f.dom.providerId.value, 'local');
  assert.equal(f.requests.length, 1);
  f.resume();
  await pending;
  assert.equal(f.dom.providerFields.disabled, false);
  assert.equal(f.dom.providerForm.dataset.dirty, 'false');
  assert.equal(f.dom.saveProvider.textContent, 'Save changes');

  f.run("editModel('fast')");
  f.dom.modelName.value = 'draft-model';
  f.dom.modelForm.listeners.input();
  f.fail(500, 'Cannot save');
  await f.submit('modelForm');
  assert.equal(f.dom.modelFields.disabled, false);
  assert.equal(f.dom.modelName.value, 'draft-model');
  assert.equal(f.dom.modelForm.dataset.dirty, 'true');
  assert.equal(f.dom.modelStatus.dataset.state, 'error');
});

test('referenced providers explain deletion refusal without sending a request', async () => {
  const f = thinkingFixture();
  f.run("editProvider('local')");
  assert.equal(f.dom.deleteProvider.disabled, true);
  assert.equal(f.dom.providerDeleteHint.hidden, false);
  assert.match(f.dom.providerDeleteHint.textContent, /fast/);
  await f.dom.deleteProvider.listeners.click();
  assert.equal(f.requests.length, 0);
  assert.match(f.dom.providerStatus.textContent, /Reassign/);
});

test('provider deletion uses the authenticated DELETE route and updates the list', async () => {
  const { dom, state, requests, run } = thinkingFixture({ models: [] });
  run("editProvider('local')");
  assert.equal(dom.deleteProvider.hidden, false);
  await dom.deleteProvider.listeners.click();
  const request = requests.at(-1);
  assert.equal(request.path, '/config/providers/local');
  assert.equal(request.method, 'DELETE');
  assert.equal(request.headers.Authorization, 'Bearer test-token');
  assert.deepEqual(state.config.providers, []);
  assert.equal(dom.providerStatus.dataset.state, 'ok');
  assert.equal(dom.deleteProvider.hidden, true);
});

test('provider enabled status is loaded and saved without affecting other fields', async () => {
  const { dom, state, requests, submit, run } = thinkingFixture();
  run("editProvider('local')");
  assert.equal(dom.providerEnabled.value, 'true');
  dom.providerEnabled.value = 'false';
  await submit('providerForm');
  assert.equal(requests.at(-1).body.enabled, false);
  assert.equal(state.config.providers[0].enabled, false);
  run("editProvider('local')");
  assert.equal(dom.providerEnabled.value, 'false');
  dom.providerEnabled.value = 'true';
  await submit('providerForm');
  assert.equal(requests.at(-1).body.enabled, true);
  assert.equal(requests.at(-1).body.credential.env, 'LOCAL_KEY');
});

test('failed thinking saves leave config unchanged and preserve drafts; auth errors disconnect', async () => {
  for (const scope of ['thinking', 'provider', 'model']) {
    for (const status of [400, 401]) {
      const fixture = thinkingFixture({ task_reasoning_effort: 'low' });
      const { dom, state, run, submit } = fixture;
      run("editProvider('local'); editModel('fast');");
      const control = scope === 'thinking' ? dom.taskThinking : dom[`${scope}TaskThinking`];
      control.value = 'none';
      const before = state.config;
      const serialized = JSON.stringify(before);
      fixture.fail(status, 'Thinking override rejected');
      await submit(`${scope}Form`);
      assert.equal(state.config, before);
      assert.equal(JSON.stringify(state.config), serialized);
      assert.equal(control.value, 'none');
      assert.equal(dom[`${scope}Status`].textContent, 'Thinking override rejected');
      assert.equal(dom[`${scope}Status`].dataset.state, 'error');
      assert.equal(state.connected, status !== 401);
      assert.equal(state.thinkingSaving, false);
    }
  }
});

test('disconnected thinking settings cannot save', async () => {
  const { dom, state, requests, run, submit } = thinkingFixture();
  state.connected = false;
  run('updateControls()');
  assert.equal(dom.saveThinking.disabled, true);
  assert.equal(dom.taskThinking.disabled, true);
  await submit('thinkingForm');
  assert.equal(requests.length, 0);
});
