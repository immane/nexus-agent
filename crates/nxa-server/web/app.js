const MAX_ASSISTANT_CHARS = 200_000;
const MAX_TOOL_CHARS = 64_000;
const MAX_TITLE_CHARS = 56;
const MAX_STREAM_RETRIES = 2;
const MAX_SSE_FRAME_CHARS = 4 * 1024 * 1024;
const TOKEN_PATTERN = /^[a-f\d]{64}$/i;

const dom = {
  root: document.documentElement,
  theme: document.querySelector('#theme'),
  settings: document.querySelector('#settings'),
  openSettings: document.querySelector('#open-settings'),
  closeSettings: document.querySelector('#close-settings'),
  settingsButtons: [...document.querySelectorAll('[data-settings-section]')],
  settingsPanels: [...document.querySelectorAll('.settings-panel')],
  settingsContent: document.querySelector('.settings-content'),
  serverVersion: document.querySelector('#server-version'),
  installApp: document.querySelector('#install-app'),
  installNote: document.querySelector('#install-note'),
  connectionForm: document.querySelector('#connection-form'),
  token: document.querySelector('#token'),
  connect: document.querySelector('#connect'),
  disconnect: document.querySelector('#disconnect'),
  connectionStatus: document.querySelector('#connection-status'),
  desktopReconnect: document.querySelector('#desktop-reconnect'),
  welcomeDesktopSignIn: document.querySelector('#welcome-desktop-sign-in'),
  connectionDetail: document.querySelector('#connection-detail'),
  thinkingForm: document.querySelector('#thinking-form'),
  taskThinking: document.querySelector('#task-thinking'),
  saveThinking: document.querySelector('#save-thinking'),
  thinkingStatus: document.querySelector('#thinking-status'),
  project: document.querySelector('#project'),
  composerProject: document.querySelector('.composer-project'),
  projectLabel: document.querySelector('#project-label'),
  projectBadge: document.querySelector('#project-badge'),
  sidebarTree: document.querySelector('#sidebar-tree'),
  sidebar: document.querySelector('#sidebar'),
  sidebarBackdrop: document.querySelector('#sidebar-backdrop'),
  toggleSidebar: document.querySelector('#toggle-sidebar'),
  sidebarResizer: document.querySelector('#sidebar-resizer'),
  addProjectSidebar: document.querySelector('#add-project-sidebar'),
  projectsNote: document.querySelector('#projects-note'),
  previewProjectImport: document.querySelector('#preview-project-import'),
  projectList: document.querySelector('#project-list'),
  projectForm: document.querySelector('#project-form'),
  projectName: document.querySelector('#project-name'),
  projectPath: document.querySelector('#project-path'),
  chooseProjectFolder: document.querySelector('#choose-project-folder'),
  addProject: document.querySelector('#add-project'),
  projectStatus: document.querySelector('#project-status'),
  providerList: document.querySelector('#provider-list'),
  providerForm: document.querySelector('#provider-form'),
  providerFields: document.querySelector('#provider-fields'),
  providerPresets: document.querySelector('#provider-presets'),
  providerPresetHint: document.querySelector('#provider-preset-hint'),
  providerAddModel: document.querySelector('#provider-add-model'),
  providerEditorTitle: document.querySelector('#provider-editor-title'),
  providerEditorMode: document.querySelector('#provider-editor-mode'),
  providerAdvanced: document.querySelector('#provider-advanced'),
  cancelProvider: document.querySelector('#cancel-provider'),
  providerCredentialLabel: document.querySelector('#provider-credential-label'),
  providerCredentialHint: document.querySelector('#provider-credential-hint'),
  providerId: document.querySelector('#provider-id'),
  providerDisplay: document.querySelector('#provider-display'),
  providerAdapter: document.querySelector('#provider-adapter'),
  providerProtocol: document.querySelector('#provider-protocol'),
  providerEndpoint: document.querySelector('#provider-endpoint'),
  providerEnabled: document.querySelector('#provider-enabled'),
  providerCredentialKind: document.querySelector('#provider-credential-kind'),
  providerCredentialName: document.querySelector('#provider-credential-name'),
  providerTokenField: document.querySelector('#provider-token-field'),
  providerApiToken: document.querySelector('#provider-api-token'),
  providerDefaultModel: document.querySelector('#provider-default-model'),
  providerContextWindow: document.querySelector('#provider-context-window'),
  providerTaskThinking: document.querySelector('#provider-task-thinking'),
  saveProvider: document.querySelector('#save-provider'),
  newProvider: document.querySelector('#new-provider'),
  deleteProvider: document.querySelector('#delete-provider'),
  providerDeleteHint: document.querySelector('#provider-delete-hint'),
  providerStatus: document.querySelector('#provider-status'),
  modelList: document.querySelector('#model-list'),
  modelForm: document.querySelector('#model-form'),
  deleteModel: document.querySelector('#delete-model'),
  modelFields: document.querySelector('#model-fields'),
  modelEditorTitle: document.querySelector('#model-editor-title'),
  modelEditorMode: document.querySelector('#model-editor-mode'),
  modelAdvanced: document.querySelector('#model-advanced'),
  cancelModel: document.querySelector('#cancel-model'),
  modelProviderGuide: document.querySelector('#model-provider-guide'),
  modelAddProvider: document.querySelector('#model-add-provider'),
  modelId: document.querySelector('#model-id'),
  modelProvider: document.querySelector('#model-provider'),
  modelName: document.querySelector('#model-name'),
  modelContextWindow: document.querySelector('#model-context-window'),
  modelMaxOutput: document.querySelector('#model-max-output'),
  modelTaskThinking: document.querySelector('#model-task-thinking'),
  saveModel: document.querySelector('#save-model'),
  newModel: document.querySelector('#new-model'),
  modelStatus: document.querySelector('#model-status'),
  model: document.querySelector('#model'),
  modelLabel: document.querySelector('#model-label'),
  message: document.querySelector('#message'),
  composer: document.querySelector('#composer'),
  promptInbox: document.querySelector('#prompt-inbox'),
  steerRun: document.querySelector('#steer-run'),
  attachFile: document.querySelector('#attach-file'),
  attachmentPicker: document.querySelector('#attachment-picker'),
  attachmentDraft: document.querySelector('#attachment-draft'),
  attachmentStatus: document.querySelector('#attachment-status'),
  attachmentTooltip: document.querySelector('#attachment-tooltip'),
  skillsDialog: document.querySelector('#skills-dialog'),
  skillsStatus: document.querySelector('#skills-status'),
  skillsList: document.querySelector('#skills-list'),
  skillPreview: document.querySelector('#skill-preview'),
  skillPreviewTitle: document.querySelector('#skill-preview-title'),
  skillPreviewText: document.querySelector('#skill-preview-text'),
  skillDraft: document.querySelector('#skill-draft'),
  skillDraftName: document.querySelector('#skill-draft-name'),
  removeSkill: document.querySelector('#remove-skill'),
  useSkill: document.querySelector('#use-skill'),
  sideQuestion: document.querySelector('#side-question'),
  sideQuestionAnswer: document.querySelector('#side-question-answer'),
  sideQuestionUsage: document.querySelector('#side-question-usage'),
  sideQuestionText: document.querySelector('#side-question-text'),
  sideQuestionLoading: document.querySelector('#side-question-loading'),
  sideQuestionClose: document.querySelector('#side-question-close'),
  sideQuestionCopy: document.querySelector('#side-question-copy'),
  imageLightbox: document.querySelector('#image-lightbox'),
  imageLightboxImage: document.querySelector('#image-lightbox-image'),
  composerActivity: document.querySelector('#composer-activity'),
  send: document.querySelector('#send'),
  cancel: document.querySelector('#cancel-run'),
  jumpLatest: document.querySelector('#jump-latest'),
  runStatus: document.querySelector('#run-status'),
  toolsMode: document.querySelector('#tools-mode'),
  toolsModeMenu: document.querySelector('#tools-mode-menu'),
  toolsModeAuto: document.querySelector('#tools-mode-auto'),
  toolsModeReadOnly: document.querySelector('#tools-mode-read-only'),
  toolsModeAnnouncement: document.querySelector('#tools-mode-announcement'),
  composerModeHint: document.querySelector('#composer-mode-hint'),
  toolsModeHelper: document.querySelector('#tools-mode-helper'),
  allowHelperEdits: document.querySelector('#allow-helper-edits'),
  appBackdrop: document.querySelector('#app-backdrop'),
  backgroundPreview: document.querySelector('#background-preview'),
  backgroundFile: document.querySelector('#background-file'),
  backgroundChoose: document.querySelector('#background-choose'),
  backgroundRemove: document.querySelector('#background-remove'),
  backgroundDim: document.querySelector('#background-dim'),
  backgroundDimValue: document.querySelector('#background-dim-value'),
  backgroundBlur: document.querySelector('#background-blur'),
  backgroundBlurValue: document.querySelector('#background-blur-value'),
  backgroundPalette: document.querySelector('#background-palette'),
  backgroundPaletteStatus: document.querySelector('#background-palette-status'),
  backgroundPaletteModes: document.querySelector('#background-palette-modes'),
  backgroundPaletteSwatches: document.querySelector('#background-palette-swatches'),
  backgroundHistory: document.querySelector('#background-history'),
  backgroundHistoryList: document.querySelector('#background-history-list'),
  backgroundStatus: document.querySelector('#background-status'),
  backgroundHistoryCount: document.querySelector('#background-history-count'),
  interfaceSettings: document.querySelector('#interface-settings'),
  interfaceReset: document.querySelector('#interface-reset'),
  contentSize: document.querySelector('#content-size'),
  contentSizeValue: document.querySelector('#content-size-value'),
  helperStatus: document.querySelector('#helper-status'),
  contextMeter: document.querySelector('#context-meter'),
  contextRing: document.querySelector('#context-ring'),
  contextPercent: document.querySelector('#context-percent'),
  contextPanel: document.querySelector('#context-panel'),
  contextPanelPercent: document.querySelector('#context-panel-percent'),
  contextPanelTotal: document.querySelector('#context-panel-total'),
  contextBarFill: document.querySelector('#context-bar-fill'),
  contextBarTrigger: document.querySelector('#context-bar-trigger'),
  contextRows: document.querySelector('#context-rows'),
  modelTrigger: document.querySelector('#model-trigger'),
  modelTriggerName: document.querySelector('#model-trigger-name'),
  modelTriggerEffort: document.querySelector('#model-trigger-effort'),
  modelMenu: document.querySelector('#model-menu'),
  menuMain: document.querySelector('#menu-main'),
  menuModels: document.querySelector('#menu-models'),
  menuEfforts: document.querySelector('#menu-efforts'),
  menuModel: document.querySelector('#menu-model'),
  menuModelValue: document.querySelector('#menu-model-value'),
  menuModelOptions: document.querySelector('#menu-model-options'),
  menuEffort: document.querySelector('#menu-effort'),
  menuEffortValue: document.querySelector('#menu-effort-value'),
  menuEffortOptions: document.querySelector('#menu-effort-options'),
  menuEffortHelp: document.querySelector('#menu-effort-help'),
  teamworkSwitch: document.querySelector('#teamwork-switch'),
  teamworkInfo: document.querySelector('#teamwork-info'),
  teamworkHelp: document.querySelector('#teamwork-help'),
  main: document.querySelector('#main'),
  welcome: document.querySelector('#welcome'),
  welcomeContext: document.querySelector('#welcome-context'),
  welcomeConnect: document.querySelector('#welcome-connect'),
  treeLabel: document.querySelector('#tree-label'),
  conversation: document.querySelector('#conversation'),
  conversationTitle: document.querySelector('#conversation-title'),
  newSession: document.querySelector('#new-session'),
  newSessionMobile: document.querySelector('#new-session-mobile'),
};

const state = {
  connected: false,
  connecting: false,
  credential: '',
  config: null,
  thinkingSaving: false,
  configSaving: false,
  choices: [],
  selection: null,
  projects: null,
  projectChoices: [],
  projectSelection: null,
  projectPicking: false,
  projectSaving: false,
  sessionProjectId: null,
  collapsedProjects: new Set(),
  savedSessions: [],
  savedPersistence: false,
  savedDesktopSelection: false,
  historyLoading: false,
  savedView: null,
  savedRestore: null,
  session: null,
  sessionProvider: null,
  sessionModel: null,
  sessionTitle: '',
  run: null,
  active: false,
  submitting: false,
  cancelling: false,
  cancelRequested: false,
  inFlightUnknown: false,
  inbox: null,
  askingAside: false,
  runTerminal: false,
  streaming: false,
  sessionStreams: new Map(),
  parkedSessions: new Map(),
  inboxFollowers: new Map(),
  sessionViewGeneration: 0,
  lastSeq: null,
  assistantItems: new Map(),
  reasoningItems: new Map(),
  tools: new Map(),
  approvals: new Map(),
  pendingApprovalSeen: false,
  noticeKeys: new Set(),
  notices: new Map(),
  lastOutcome: null,
  lastUsage: null,
  // Latest task-request estimate for the current session (not provider usage).
  context: null,
  // Background helper jobs started by the current run, keyed by job ID.
  delegateJobs: new Map(),
  // Browser preference for new bindings; the session keeps what it was bound with.
  teamwork: true,
  sessionDelegation: null,
  sessionDelegationActive: null,
  sessionWritableHelpers: false,
  allowHelperEditsNextTask: false,
  pinned: true,
  connectGeneration: 0,
  healthWatching: false,
  healthTimer: 0,
  healthFailures: 0,
  healthChecking: false,
  serverDown: false,
};

const pendingText = new Map();
let textFrame = 0;

/* Appearance */

const themes = new Set([
  'system',
  'graphite', 'midnight', 'forest', 'ocean', 'amethyst', 'ink', 'fjord', 'twilight', 'mocha', 'ember', 'dusk',
  'paper', 'sand', 'blossom', 'lavender', 'mint', 'sky', 'latte', 'peach', 'solar',
]);

function applyTheme(value) {
  const selected = themes.has(value) ? value : 'system';
  if (selected === 'system') delete dom.root.dataset.theme;
  else dom.root.dataset.theme = selected;
  for (const input of dom.theme.querySelectorAll('input[name="theme"]')) {
    input.checked = input.value === selected;
  }
}

try {
  applyTheme(localStorage.getItem('nxa.theme'));
} catch {
  applyTheme('system');
}

dom.theme.addEventListener('change', (event) => {
  const input = event.target;
  if (input.name !== 'theme' || !input.checked || !themes.has(input.value)) return;
  applyTheme(input.value);
  try {
    localStorage.setItem('nxa.theme', input.value);
  } catch {
    // Appearance remains usable when browser storage is unavailable.
  }
});

/* Installation */

let deferredInstallPrompt = null;
const desktopMode = new URLSearchParams(location.search).get('desktop');

function installWindowsWindowControls(params, bridge, controls, root) {
  if (params.get('desktop') !== 'app' || params.get('window') !== 'windows'
      || !bridge || !controls) return;
  const toggle = controls.querySelector('[data-window-action="toggle-maximize"]');
  if (!toggle) return;
  const actions = ['minimize', 'toggle-maximize', 'close'];
  for (const action of actions) {
    controls.querySelector(`[data-window-action="${action}"]`)?.addEventListener('click', () => {
      bridge.postMessage(`nxa-window:${action}`);
    });
  }
  bridge.addEventListener('message', ({ data }) => {
    if (data !== 'nxa-window:maximized' && data !== 'nxa-window:restored') return;
    const maximized = data === 'nxa-window:maximized';
    controls.dataset.maximized = String(maximized);
    const label = maximized ? 'Restore window' : 'Maximize';
    toggle.title = label;
    toggle.setAttribute('aria-label', label);
  });
  root.classList.add('windows-desktop');
  controls.hidden = false;
  bridge.postMessage('nxa-window:state');
}

function runningStandalone() {
  return window.matchMedia?.('(display-mode: standalone)')?.matches === true
    || window.navigator.standalone === true;
}

function updateInstallDisplay(message) {
  if (!dom.installApp || !dom.installNote) return;
  if (desktopMode === 'app') {
    dom.installApp.hidden = true;
    dom.installNote.textContent = 'You are using the nxa desktop app.';
    return;
  }
  if (message) {
    dom.installApp.hidden = true;
    dom.installNote.textContent = message;
    return;
  }
  if (runningStandalone()) {
    dom.installApp.hidden = true;
    dom.installNote.textContent = 'nxa is running as an installed app. The local server must still be running; this browser remembers your connection.';
  } else if (deferredInstallPrompt) {
    dom.installApp.hidden = false;
    dom.installNote.textContent = 'Install nxa as a standalone window. The local server must still be running; this browser remembers your connection.';
  } else {
    dom.installApp.hidden = true;
    dom.installNote.textContent = 'Use your browser\'s Install or Add to Home Screen action. The local server must still be running; this browser remembers your connection.';
  }
}

window.addEventListener('beforeinstallprompt', (event) => {
  event.preventDefault();
  deferredInstallPrompt = event;
  updateInstallDisplay();
});

window.addEventListener('appinstalled', () => {
  deferredInstallPrompt = null;
  updateInstallDisplay('nxa is installed. Open it from your app launcher or Dock. Connect once if the installed app uses separate browser storage.');
});

dom.installApp?.addEventListener('click', async () => {
  const prompt = deferredInstallPrompt;
  if (!prompt || dom.installApp.disabled) return;
  deferredInstallPrompt = null;
  dom.installApp.disabled = true;
  try {
    prompt.prompt();
    const choice = await prompt.userChoice;
    updateInstallDisplay(choice.outcome === 'accepted'
      ? 'Installing nxa…'
      : 'Install prompt dismissed. Use the browser menu to install later.');
  } catch {
    updateInstallDisplay('The install prompt could not be opened. Use the browser menu instead.');
  } finally {
    dom.installApp.disabled = false;
  }
});

window.matchMedia?.('(display-mode: standalone)').addEventListener?.('change', () => updateInstallDisplay());
updateInstallDisplay();

if (desktopMode !== 'app' && 'serviceWorker' in navigator) {
  navigator.serviceWorker.register('/sw.js', { scope: '/' }).catch(() => {
    // The workspace remains usable when installation is unavailable.
  });
}

/* Small helpers */

function node(tag, className, text) {
  const element = document.createElement(tag);
  if (className) element.className = className;
  if (text !== undefined) element.textContent = text;
  return element;
}

function clip(text, limit) {
  if (text.length <= limit) return text;
  let end = limit;
  const code = text.charCodeAt(end - 1);
  if (code >= 0xd800 && code <= 0xdbff) end -= 1;
  return text.slice(0, end);
}

function setStatus(element, text, stateName) {
  element.textContent = text;
  if (stateName) element.dataset.state = stateName;
  else delete element.dataset.state;
}

function setRunStatus(text, stateName) {
  if (state.historyRender) return;
  setStatus(dom.runStatus, text, stateName);
  dom.runStatus.title = text;
}

function setConnectionStatus(text, stateName) {
  setStatus(dom.connectionStatus, text, stateName);
}

function describeModelLabel() {
  if (!state.selection) return 'No model';
  return state.selection.label;
}

function updateModelDisplay() {
  dom.modelLabel.textContent = describeModelLabel();
  updateWelcome();
  updateModelTrigger();
}

// The empty state summarizes what the next task will use instead of
// repeating it in the top bar.
function updateWelcome() {
  dom.welcomeConnect.hidden = state.connected || state.connecting;
  if (state.embedded) {
    dom.welcomeDesktopSignIn.hidden = dom.welcomeConnect.hidden;
    dom.welcomeConnect.hidden = true;
  }
  if (dom.desktopReconnect) {
    dom.desktopReconnect.hidden = !state.embedded || state.connected || state.connecting || !dom.welcome.hidden;
  }
  if (!state.connected) {
    dom.welcomeContext.textContent = state.connecting
      ? 'Connecting to your local nxa server…'
      : state.desktopLogin
        ? state.embedded
          ? 'Sign in with nxa to continue.'
          : 'Choose Open in Default Browser from the nxa menu to sign in again.'
        : 'Connect to your local nxa server to start.';
    return;
  }
  const parts = [];
  if (state.projects?.enabled) parts.push(state.projectSelection?.label || 'No project');
  parts.push(describeModelLabel());
  dom.welcomeContext.textContent = `Next task uses ${parts.join(' · ')}.`;
}

function selectedOutcome(outcome) {
  switch (outcome) {
    case 'completed':
      return 'Completed';
    case 'failed':
      return 'Failed';
    case 'refused':
      return 'Refused';
    case 'cancelled':
      return 'Cancelled';
    case 'limit-reached':
      return 'Limit reached';
    default:
      return outcome || 'Finished';
  }
}

function outcomeTone(outcome) {
  if (outcome === 'completed') return 'ok';
  if (outcome === 'cancelled' || outcome === 'limit-reached') return 'busy';
  return 'error';
}

function retryLabel(value) {
  switch (value) {
    case 'DoNotRetry':
      return 'do not retry';
    case 'RetryAfterBackoff':
      return 'retry after backoff';
    case 'SafeToRetry':
      return 'safe to retry';
    default:
      return value || 'unknown';
  }
}

/* Scrolling and incremental text */

function nearBottom() {
  return dom.main.scrollHeight - dom.main.scrollTop - dom.main.clientHeight < 48;
}

function scrollToBottom() {
  dom.main.scrollTop = dom.main.scrollHeight;
  updateJumpLatest();
}

function scrollToBottomSoon() {
  if (!state.pinned) return;
  const session = state.session;
  scrollToBottom();
  requestAnimationFrame(() => {
    if (state.session === session && state.pinned) scrollToBottom();
  });
  setTimeout(() => {
    if (state.session === session && state.pinned) scrollToBottom();
  }, 120);
}

function updateJumpLatest() {
  dom.jumpLatest.hidden = state.pinned
    || dom.conversation.hidden
    || dom.main.scrollHeight <= dom.main.clientHeight + 1;
}

function flushText() {
  if (textFrame) {
    cancelAnimationFrame(textFrame);
    textFrame = 0;
  }
  if (!pendingText.size) return;
  for (const [textNode, text] of pendingText) textNode.appendData(text);
  pendingText.clear();
  for (const record of state.reasoningItems.values()) scrollReasoning(record);
  if (state.pinned) scrollToBottom();
}

function queueText(textNode, text) {
  pendingText.set(textNode, (pendingText.get(textNode) || '') + text);
  if (!textFrame) {
    textFrame = requestAnimationFrame(() => {
      textFrame = 0;
      flushText();
    });
  }
}

function appendNode(element) {
  closeCommandGroup((state.historyRender?.target || dom.conversation).lastElementChild);
  if (state.historyRender) {
    element.dataset.historySequence = String(state.historyRender.sequence);
    state.historyRender.target.append(element);
    return;
  }
  flushText();
  dom.conversation.append(element);
  dom.welcome.hidden = true;
  dom.conversation.hidden = false;
  if (state.pinned) scrollToBottom();
  updateJumpLatest();
}

/* Notices */

function addNotice(kind, text, key, action) {
  if (key && state.noticeKeys.has(key)) return null;
  if (key) state.noticeKeys.add(key);
  const notice = node('div', 'notice');
  notice.dataset.kind = kind;
  notice.setAttribute('role', 'status');
  notice.append(node('span', 'notice-text', text));
  if (action) {
    const button = node('button', 'notice-action', action.label);
    button.type = 'button';
    button.addEventListener('click', () => {
      button.disabled = true;
      if (key) removeNotice(key);
      Promise.resolve(action.run()).catch(() => {});
    });
    notice.append(button);
  }
  if (key) {
    state.notices.set(key, notice);
    notice.dataset.noticeKey = key;
  }
  appendNode(notice);
  return notice;
}

function removeNotice(key) {
  const notice = state.notices.get(key);
  if (!notice) return;
  state.notices.delete(key);
  state.noticeKeys.delete(key);
  notice.remove();
}

/* HTTP */

class ApiError extends Error {
  constructor(status, message, payload) {
    super(message);
    this.name = 'ApiError';
    this.status = status;
    this.payload = payload;
  }
}

async function api(path, options = {}) {
  const method = options.method || 'GET';
  const headers = { Accept: 'application/json' };
  if (options.body !== undefined) headers['Content-Type'] = 'application/json';
  const credential = options.credential !== undefined ? options.credential : state.credential;
  if (credential) headers.Authorization = `Bearer ${credential}`;
  const response = await fetch(path, {
    method,
    headers,
    body: options.body === undefined ? undefined : JSON.stringify(options.body),
    signal: options.signal,
    cache: 'no-store',
    credentials: 'omit',
    redirect: 'error',
  });
  let payload = null;
  try {
    payload = await response.json();
  } catch {
    // A missing or non-JSON body is reported through the status below.
  }
  if (!response.ok) {
    if (response.status === 401 && options.credential === undefined) markUnauthorized();
    throw new ApiError(response.status, payload?.error || `Server returned HTTP ${response.status}.`, payload);
  }
  return payload;
}

function markUnauthorized() {
  stopConnectionWatch();
  stopAllSessionStreams();
  clearSavedView({ keepSelection: true });
  state.connected = false;
  clearServerDown();
  state.savedPersistence = false;
  state.savedDesktopSelection = false;
  state.savedSessions = [];
  if (readSavedCredential() === state.credential) saveCredential('');
  state.credential = '';
  setConnectionStatus('Authentication required', 'error');
  dom.connectionDetail.textContent = state.desktopLogin
    ? 'Your desktop sign-in is no longer valid.'
    : 'Authentication failed. Enter the current server bearer token.';
  setRunStatus('Authentication required', 'error');
  renderSidebarTree();
  updateControls();
}

/* Connection health */

// /health is unauthenticated, so this detects a stopped service but not a
// rotated token; the next authenticated request still reports a 401.
const HEALTH_INTERVAL_MS = 5_000;
const HEALTH_TIMEOUT_MS = 2_500;
const HEALTH_FAILURES_TO_LOSE = 2;

function stopConnectionWatch() {
  state.healthWatching = false;
  state.healthFailures = 0;
  if (state.healthTimer) {
    clearTimeout(state.healthTimer);
    state.healthTimer = 0;
  }
}

function startConnectionWatch() {
  state.healthWatching = state.connected;
  state.healthFailures = 0;
  scheduleConnectionWatch();
}

function clearServerDown() {
  if (!state.serverDown) return;
  state.serverDown = false;
  removeNotice('server-unreachable');
}

function scheduleConnectionWatch(delay = HEALTH_INTERVAL_MS) {
  if (state.healthTimer) {
    clearTimeout(state.healthTimer);
    state.healthTimer = 0;
  }
  if (!state.healthWatching || !state.connected || document.hidden) return;
  state.healthTimer = setTimeout(() => {
    state.healthTimer = 0;
    void checkServerHealth();
  }, delay);
}

async function checkServerHealth() {
  if (!state.healthWatching || state.healthChecking || state.connecting || !state.connected) return;
  if (document.hidden) return;
  const generation = state.connectGeneration;
  const credential = state.credential;
  state.healthChecking = true;
  const controller = new AbortController();
  const timeout = setTimeout(() => controller.abort(), HEALTH_TIMEOUT_MS);
  let healthy = false;
  try {
    const health = await api('/health', { credential: '', signal: controller.signal });
    healthy = health?.status === 'ok';
  } catch {
    healthy = false;
  } finally {
    clearTimeout(timeout);
    state.healthChecking = false;
  }
  if (!state.healthWatching || generation !== state.connectGeneration
      || credential !== state.credential) return;
  if (healthy) {
    state.healthFailures = 0;
    await markServerReachable();
  } else {
    state.healthFailures += 1;
    if (state.healthFailures >= HEALTH_FAILURES_TO_LOSE) markServerUnreachable();
  }
  scheduleConnectionWatch();
}

function markServerUnreachable() {
  if (!state.serverDown) {
    state.serverDown = true;
    setConnectionStatus('Server unreachable', 'error');
    dom.connectionDetail.textContent = 'The local nxa server is not responding. Waiting to reconnect…';
    if (!state.active && !state.submitting) setRunStatus('Server unreachable', 'error');
    updateControls();
  }
  addNotice(
    'error',
    'The local nxa server stopped responding. The page keeps checking and reconnects automatically.',
    'server-unreachable',
    { label: 'Retry now', run: () => checkServerHealth() },
  );
}

async function markServerReachable() {
  if (!state.serverDown) return;
  clearServerDown();
  setConnectionStatus('Connected', 'ok');
  updateConnectionDetail();
  updateControls();
  await refreshSavedSessions();
  if (state.active && !state.sessionStreams.has(state.session)) await resumeIfNeeded();
}

/* Configuration and model choices */

function buildChoices(config) {
  const models = Array.isArray(config?.models) ? config.models : [];
  const disabledProviders = new Set(
    (Array.isArray(config?.providers) ? config.providers : [])
      .filter((provider) => provider && provider.enabled === false)
      .map((provider) => provider.id),
  );
  if (!models.length) {
    return [{
      demo: true,
      provider: null,
      model: null,
      label: 'Demo script',
      detail: 'test-only · no provider configured',
    }];
  }
  const byId = new Map();
  for (const entry of models) {
    if (!entry || typeof entry.id !== 'string' || typeof entry.provider !== 'string') continue;
    if (disabledProviders.has(entry.provider)) continue;
    if (!byId.has(entry.id)) byId.set(entry.id, entry);
  }
  const ordered = [];
  const seen = new Set();
  const add = (id) => {
    if (seen.has(id)) return;
    const entry = byId.get(id);
    if (!entry) return;
    seen.add(id);
    ordered.push(entry);
  };
  if (Array.isArray(config.favourites)) config.favourites.forEach(add);
  if (Array.isArray(config.recent)) config.recent.forEach(add);
  for (const id of byId.keys()) add(id);
  return ordered.map((entry) => ({
    demo: false,
    provider: entry.provider,
    model: entry.id,
    label: entry.name || entry.id,
    detail: `${entry.provider} · ${entry.id}`,
  }));
}

function choiceKey(choice) {
  return choice?.demo ? 'demo' : `${choice?.provider}\u0000${choice?.model}`;
}

function buildProjectChoices(projects) {
  if (!projects?.enabled) return [];
  const choices = [];
  if (projects.default && typeof projects.default.id === 'string') {
    choices.push({
      demo: false,
      id: projects.default.id,
      label: projects.default.name || 'Startup workspace',
      path: typeof projects.default.path === 'string' ? projects.default.path : '',
    });
  }
  if (Array.isArray(projects.projects)) {
    for (const project of projects.projects) {
      if (!project || typeof project.id !== 'string') continue;
      choices.push({
        demo: false,
        id: project.id,
        label: typeof project.name === 'string' ? project.name : project.id,
        path: typeof project.path === 'string' ? project.path : '',
      });
    }
  }
  return choices;
}

function populateProjects() {
  const previous = state.projectSelection?.id || '';
  state.projectChoices = buildProjectChoices(state.projects);
  state.projectSelection = state.projectChoices.find((choice) => choice.id === previous)
    || state.projectChoices[0]
    || null;
  dom.project.replaceChildren();
  state.projectChoices.forEach((choice, index) => {
    const option = node('option', '', choice.path ? `${choice.label} — ${choice.path}` : choice.label);
    option.value = String(index);
    dom.project.append(option);
  });
  if (state.projectSelection) {
    dom.project.value = String(state.projectChoices.indexOf(state.projectSelection));
  }
  updateProjectDisplay();
}

function updateProjectDisplay() {
  const enabled = Boolean(state.projects?.enabled);
  const current = state.session && enabled
    ? state.projectChoices.find((choice) => choice.id === state.sessionProjectId) || null
    : null;
  const selected = state.session ? current : state.projectSelection;
  const label = selected
    ? selected.label
    : enabled ? 'No project' : 'Projects disabled';
  dom.projectLabel.textContent = state.session && enabled && !current ? 'No project' : label;
  dom.projectBadge.textContent = enabled && selected ? selected.label : 'No project';
  dom.projectBadge.hidden = !enabled;
  dom.projectBadge.title = selected?.path || '';
}

const COLLAPSED_PROJECTS_KEY = 'nxa.collapsed-projects';
const UNASSIGNED_PROJECT_KEY = 'unassigned';

function projectCollapseKey(id) {
  return id ? `project:${id}` : UNASSIGNED_PROJECT_KEY;
}

function readCollapsedProjects() {
  try {
    const value = JSON.parse(localStorage.getItem(COLLAPSED_PROJECTS_KEY) || '[]');
    return new Set(Array.isArray(value) ? value.filter((entry) => typeof entry === 'string') : []);
  } catch {
    return new Set();
  }
}

function writeCollapsedProjects() {
  try {
    localStorage.setItem(COLLAPSED_PROJECTS_KEY, JSON.stringify([...state.collapsedProjects]));
  } catch {
    // Expansion state is a convenience; rendering remains usable without it.
  }
}

function ensureProjectExpanded(id) {
  if (!state.collapsedProjects.delete(projectCollapseKey(id))) return;
  writeCollapsedProjects();
}

// Navigation labels show the words of a prompt, not its Markdown markers.
// Single `*`/`_` stay because they are common in identifiers and globs.
function plainTitle(text) {
  return String(text || '')
    .replace(/!?\[([^\]]*)\]\([^)]*\)/g, '$1')
    .replace(/(\*\*|__|~~|`)/g, '')
    .replace(/^\s*(#{1,6}|>|[-*+])\s+/, '')
    .replace(/\s+/g, ' ')
    .trim();
}

function compareSessionEntries(left, right) {
  const messages = (right.messages || 0) - (left.messages || 0);
  if (messages) return messages;
  return left.title.localeCompare(right.title) || left.session.localeCompare(right.session);
}

function buildSessionGroups() {
  const enabled = Boolean(state.projects?.enabled);
  const groups = [];
  const byId = new Map();
  if (enabled) {
    for (const choice of state.projectChoices) {
      const group = {
        id: choice.id,
        label: choice.label,
        path: choice.path || '',
        sessions: [],
      };
      groups.push(group);
      byId.set(choice.id, group);
    }
  }
  const unassigned = {
    id: '',
    label: enabled ? 'No project' : 'Sessions',
    path: '',
    sessions: [],
  };
  const entries = new Map();
  for (const saved of state.savedSessions) {
    if (!saved || typeof saved.session !== 'string') continue;
    const meta = savedSessionMeta(saved.session) || {};
    const project = Object.hasOwn(saved, 'project') ? saved.project : state.embedded ? null : meta.project;
    entries.set(saved.session, {
      session: saved.session,
      title: plainTitle(saved.title || (typeof meta.title === 'string' ? meta.title : '')) || 'Saved session',
      messages: Number(saved.messages) || 0,
      active: saved.active === true,
      current: false,
      saved: true,
      project: enabled && typeof project === 'string' ? project : '',
    });
  }
  for (const [id, view] of state.parkedSessions || []) {
    const found = entries.get(id);
    const activity = view.activity;
    if (found) Object.assign(found, { activity, outcome: view.outcome });
    else entries.set(id, {
      session: id, title: view.fields.sessionTitle || 'New conversation', messages: 0,
      activity, outcome: view.outcome, active: false, current: false, saved: false,
      project: enabled ? view.fields.sessionProjectId || '' : '',
    });
  }
  if (state.session) {
    const listed = entries.get(state.session);
    entries.set(state.session, {
      session: state.session,
      // Keep the sort title stable; the row can display the current view's title.
      title: listed?.title || state.sessionTitle || 'New conversation',
      messages: listed?.messages || 0,
      active: state.active,
      current: true,
      saved: listed?.saved === true,
      project: enabled ? (state.sessionProjectId || '') : '',
    });
  }
  for (const entry of entries.values()) {
    const group = enabled ? byId.get(entry.project) : null;
    (group || unassigned).sessions.push(entry);
  }
  for (const group of groups) group.sessions.sort(compareSessionEntries);
  unassigned.sessions.sort(compareSessionEntries);
  const selected = enabled ? (state.sessionProjectId || '') : '';
  return { groups, unassigned, currentProject: byId.has(selected) ? selected : '' };
}

function sessionTreeMeta(entry) {
  if (entry.current) return `${describeModelLabel()} · ${currentSessionStateLabel()}`;
  if (entry.activity === 'completed') return selectedOutcome(entry.outcome);
  if (entry.activity) return { active: 'Running', approval: 'Awaiting approval',
    interrupted: 'Check run status', queued: 'Queued' }[entry.activity];
  return `${entry.messages || 0} items · ${entry.active ? 'open' : 'saved'}`;
}

function createSessionTreeItem(id) {
  const item = node('div', 'tree-session');
  item.dataset.session = id;
  const open = node('button', 'tree-session-open');
  open.type = 'button';
  open.append(node('span', 'tree-session-title'), node('span', 'tree-session-meta'));
  open.addEventListener('click', () => void openSavedSession(id));
  item.append(open);
  return item;
}

function updateSessionTreeLabel(open, title, meta) {
  const [titleLabel, metaLabel] = open.children;
  const tooltip = `${title}\n${meta}`;
  if (open.title !== tooltip) open.title = tooltip;
  if (titleLabel.textContent !== title) titleLabel.textContent = title;
  if (metaLabel.textContent !== meta) metaLabel.textContent = meta;
}

function updateSessionTreeItem(item, entry, savedBusy) {
  if (entry.current) item.dataset.current = 'true';
  else delete item.dataset.current;
  if (entry.outcome) item.dataset.outcome = entry.outcome;
  else delete item.dataset.outcome;
  item.dataset.state = entry.current
    ? state.active ? 'active' : 'current'
    : entry.activity || (entry.active ? 'open' : 'idle');
  if (entry.saved) item.dataset.saved = 'true';
  else delete item.dataset.saved;
  const [open] = item.children;
  open.disabled = savedBusy;
  const title = (entry.current && state.sessionTitle) || entry.title;
  updateSessionTreeLabel(open, title, sessionTreeMeta(entry));
  if (entry.current) open.setAttribute('aria-current', 'true');
  else open.removeAttribute('aria-current');
  updateSessionTreeAction(item, savedBusy);
}

function updateSessionTreeAction(item, savedBusy) {
  // A running row cannot offer deletion, so the spinner takes the same slot
  // and stays aligned with the delete button on neighboring rows.
  const action = item.dataset.state === 'active' ? 'activity' : item.dataset.saved ? 'delete' : '';
  const session = item.dataset.session;
  if ((item.dataset.action || '') !== action) {
    item.children[1]?.remove();
    if (action === 'activity') {
      const activity = node('span', 'tree-session-activity');
      activity.setAttribute('aria-hidden', 'true');
      item.append(activity);
    } else if (action === 'delete') {
      const remove = node('button', 'tree-session-delete', '×');
      remove.type = 'button';
      remove.dataset.session = session;
      remove.title = 'Delete saved session';
      remove.setAttribute('aria-label', 'Delete saved session');
      remove.addEventListener('click', () => void deleteSavedSession(session));
      item.append(remove);
    }
    if (action) item.dataset.action = action;
    else delete item.dataset.action;
  }
  if (action === 'delete') {
    item.children[1].disabled = savedBusy || state.historyLoading || sessionDeleteLocked(session);
  }
}

function projectActionIcon(kind) {
  const svg = document.createElementNS('http://www.w3.org/2000/svg', 'svg');
  const paths = {
    more: 'M4 8h.01M8 8h.01M12 8h.01',
    edit: 'M2.5 13.5l.5-3.5 7.8-7.8 3 3L6 13l-3.5.5Zm7-10 3 3',
    reveal: 'M2 12l1.5-5h11l-2 6h-10A1.5 1.5 0 0 1 1 11.5V5a1.5 1.5 0 0 1 1.5-1.5H6L7.5 5H13',
    remove: 'M4 4l8 8m0-8-8 8',
  };
  svg.setAttribute('viewBox', '0 0 16 16');
  svg.setAttribute('aria-hidden', 'true');
  const path = document.createElementNS(svg.namespaceURI, 'path');
  path.setAttribute('d', paths[kind]);
  svg.append(path);
  return svg;
}

function sidebarProjectStatus(text, tone) {
  const status = document.querySelector('#sidebar-project-status');
  if (!status) return;
  status.hidden = !text;
  setStatus(status, text, tone);
}

async function updateProjectCatalog(project, name) {
  if (!state.connected || state.projectSaving) return false;
  const generation = state.connectGeneration;
  state.projectSaving = true;
  updateControls();
  try {
    const path = `/projects/${encodeURIComponent(project.id)}`;
    const removing = name === undefined;
    const reply = await api(`${path}/${removing ? 'remove' : 'rename'}`,
      { method: 'POST', body: removing ? {} : { name } });
    if (state.connectGeneration !== generation) return false;
    if (removing) forgetRemovedProjectSessions(reply?.deleted_sessions);
    state.projects = reply;
    populateProjects();
    renderProjectsList();
    renderSidebarTree();
    updateSessionDisplay();
    // The updated project row is its own confirmation. Clear stale errors
    // instead of leaving a success note that never expires.
    sidebarProjectStatus('', '');
    setFormStatus(dom.projectStatus, '');
    return true;
  } catch (error) {
    if (state.connectGeneration === generation && name === undefined) {
      forgetRemovedProjectSessions(error.payload?.deleted_sessions);
      await refreshSavedSessions();
    }
    throw error;
  } finally {
    state.projectSaving = false;
    updateControls();
  }
}

function forgetRemovedProjectSessions(ids) {
  if (!Array.isArray(ids) || !ids.length) return;
  const deleted = new Set(ids);
  state.savedSessions = state.savedSessions.filter(session => !deleted.has(session.session));
  const index = readSessionIndex();
  for (const id of deleted) delete index[id];
  writeSessionIndex(index);
  if (deleted.has(state.session)) startNewSession({ force: true });
}

function showProjectActionError(error) {
  sidebarProjectStatus(error.message, 'error');
  setFormStatus(dom.projectStatus, error.message, 'error');
  if (error instanceof ApiError && error.status === 401) markUnauthorized();
}

function editProjectName(project) {
  const dialog = node('dialog', 'project-edit-dialog');
  dialog.setAttribute('aria-label', 'Edit project name');
  const form = node('form');
  const heading = node('header', 'dialog-heading');
  const headingIcon = projectActionIcon('edit');
  headingIcon.setAttribute('class', 'dialog-icon');
  const title = node('h2', '', 'Edit project');
  heading.append(headingIcon, title);
  const label = node('label', '', 'Name');
  const input = node('input');
  input.type = 'text';
  input.value = project.label;
  input.maxLength = 128;
  input.required = true;
  label.append(input);
  const error = node('p', 'status');
  error.setAttribute('role', 'status');
  const actions = node('div', 'project-edit-actions');
  const cancel = node('button', '', 'Cancel');
  cancel.type = 'button';
  const save = node('button', 'primary', 'Save');
  save.type = 'submit';
  actions.append(cancel, save);
  form.append(label, error, actions);
  dialog.append(heading, form);
  document.body.append(dialog);
  dialog.addEventListener('close', () => dialog.remove());
  dialog.addEventListener('cancel', (event) => { if (save.disabled) event.preventDefault(); });
  cancel.addEventListener('click', () => dialog.close());
  form.addEventListener('submit', async (event) => {
    event.preventDefault();
    const name = input.value.trim();
    if (!name || new TextEncoder().encode(name).length > 128) {
      setStatus(error, 'Enter a name of 1–128 bytes.', 'error');
      return;
    }
    if (name === project.label) { dialog.close(); return; }
    save.disabled = cancel.disabled = input.disabled = true;
    try {
      if (await updateProjectCatalog(project, name)) dialog.close();
    } catch (failure) {
      if (failure instanceof ApiError && failure.status === 401) markUnauthorized();
      setStatus(error, failure.message, 'error');
    } finally {
      save.disabled = cancel.disabled = input.disabled = false;
    }
  });
  dialog.showModal();
  input.select();
}

async function removeSidebarProject(project) {
  if (!state.connected || state.projectSaving || sessionSwitchLocked() || anyRunningSession()
    || state.historyLoading || project.id === 'default') return;
  if (!window.confirm(`Remove ${project.label || project.name} from nxa and permanently delete its sessions? The project folder and its files will not be deleted.`)) return;
  try {
    await updateProjectCatalog(project);
  } catch (error) {
    showProjectActionError(error);
  }
}

let openFallbackProjectMenu = null;

function appendProjectMenu(row, project, index, disabled) {
  const trigger = node('button', 'tree-project-menu');
  trigger.type = 'button';
  trigger.disabled = disabled;
  trigger.title = `Actions for ${project.label}`;
  trigger.setAttribute('aria-label', trigger.title);
  trigger.append(projectActionIcon('more'));
  const panel = node('div', 'popover-panel project-action-menu');
  panel.id = `project-action-menu-${index}`;
  panel.setAttribute('popover', 'auto');
  panel.setAttribute('role', 'group');
  panel.setAttribute('aria-label', trigger.title);
  trigger.setAttribute('popovertarget', panel.id);
  trigger.setAttribute('aria-controls', panel.id);
  const append = (kind, title, action, href) => {
    const item = node(href ? 'a' : 'button', kind === 'remove' ? 'project-action project-action-danger' : 'project-action');
    if (href) item.href = href;
    else item.type = 'button';
    item.append(projectActionIcon(kind), node('span', '', title));
    item.addEventListener('click', () => {
      hidePopoverIfOpen(panel);
      action?.();
    });
    if (kind === 'remove') trigger.removeAction = item;
    panel.append(item);
  };
  append('edit', 'Edit', () => editProjectName(project));
  if (state.embedded && project.path) {
    append('reveal', 'Reveal in Finder', null, `nxa://reveal-project?id=${encodeURIComponent(project.id)}`);
  }
  if (project.id !== 'default') {
    panel.append(node('hr', 'project-action-divider'));
    append('remove', 'Remove', () => void removeSidebarProject(project));
  }
  panel.addEventListener('toggle', () => {
    const open = popoverIsOpen(panel);
    trigger.setAttribute('aria-expanded', String(open));
    if (!popoverSupported) {
      // A filtered sidebar clips even fixed descendants. Put the open panel
      // outside it so viewport-based positioning works in older WebKit.
      if (open) {
        document.body.append(panel);
        openFallbackProjectMenu = panel;
      } else {
        row.append(panel);
        openFallbackProjectMenu = null;
      }
    }
    if (open) positionPopover(panel, trigger, 'start', true);
  });
  trigger.setAttribute('aria-expanded', 'false');
  row.append(trigger, panel);
}

function createProjectGroup(group) {
  const key = encodeURIComponent(group.id);
  const panelId = `project-sessions-${key}`;
  const section = node('section', 'tree-project');
  section.dataset.project = group.id;
  section.dataset.label = group.label;
  section.dataset.path = group.path;
  section.dataset.embedded = String(Boolean(state.embedded));
  const row = node('div', 'tree-project-row');

  const toggle = node('button', 'tree-project-toggle');
  toggle.type = 'button';
  toggle.setAttribute('aria-controls', panelId);
  if (group.path) toggle.title = group.path;
  const folder = node('span', 'tree-folder');
  folder.setAttribute('aria-hidden', 'true');
  toggle.append(folder);
  toggle.append(node('span', 'tree-project-name', group.label));
  toggle.addEventListener('click', () => toggleProjectGroup(group.id));
  row.append(toggle);

  if (group.id) {
    appendProjectMenu(row, group, key, false);
    const add = node('button', 'tree-project-add');
    add.type = 'button';
    add.title = `New session in ${group.label}`;
    add.setAttribute('aria-label', `New session in ${group.label}`);
    add.addEventListener('click', () => startSessionInProject(group.id));
    row.append(add);
  }

  const panel = node('div', 'tree-sessions');
  panel.id = panelId;
  panel.setAttribute('role', 'group');
  panel.setAttribute('aria-label', `Sessions in ${group.label}`);
  section.append(row, panel);
  return section;
}

// Unchanged buttons stay attached so a refresh cannot interrupt a click or
// discard keyboard focus.
function syncListChildren(parent, children) {
  const wanted = new Set(children);
  for (const child of [...parent.children]) {
    if (!wanted.has(child)) child.remove();
  }
  for (const [index, child] of children.entries()) {
    const current = parent.children[index];
    if (current !== child) parent.insertBefore(child, current || null);
  }
}

function renderSessionTreeList(panel, entries, savedBusy, showEmpty = false) {
  const existing = new Map([...panel.children].map(item => [item.dataset.session, item]));
  const items = entries.map(entry => {
    const item = existing.get(entry.session) || createSessionTreeItem(entry.session);
    updateSessionTreeItem(item, entry, savedBusy);
    return item;
  });
  if (showEmpty && !items.length) items.push(existing.get(undefined) || node('p', 'tree-empty', 'No sessions yet.'));
  syncListChildren(panel, items);
}

function renderProjectGroup(group, section, savedBusy, currentProject) {
  if (!section || section.dataset.label !== group.label || section.dataset.path !== group.path
    || section.dataset.embedded !== String(Boolean(state.embedded))) {
    section = createProjectGroup(group);
  }
  const [row, panel] = section.children;
  const [toggle] = row.children;
  const expanded = !state.collapsedProjects.has(projectCollapseKey(group.id));
  const current = Boolean(state.session) && group.id === currentProject;
  const selected = !state.session && group.id === (state.projectSelection?.id || '');
  row.dataset.state = current ? 'current' : selected ? 'selected' : 'idle';
  toggle.setAttribute('aria-expanded', String(expanded));
  panel.hidden = !expanded;
  renderSessionTreeList(panel, group.sessions, savedBusy, true);
  return section;
}

function renderSidebarTree() {
  const projectsEnabled = Boolean(state.projects?.enabled);
  dom.treeLabel.textContent = state.connected && !projectsEnabled ? 'Sessions' : 'Projects';
  const previous = [...dom.sidebarTree.children];
  const existing = new Map(previous.map(child => [child.dataset.project ?? child.className, child]));
  const children = [];
  if (!state.connected) {
    children.push(node('p', 'sidebar-empty', 'Connect to load projects.'));
  } else {
    const { groups, unassigned, currentProject } = buildSessionGroups();
    const savedBusy = sessionSwitchLocked() || Boolean(state.projectSaving);
    if (projectsEnabled) {
      if (unassigned.sessions.length) groups.push(unassigned);
      for (const group of groups) {
        children.push(renderProjectGroup(group, existing.get(group.id), savedBusy, currentProject));
      }
    } else if (unassigned.sessions.length) {
      const list = existing.get('tree-sessions tree-flat') || node('div', 'tree-sessions tree-flat');
      list.setAttribute('role', 'group');
      list.setAttribute('aria-label', 'Sessions');
      renderSessionTreeList(list, unassigned.sessions, savedBusy);
      children.push(list);
    }
    if (!children.length) {
      children.push(node('p', 'sidebar-empty',
        projectsEnabled ? 'No projects available.' : 'Sessions will appear here after you start one.'));
    }
    if (!state.savedPersistence) {
      let note = existing.get('tree-note');
      if (!note) {
        if (state.projects?.mode === 'windows-beta') {
          note = node('p', 'tree-note', 'Saved history is not available from the local Server.');
        } else {
          note = node('p', 'tree-note', 'History is off. Start the server with ');
          note.append(node('code', '', '--session-store DIR'), document.createTextNode(' to keep sessions.'));
        }
      }
      children.push(note);
    }
  }
  if (openFallbackProjectMenu && (children.length !== previous.length
    || children.some((child, index) => child !== previous[index]))) hidePopoverIfOpen(openFallbackProjectMenu);
  syncListChildren(dom.sidebarTree, children);
  updateSidebarProjectControls();
}

function updateSidebarProjectControls() {
  const switchLocked = sessionSwitchLocked();
  // Opening the menu is safe during a run. Only removal waits for active work.
  const menuLocked = !state.connected || state.connecting || Boolean(state.projectSaving);
  const removeLocked = menuLocked || switchLocked || anyRunningSession() || state.historyLoading;
  for (const button of dom.sidebarTree.querySelectorAll('.tree-project-toggle')) {
    button.disabled = !state.connected || state.connecting;
  }
  for (const button of dom.sidebarTree.querySelectorAll('.tree-project-add')) {
    button.disabled = !state.connected || switchLocked;
  }
  for (const button of dom.sidebarTree.querySelectorAll('.tree-project-menu')) {
    button.disabled = menuLocked;
    if (menuLocked) {
      const menu = document.getElementById(button.getAttribute('popovertarget'));
      if (menu) hidePopoverIfOpen(menu);
    }
    const remove = button.removeAction;
    if (remove) {
      remove.disabled = removeLocked;
      remove.title = removeLocked
        ? 'Wait for active work to finish before removing this project'
        : '';
    }
  }
  dom.addProjectSidebar.disabled = !state.connected || !state.projects?.enabled;
  dom.addProjectSidebar.hidden = state.connected && !state.projects?.enabled;
}

function selectProjectChoice(id) {
  const choice = state.projectChoices.find((entry) => entry.id === id);
  if (!choice) return false;
  state.projectSelection = choice;
  populateProjects();
  return true;
}

function toggleProjectGroup(id) {
  if (!state.connected || state.connecting) return;
  const key = projectCollapseKey(id);
  const collapsed = !state.collapsedProjects.has(key);
  if (collapsed) state.collapsedProjects.add(key);
  else state.collapsedProjects.delete(key);
  writeCollapsedProjects();
  for (const section of dom.sidebarTree.querySelectorAll('.tree-project')) {
    if ((section.dataset.project || '') !== id) continue;
    const toggle = section.querySelector('.tree-project-toggle');
    const panel = section.querySelector('.tree-sessions');
    if (toggle) toggle.setAttribute('aria-expanded', String(!collapsed));
    if (panel) panel.hidden = collapsed;
    break;
  }
  updateControls();
}

function startSessionInProject(id) {
  if (!state.connected || sessionSwitchLocked()) return;
  const choice = state.projectChoices.find((entry) => entry.id === id);
  if (!choice) return;
  if (state.session) {
    if (!window.confirm(`Start a new session in ${choice.label}? The current session remains available in saved history.`)) {
      return;
    }
    state.projectSelection = choice;
    ensureProjectExpanded(id);
    startNewSession({ force: true });
    return;
  }
  selectProjectChoice(id);
  ensureProjectExpanded(id);
  renderSidebarTree();
  updateSessionDisplay();
  updateControls();
  dom.message.focus();
}

function setFormStatus(element, text, stateName) {
  setStatus(element, text, stateName);
}

function optionalCount(input, label) {
  const raw = input.value.trim();
  if (!raw) return null;
  const value = Number(raw);
  if (!Number.isInteger(value) || value <= 0) throw new Error(`${label} must be a positive integer.`);
  return value;
}

function updateConnectionDetail() {
  if (!state.connected) return;
  const providers = Array.isArray(state.config?.providers) ? state.config.providers.length : 0;
  const models = Array.isArray(state.config?.models) ? state.config.models.length : 0;
  dom.connectionDetail.textContent = models
    ? `Connected. ${providers} provider${providers === 1 ? '' : 's'} and ${models} model${models === 1 ? '' : 's'} available.`
    : 'Connected. No selectable models are configured; the demo script remains available.';
}

function configModeLabel(mode) {
  switch (mode) {
    case 'development':
      return 'Development tools';
    case 'strict':
      return 'Strict tools';
    case 'windows-read-only':
      return 'Windows read/list only';
    case 'windows-beta':
      return 'Windows Beta (MXC)';
    case 'container':
      return 'Container tools';
    case 'fakes':
      return 'Scripted demo tools';
    default:
      return 'Unknown tool mode';
  }
}

function renderProjectsList() {
  dom.projectList.replaceChildren();
  const enabled = Boolean(state.projects?.enabled);
  updateProjectFormControls();
  if (!enabled) {
    dom.projectsNote.textContent = state.projects?.desktop_project_picker === true
      ? 'Local tools are off. Open a project to enable them for that folder.'
      : state.projects?.mode === 'container'
      ? `Container tools are active. Tool network ${state.projects.network_access === false ? 'disabled' : state.projects.network_access === true ? 'enabled (experimental public-egress gateway)' : 'not reported'}. Per-project roots are not available in container mode.`
      : 'Real tools are not enabled. Start nxa-server with --tools real --tools-root PATH to bind projects.';
    if (state.projects?.desktop_project_picker === true) {
      const open = node('a', '', 'Open Project…');
      open.href = 'nxa://open-project';
      dom.projectList.append(open);
    }
    dom.projectStatus.textContent = '';
    return;
  }
  const network = state.projects.network_access === false ? 'disabled'
    : state.projects.network_access === true ? 'enabled (host reachability)' : 'not reported';
  switch (state.projects.mode) {
    case 'windows-read-only':
      dom.projectsNote.textContent = 'Windows read/list only · startup workspace · command execution is unavailable.';
      break;
    case 'windows-beta': {
      const betaNetwork = state.projects.network_access === true ? 'public egress and host loopback'
        : state.projects.network_access === false ? 'disabled (including loopback)' : 'not reported';
      const creation = state.projects.automatic_creation === true
        ? 'Tools can create new files automatically in the project.'
        : 'Creating files requires approval.';
      const commands = state.projects.automatic_commands === true
        ? 'PowerShell commands run automatically through MXC.'
        : 'Commands require approval.';
      dom.projectsNote.textContent = `Windows Beta (MXC) · tool network ${betaNetwork} · startup workspace. ${commands} NTFS hard links are not isolated by object. ${creation} Overwrites and direct patches are unavailable.`;
      break;
    }
    default:
      dom.projectsNote.textContent = `${configModeLabel(state.projects.mode)} · tool network ${network} · sessions use the selected root for project/temp tools.`;
  }
  const addItem = (project, removable) => {
    const item = node('div', 'config-item');
    const text = node('div', 'config-item-text');
    text.append(node('span', 'config-item-title', project.name));
    text.append(node('span', 'config-item-meta', `${project.id} · ${project.path}`));
    item.append(text);
    if (removable) {
      const actions = node('div', 'config-item-actions');
      const remove = node('button', '', 'Remove');
      remove.type = 'button';
      remove.addEventListener('click', () => void removeSidebarProject(project));
      actions.append(remove);
      item.append(actions);
    }
    dom.projectList.append(item);
  };
  if (state.projects.default) {
    addItem({
      id: state.projects.default.id,
      name: state.projects.default.name,
      path: state.projects.default.path,
    }, false);
  }
  for (const project of state.projects.projects || []) addItem(project, true);
}

function updateProjectFormControls() {
  const busy = Boolean(state.projectPicking || state.projectSaving);
  const available = state.connected && state.projects?.enabled
    && !['windows-read-only', 'windows-beta'].includes(state.projects.mode);
  dom.projectName.disabled = dom.projectPath.disabled = !available || busy;
  dom.chooseProjectFolder.disabled = !available || busy;
  dom.chooseProjectFolder.textContent = state.projectPicking ? 'Choosing folder…' : 'Choose folder…';
  dom.addProject.disabled = !available || busy || !dom.projectPath.value;
  dom.addProject.textContent = state.projectSaving ? 'Adding…' : 'Add project';
  dom.projectForm.setAttribute('aria-busy', String(busy));
}

async function chooseProjectFolder() {
  if (!state.connected || !state.projects?.enabled || state.projectPicking || state.projectSaving) return;
  const generation = state.connectGeneration;
  state.projectPicking = true;
  updateControls();
  setFormStatus(dom.projectStatus, 'Choose a folder in the dialog on the server’s desktop…', 'busy');
  try {
    const result = await api('/projects/pick-folder', { method: 'POST', body: {} });
    if (!state.connected || generation !== state.connectGeneration) return;
    if (result?.cancelled) {
      setFormStatus(dom.projectStatus, 'Folder selection cancelled.');
      return;
    }
    if (typeof result?.path !== 'string' || !result.path || typeof result?.name !== 'string' || !result.name) {
      throw new Error('The server did not return a project folder.');
    }
    dom.projectPath.value = result.path;
    dom.projectName.placeholder = result.name;
    setFormStatus(dom.projectStatus, `Selected ${result.name}. Add the project when ready.`, 'ok');
  } catch (error) {
    if (generation === state.connectGeneration) setFormStatus(dom.projectStatus, error.message, 'error');
  } finally {
    state.projectPicking = false;
    updateControls();
  }
}

function renderProviderList() {
  dom.providerList.replaceChildren();
  const providers = Array.isArray(state.config?.providers) ? state.config.providers : [];
  if (!providers.length) {
    dom.providerList.append(node('p', 'config-empty', 'No providers configured. The demo script is still available.'));
  }
  for (const provider of providers) {
    const item = node('div', 'config-item');
    item.dataset.selected = String(dom.providerForm.dataset.original === provider.id && !dom.providerForm.hidden);
    const text = node('div', 'config-item-text');
    text.append(node('span', 'config-item-title', provider.display_name || provider.id));
    const count = state.config?.models?.filter((model) => model.provider === provider.id).length || 0;
    const availability = provider.enabled === false ? 'Disabled' : 'Enabled';
    text.append(node(
      'span',
      'config-item-meta',
      `${provider.id} · ${availability} · ${count} model${count === 1 ? '' : 's'}`,
    ));
    text.append(node('span', 'config-item-meta', `${provider.protocol} · ${provider.endpoint || 'Default endpoint'}`));
    item.append(text);
    const actions = node('div', 'config-item-actions');
    const edit = node('button', '', 'Edit');
    edit.type = 'button';
    edit.setAttribute('aria-label', `Edit provider ${provider.display_name || provider.id}`);
    edit.setAttribute('aria-pressed', item.dataset.selected);
    edit.addEventListener('click', () => editProvider(provider.id));
    const addModel = node('button', '', '＋ Model');
    addModel.type = 'button';
    addModel.setAttribute('aria-label', `Add model for ${provider.display_name || provider.id}`);
    addModel.addEventListener('click', () => {
      if (!resetModelForm({ open: true })) return;
      dom.modelProvider.value = provider.id;
      selectSettingsSection('models-block');
      dom.modelName.focus();
    });
    edit.disabled = addModel.disabled = Boolean(state.configSaving || state.thinkingSaving || !state.connected);
    actions.append(edit, addModel);
    item.append(actions);
    dom.providerList.append(item);
  }
}

function renderModelList() {
  dom.modelList.replaceChildren();
  const models = Array.isArray(state.config?.models) ? state.config.models : [];
  const providers = Array.isArray(state.config?.providers) ? state.config.providers : [];
  if (!models.length) {
    dom.modelList.append(node('p', 'config-empty', 'No selectable models configured.'));
  }
  for (const model of models) {
    const item = node('div', 'config-item');
    item.dataset.selected = String(dom.modelForm.dataset.original === model.id && !dom.modelForm.hidden);
    const text = node('div', 'config-item-text');
    text.append(node('span', 'config-item-title', model.name || model.id));
    const provider = providers.find((entry) => entry.id === model.provider);
    text.append(node('span', 'config-item-meta', `${model.id} · ${provider?.display_name || model.provider}${provider?.enabled === false ? ' · Provider disabled' : ''}`));
    item.append(text);
    const actions = node('div', 'config-item-actions');
    const edit = node('button', '', 'Edit');
    edit.type = 'button';
    edit.setAttribute('aria-label', `Edit model ${model.name || model.id}`);
    edit.setAttribute('aria-pressed', item.dataset.selected);
    edit.disabled = Boolean(state.configSaving || state.thinkingSaving || !state.connected);
    edit.addEventListener('click', () => editModel(model.id));
    actions.append(edit);
    item.append(actions);
    dom.modelList.append(item);
  }
  const previous = dom.modelProvider.value;
  dom.modelProvider.replaceChildren();
  for (const provider of providers) {
    const option = node('option', '', `${provider.display_name || provider.id}${provider.enabled === false ? ' (disabled)' : ''}`);
    option.value = provider.id;
    dom.modelProvider.append(option);
  }
  if (providers.some((provider) => provider.id === previous)) {
    dom.modelProvider.value = previous;
  } else if (providers.length) {
    dom.modelProvider.value = providers[0].id;
  }
  dom.modelProviderGuide.hidden = Boolean(providers.length);
  dom.saveModel.disabled = !providers.length || !state.connected || Boolean(state.configSaving);
  dom.newModel.disabled = !providers.length || !state.connected || Boolean(state.configSaving || state.thinkingSaving);
}

const PROVIDER_PRESETS = new Map([
  ['opencode-go', { name: 'OpenCode Go', endpoint: 'https://opencode.ai/inference/go/openai/v1', env: 'OPENCODE_API_KEY', hint: 'Use a key from your OpenCode Go subscription and an OpenAI-compatible model ID from its catalog.' }],
  ['deepseek', { name: 'DeepSeek', endpoint: 'https://api.deepseek.com', env: 'DEEPSEEK_API_KEY', hint: 'Use a DeepSeek API key and a model ID available to your account.' }],
  ['openai', { name: 'OpenAI', endpoint: 'https://api.openai.com/v1', env: 'OPENAI_API_KEY', hint: 'Use an OpenAI API key. A ChatGPT subscription does not include API access.' }],
  ['ollama', { name: 'Ollama', endpoint: 'http://127.0.0.1:11434/v1', env: 'OLLAMA_API_KEY', hint: 'Start Ollama on the nxa server host. Use an installed model name from ollama list. For the preset endpoint, leave the API key blank to use a local placeholder.' }],
  ['anthropic', { name: 'Anthropic', endpoint: 'https://api.anthropic.com', protocol: 'anthropic_messages', env: 'ANTHROPIC_API_KEY', hint: 'Use an Anthropic API key and the exact Claude API model ID.' }],
  ['openrouter', { name: 'OpenRouter', endpoint: 'https://openrouter.ai/api/v1', env: 'OPENROUTER_API_KEY', hint: 'Use an OpenRouter API key and the full model ID, including its provider prefix.' }],
]);

function applyProviderPreset(key) {
  const preset = PROVIDER_PRESETS.get(key);
  if ((!preset && key !== 'custom') || dom.providerForm.dataset.original
    || !resetProviderForm({ open: true })) return;
  if (!preset) return;
  const providers = state.config?.providers || [];
  const used = new Set(providers.flatMap(({ id, credential }) => [id, credential?.stored]));
  let id = key;
  for (let suffix = 2; used.has(id); suffix += 1) id = `${key}-${suffix}`;
  dom.providerForm.dataset.preset = key;
  dom.providerForm.dataset.dirty = 'true';
  dom.providerId.value = id;
  dom.providerDisplay.value = preset.name;
  dom.providerEndpoint.value = preset.endpoint;
  dom.providerProtocol.value = preset.protocol || 'chat_completions';
  dom.providerCredentialKind.value = 'stored';
  updateProviderCredentialFields();
  dom.providerPresetHint.textContent = preset.hint;
  setFormStatus(dom.providerStatus, 'Preset applied. Review the settings before saving.', 'busy');
  (key === 'ollama' ? dom.providerDefaultModel : dom.providerApiToken).focus();
}

function updateProviderCredentialFields() {
  const stored = dom.providerCredentialKind.value === 'stored';
  const preset = PROVIDER_PRESETS.get(dom.providerForm.dataset.preset);
  dom.providerCredentialName.readOnly = Boolean(stored && preset);
  dom.providerTokenField.hidden = !stored;
  dom.providerCredentialName.placeholder = stored ? 'stored-name' : 'OPENAI_API_KEY';
  dom.providerCredentialLabel.textContent = stored ? 'Local key reference' : 'Environment variable name';
  dom.providerCredentialHint.textContent = stored
    ? 'The API key is saved privately on this server, never returned to the browser. The reference is a local name, not the key itself.'
    : "Set this variable in the server's environment, not in your browser.";
  if (stored && (preset || !dom.providerCredentialName.value)) {
    dom.providerCredentialName.value = dom.providerId.value.trim();
  } else if (!stored && preset && (!dom.providerCredentialName.value
    || dom.providerCredentialName.value === dom.providerId.value.trim())) {
    dom.providerCredentialName.value = preset.env;
  }
  if (!stored) dom.providerApiToken.value = '';
}

function canLeaveEditor(form) {
  if (state.configSaving || state.thinkingSaving) return false;
  return form.dataset.dirty !== 'true' || globalThis.confirm('Discard unsaved changes in this editor?');
}

function updateConfigBusy() {
  const busy = Boolean(state.configSaving || state.thinkingSaving || !state.connected);
  dom.providerFields.disabled = dom.modelFields.disabled = busy;
  dom.newProvider.disabled = dom.cancelProvider.disabled = dom.cancelModel.disabled = busy;
  dom.newModel.disabled = busy || !state.config?.providers?.length;
  for (const list of [dom.providerList, dom.modelList]) {
    for (const button of list.querySelectorAll('button')) button.disabled = busy;
  }
  dom.providerForm.setAttribute('aria-busy', String(state.configSaving === 'provider'));
  dom.modelForm.setAttribute('aria-busy', String(state.configSaving === 'model'));
  dom.saveProvider.textContent = state.configSaving === 'provider' ? 'Saving…'
    : dom.providerForm.dataset.original ? 'Save changes' : 'Create provider';
  dom.saveModel.textContent = state.configSaving === 'model' ? 'Saving…'
    : dom.modelForm.dataset.original ? 'Save changes' : 'Create model';
}

function resetProviderForm({ open = false, force = false } = {}) {
  if (!force && !canLeaveEditor(dom.providerForm)) return false;
  dom.providerForm.hidden = !open;
  dom.providerList.hidden = open;
  dom.providerForm.dataset.dirty = 'false';
  dom.providerEditorMode.textContent = 'NEW PROVIDER';
  dom.providerEditorTitle.textContent = 'Add provider';
  dom.saveProvider.textContent = 'Create provider';
  dom.providerAdvanced.open = false;
  dom.providerForm.dataset.original = '';
  dom.providerForm.dataset.preset = '';
  dom.providerPresets.hidden = false;
  dom.providerPresetHint.textContent = 'Choose a preset to fill in connection settings, or enter them yourself.';
  dom.providerAddModel.hidden = true;
  dom.providerId.readOnly = false;
  dom.providerId.value = '';
  dom.providerDisplay.value = '';
  dom.providerAdapter.value = 'direct';
  dom.providerProtocol.value = 'chat_completions';
  dom.providerEndpoint.value = '';
  dom.providerEnabled.value = 'true';
  dom.providerCredentialKind.value = 'env';
  dom.providerCredentialName.value = '';
  dom.providerApiToken.value = '';
  dom.deleteProvider.hidden = true;
  dom.providerDeleteHint.hidden = true;
  updateProviderCredentialFields();
  dom.providerDefaultModel.value = '';
  dom.providerContextWindow.value = '';
  dom.providerTaskThinking.value = 'inherit';
  setFormStatus(dom.providerStatus, '');
  renderProviderList();
  if (open) dom.providerId.focus();
  return true;
}

function editProvider(id, { force = false } = {}) {
  const provider = state.config?.providers?.find((entry) => entry.id === id);
  if (!provider) return;
  if (!force && !canLeaveEditor(dom.providerForm)) return;
  dom.providerForm.hidden = false;
  dom.providerList.hidden = true;
  dom.providerForm.dataset.dirty = 'false';
  dom.providerEditorMode.textContent = 'EDIT PROVIDER';
  dom.providerEditorTitle.textContent = provider.display_name || provider.id;
  dom.saveProvider.textContent = 'Save changes';
  dom.providerAdvanced.open = provider.task_reasoning_effort != null;
  dom.providerForm.dataset.original = id;
  dom.providerForm.dataset.preset = '';
  dom.providerPresets.hidden = true;
  dom.providerAddModel.hidden = provider.enabled === false;
  dom.providerId.readOnly = true;
  dom.providerId.value = provider.id;
  dom.providerDisplay.value = provider.display_name || '';
  dom.providerAdapter.value = provider.adapter || 'direct';
  dom.providerProtocol.value = provider.protocol || 'chat_completions';
  dom.providerEndpoint.value = provider.endpoint || '';
  dom.providerEnabled.value = provider.enabled === false ? 'false' : 'true';
  const credential = provider.credential && typeof provider.credential === 'object'
    ? provider.credential
    : {};
  dom.providerCredentialKind.value = credential.stored ? 'stored' : 'env';
  dom.providerCredentialName.value = credential.stored || credential.env || '';
  dom.providerApiToken.value = '';
  dom.deleteProvider.hidden = false;
  const usedBy = state.config?.models?.filter((model) => model.provider === id) || [];
  dom.deleteProvider.disabled = Boolean(usedBy.length);
  dom.deleteProvider.title = usedBy.length ? `Used by: ${usedBy.map((model) => model.id).join(', ')}. Reassign these models before deleting this provider.` : 'Delete this provider';
  dom.providerDeleteHint.hidden = !usedBy.length;
  dom.providerDeleteHint.textContent = usedBy.length
    ? `Used by ${usedBy.map((model) => model.id).join(', ')}. Reassign these models in Models before deleting this provider.` : '';
  updateProviderCredentialFields();
  dom.providerDefaultModel.value = provider.default_model || '';
  dom.providerContextWindow.value = provider.context_window_tokens ?? '';
  dom.providerTaskThinking.value = provider.task_reasoning_effort ?? 'inherit';
  setFormStatus(dom.providerStatus, `Editing ${provider.display_name || provider.id}.`);
  renderProviderList();
  dom.providerDisplay.focus();
}

async function deleteProvider(id) {
  if (!id || !state.connected || state.configSaving || state.thinkingSaving) return;
  if (state.config?.models?.some((model) => model.provider === id)) {
    setFormStatus(dom.providerStatus, 'Reassign this provider’s models before deleting it.', 'error');
    return;
  }
  if (!globalThis.confirm(`Delete provider ${id}? Models that still reference it must be removed first.`)) return;
  dom.deleteProvider.disabled = true;
  state.configSaving = 'provider';
  updateControls();
  setFormStatus(dom.providerStatus, `Deleting ${id}…`, 'busy');
  try {
    const summary = await api(`/config/providers/${encodeURIComponent(id)}`, { method: 'DELETE' });
    state.config = summary;
    updateConnectionDetail();
    populateModels();
    renderConfigEditors();
    resetProviderForm({ force: true });
    setFormStatus(dom.providerStatus, `Deleted ${id}.`, 'ok');
    updateSessionDisplay();
    updateControls();
  } catch (error) {
    setFormStatus(dom.providerStatus, error.message, 'error');
    if (error instanceof ApiError && error.status === 401) markUnauthorized();
  } finally {
    state.configSaving = false;
    updateControls();
    dom.deleteProvider.disabled = false;
  }
}

function resetModelForm({ open = false, force = false } = {}) {
  if (!force && !canLeaveEditor(dom.modelForm)) return false;
  dom.modelForm.hidden = !open;
  dom.modelList.hidden = open;
  dom.modelForm.dataset.dirty = 'false';
  dom.modelEditorMode.textContent = 'NEW MODEL';
  dom.modelEditorTitle.textContent = 'Add model';
  dom.saveModel.textContent = 'Create model';
  dom.modelAdvanced.open = false;
  dom.modelForm.dataset.original = '';
  dom.deleteModel.hidden = true;
  dom.modelId.value = '';
  dom.modelName.value = '';
  dom.modelContextWindow.value = '';
  dom.modelMaxOutput.value = '';
  dom.modelTaskThinking.value = 'inherit';
  if (dom.modelProvider.options.length) dom.modelProvider.selectedIndex = 0;
  setFormStatus(dom.modelStatus, '');
  renderModelList();
  if (open) dom.modelId.focus();
  return true;
}

function editModel(id, { force = false } = {}) {
  const model = state.config?.models?.find((entry) => entry.id === id);
  if (!model) return;
  if (!force && !canLeaveEditor(dom.modelForm)) return;
  dom.modelForm.hidden = false;
  dom.modelList.hidden = true;
  dom.modelForm.dataset.dirty = 'false';
  dom.modelEditorMode.textContent = 'EDIT MODEL';
  dom.modelEditorTitle.textContent = model.name || model.id;
  dom.saveModel.textContent = 'Save changes';
  dom.modelAdvanced.open = model.context_window_tokens != null || model.max_output_tokens != null || model.task_reasoning_effort != null;
  dom.modelForm.dataset.original = id;
  dom.deleteModel.hidden = false;
  dom.modelId.value = model.id;
  if (state.config?.providers?.some((provider) => provider.id === model.provider)) {
    dom.modelProvider.value = model.provider;
  }
  dom.modelName.value = model.name === id ? '' : model.name || '';
  dom.modelContextWindow.value = model.context_window_tokens ?? '';
  dom.modelMaxOutput.value = model.max_output_tokens ?? '';
  dom.modelTaskThinking.value = model.task_reasoning_effort ?? 'inherit';
  setFormStatus(dom.modelStatus, `Editing ${model.name || model.id}.`);
  renderModelList();
  dom.modelName.focus();
}

function renderConfigEditors({ hydrateThinking = false } = {}) {
  if (hydrateThinking) dom.taskThinking.value = state.config?.task_reasoning_effort ?? 'inherit';
  renderProjectsList();
  renderSidebarTree();
  renderProviderList();
  renderModelList();
  updateProjectDisplay();
}

function populateModels() {
  const previous = state.selection ? choiceKey(state.selection) : '';
  state.choices = buildChoices(state.config);
  const sessionChoice = state.session
    ? state.choices.find((choice) =>
        choice.demo
          ? !state.sessionProvider
          : choice.provider === state.sessionProvider && choice.model === state.sessionModel)
    : null;
  let selected = state.choices.find((choice) => choiceKey(choice) === previous) || sessionChoice;
  if (state.session && !selected) {
    selected = {
      demo: !state.sessionProvider,
      provider: state.sessionProvider,
      model: state.sessionModel,
      label: state.sessionModel || 'Unknown model',
      detail: 'not in the current configuration',
    };
  }
  if (!selected) selected = state.choices[0] || null;
  state.selection = selected;

  dom.model.replaceChildren();
  state.choices.forEach((choice, index) => {
    const option = node('option', '', `${choice.label} — ${choice.detail}`);
    option.value = String(index);
    dom.model.append(option);
  });
  if (selected) {
    const index = state.choices.indexOf(selected);
    dom.model.value = String(index);
  }
  updateModelDisplay();
}

/* Saved connection */

function readSavedCredential() {
  try {
    const value = localStorage.getItem('nxa.server-token') || '';
    if (!value || TOKEN_PATTERN.test(value)) return value;
    localStorage.removeItem('nxa.server-token');
  } catch {
    // A blocked storage backend must not prevent an in-memory connection.
  }
  return '';
}

function saveCredential(value) {
  try {
    if (value) localStorage.setItem('nxa.server-token', value);
    else localStorage.removeItem('nxa.server-token');
    return true;
  } catch {
    return false;
  }
}

/* Saved session references */

const SESSION_INDEX_KEY = 'nxa.sessions';
const CURRENT_SESSION_KEY = 'nxa.current-session';

function readSessionIndex() {
  try {
    const value = JSON.parse(localStorage.getItem(SESSION_INDEX_KEY) || '{}');
    return value && typeof value === 'object' && !Array.isArray(value) ? value : {};
  } catch {
    return {};
  }
}

function writeSessionIndex(index) {
  try {
    localStorage.setItem(SESSION_INDEX_KEY, JSON.stringify(index));
  } catch {
    // The server remains authoritative when browser storage is unavailable.
  }
}

function savedSessionMeta(id) {
  const meta = readSessionIndex()[id];
  return meta && typeof meta === 'object' ? meta : null;
}

function rememberSession(id, changes = {}) {
  if (!id) return;
  const index = readSessionIndex();
  index[id] = { ...(index[id] || {}), ...changes };
  writeSessionIndex(index);
}

let desktopSelectionWrite = Promise.resolve();

function rememberCurrentSession(id) {
  try {
    if (id) localStorage.setItem(CURRENT_SESSION_KEY, id);
    else localStorage.removeItem(CURRENT_SESSION_KEY);
  } catch {
    // The saved session list remains usable without browser storage.
  }
  if (state.savedDesktopSelection) {
    const { credential, connectGeneration } = state;
    // A slow previous write must not win over a newer view or cross a
    // reconnection. Each server is tied to its own NTFS checkout.
    desktopSelectionWrite = desktopSelectionWrite.then(() => {
      if (!state.connected || state.connectGeneration !== connectGeneration) return;
      return api('/sessions/desktop-selection', {
        method: 'POST', credential, body: { session: id || null },
      });
    }).catch(() => {
      // History is independent of this optional view preference.
    });
  }
}

function lastCurrentSession() {
  try {
    return localStorage.getItem(CURRENT_SESSION_KEY) || '';
  } catch {
    return '';
  }
}

function savedSessionToOpen(restartSession) {
  return [lastCurrentSession(), restartSession].find(id => id
    && state.savedSessions.some(saved => saved.session === id));
}

/* Connection */

async function connect(candidate) {
  candidate = typeof candidate === 'string' ? candidate.trim() : '';
  if (candidate && !TOKEN_PATTERN.test(candidate)) {
    dom.connectionDetail.textContent = 'Expected exactly 64 hexadecimal characters.';
    return false;
  }
  if (state.connecting || (state.connected && anyRunningSession())) return false;

  const generation = ++state.connectGeneration;
  const previous = { connected: state.connected, credential: state.credential };
  const controller = new AbortController();
  const timeout = setTimeout(() => controller.abort(), 10_000);
  state.connecting = true;
  dom.connect.disabled = true;
  dom.connectionDetail.textContent = 'Connecting to the local server…';
  setConnectionStatus('Connecting…', 'busy');
  if (!previous.connected) setRunStatus('Connecting…', 'busy');

  try {
    const health = await api('/health', { credential: '', signal: controller.signal });
    if (health?.status !== 'ok') throw new Error('Unexpected health response.');
    const config = await api('/config', { credential: candidate, signal: controller.signal });
    let projects;
    try {
      projects = await api('/projects', { credential: candidate, signal: controller.signal });
    } catch (error) {
      if (error instanceof ApiError && error.status === 401) throw error;
      projects = { enabled: false, mode: 'unavailable', projects: [] };
    }
    if (generation !== state.connectGeneration) return false;

    state.connected = true;
    state.credential = candidate;
    state.config = config;
    dom.serverVersion.textContent = typeof config.version === 'string' ? config.version : 'Not reported';
    state.projects = projects;
    populateModels();
    populateProjects();
    renderSidebarTree();
    renderConfigEditors({ hydrateThinking: true });
    dom.token.value = '';
    setConnectionStatus('Connected', 'ok');
    updateConnectionDetail();
    clearServerDown();
    startConnectionWatch();
    if (!saveCredential(candidate)) {
      dom.connectionDetail.textContent += ' Browser storage is unavailable; this connection will not be remembered.';
    }

    updateSessionDisplay();
    updateControls();
    const restartSession = await refreshSavedSessions();
    await resumeIfNeeded();
    const last = savedSessionToOpen(restartSession);
    if (!state.session && last) {
      // Let connect() finish clearing `state.connecting` before restoring.
      setTimeout(() => {
        if (state.connected && generation === state.connectGeneration && !state.session) {
          void openSavedSession(last);
        }
      }, 0);
    }
    return true;
  } catch (error) {
    if (generation !== state.connectGeneration) return false;
    state.connected = previous.connected;
    state.credential = previous.credential;
    if (!previous.connected) {
      dom.model.replaceChildren();
      state.selection = null;
      updateModelDisplay();
    }
    if (previous.connected) {
      setConnectionStatus('Connected', 'ok');
      dom.connectionDetail.textContent = 'The new connection attempt failed; the previous connection is still active.';
    } else if (error instanceof ApiError && error.status === 401) {
      if (readSavedCredential() === candidate) saveCredential('');
      setConnectionStatus('Authentication required', 'error');
      dom.connectionDetail.textContent = state.desktopLogin
        ? 'Your desktop sign-in is no longer valid.'
        : 'Authentication required. Enter the server bearer token.';
      setRunStatus('Authentication required', 'error');
    } else if (error instanceof ApiError) {
      setConnectionStatus('Connection failed', 'error');
      dom.connectionDetail.textContent = error.message;
      setRunStatus('Connection failed', 'error');
    } else if (error.name === 'AbortError') {
      setConnectionStatus('Connection timed out', 'error');
      dom.connectionDetail.textContent = 'The local server did not answer in time.';
      setRunStatus('Connection timed out', 'error');
    } else {
      setConnectionStatus('Server unreachable', 'error');
      dom.connectionDetail.textContent = 'Server unreachable. Check that nxa-server is running.';
      setRunStatus('Server unreachable', 'error');
    }
    updateControls();
    return false;
  } finally {
    clearTimeout(timeout);
    if (generation === state.connectGeneration) {
      state.connecting = false;
      if (state.connected) {
        if (!state.healthWatching) startConnectionWatch();
      } else {
        stopConnectionWatch();
      }
      updateControls();
      if (state.connected && state.savedView && !currentSavedView(state.savedView)) {
        void openSavedSession(state.savedView.id);
      }
    }
  }
}

function disconnect() {
  if (anyRunningSession() || state.submitting || state.connecting) return;
  stopConnectionWatch();
  stopAllSessionStreams();
  state.parkedSessions.clear();
  clearSavedView({ keepSelection: true });
  state.connectGeneration += 1;
  state.connected = false;
  state.credential = '';
  state.serverDown = false;
  state.savedPersistence = false;
  state.savedSessions = [];
  removeNotice('server-unreachable');
  const forgotten = saveCredential('');
  setConnectionStatus('Not connected', '');
  setRunStatus('Not connected', '');
  dom.connectionDetail.textContent = forgotten
    ? 'Disconnected. The saved server token has been removed from this browser.'
    : 'Disconnected. Browser storage could not be cleared; clear this site\'s data in your browser to forget the token.';
  renderSidebarTree();
  updateControls();
}

/* Session and controls */

function currentSessionStateLabel() {
  return state.inFlightUnknown
    ? 'Unknown'
    : state.active
      ? state.cancelling ? 'Cancelling' : state.pendingApprovalSeen ? 'Awaiting approval' : 'Running'
      : state.runTerminal ? selectedOutcome(state.lastOutcome) : 'Ready';
}

function syncCurrentSessionTree() {
  for (const item of dom.sidebarTree.querySelectorAll('.tree-session')) {
    if (item.dataset.session !== state.session) continue;
    item.dataset.state = state.active ? 'active' : 'current';
    const [open] = item.children;
    updateSessionTreeLabel(open, state.sessionTitle || open.children[0].textContent,
      `${describeModelLabel()} · ${currentSessionStateLabel()}`);
    updateSessionTreeAction(item, sessionSwitchLocked() || Boolean(state.projectSaving));
  }
}

function sessionSwitchLocked() {
  return Boolean(state.submitting || state.connecting || state.inFlightUnknown
    || state.cancelInFlight || state.deciding || state.askingAside);
}

function anyRunningSession() {
  return state.active || [...(state.parkedSessions?.values() || [])]
    .some(view => view.activity !== 'completed');
}

function sessionDeleteLocked(id) {
  const parked = state.parkedSessions?.get(id);
  return Boolean((id === state.session && (state.active || state.inFlightUnknown))
    || state.inboxFollowers?.has(id)
    || (parked && (parked.activity !== 'completed' || state.sessionStreams?.has(id) || parked.inbox?.items?.length))
    || savedRestorePending(id));
}

function updateProjectTreeState() {
  let projectId = state.session ? (state.sessionProjectId || '') : null;
  if (projectId && !state.projectChoices.some((choice) => choice.id === projectId)) projectId = '';
  for (const section of dom.sidebarTree.querySelectorAll('.tree-project')) {
    const [row] = section.querySelectorAll('.tree-project-row');
    if (!row) continue;
    const id = section.dataset.project || '';
    row.dataset.state = state.session
      ? id === projectId ? 'current' : 'idle'
      : id === (state.projectSelection?.id || '') ? 'selected' : 'idle';
  }
}

function updateSessionDisplay() {
  syncCurrentSessionTree();
  updateProjectTreeState();
  dom.conversationTitle.textContent = state.sessionTitle || 'New conversation';
}

function updateComposerActivity() {
  const running = state.connected && !state.inFlightUnknown
    && (state.submitting || (state.active && !state.runTerminal));
  dom.composer.dataset.activity = running ? 'running' : 'idle';
  dom.composerActivity.hidden = !running;
}

async function refreshSavedSessions() {
  let restartSession = '';
  if (!state.connected) {
    state.savedPersistence = false;
    state.savedDesktopSelection = false;
    state.savedSessions = [];
    renderSidebarTree();
    return;
  }
  try {
    const reply = await api('/sessions');
    state.savedPersistence = reply?.enabled === true;
    state.savedProjectBindings = reply?.project_bindings === true;
    state.savedSessions = Array.isArray(reply?.sessions) ? reply.sessions : [];
    state.savedDesktopSelection = Boolean(reply && Object.hasOwn(reply, 'last_session'));
    restartSession = typeof reply?.last_session === 'string' ? reply.last_session : '';
    trimCompletedSessionViews();
  } catch (error) {
    state.savedPersistence = false;
    state.savedDesktopSelection = false;
    state.savedProjectBindings = false;
    state.savedSessions = [];
    if (error instanceof ApiError && error.status === 401) markUnauthorized();
  }
  renderSidebarTree();
  return restartSession;
}

async function deleteSavedSession(id) {
  if (!state.connected || sessionSwitchLocked() || state.historyLoading || sessionDeleteLocked(id)) return;
  if (!window.confirm('Delete this saved session? This cannot be undone.')) return;
  try {
    await api(`/sessions/${encodeURIComponent(id)}`, { method: 'DELETE' });
    const index = readSessionIndex();
    delete index[id];
    writeSessionIndex(index);
    state.parkedSessions.delete(id);
    if (state.session === id) startNewSession({ force: true });
    await refreshSavedSessions();
  } catch (error) {
    if (error instanceof ApiError && error.status === 401) markUnauthorized();
    else addNotice('error', `Could not delete the saved session: ${error.message}`, 'delete-session-failed');
  }
}

async function loadSessionHistory(view) {
  const history = await loadHistoryPreview(`${view.path}/history`, view.historyOptions);
  if (!currentSavedView(view)) return;
  const section = node('div', 'saved-history');
  const content = node('div', 'saved-history');
  const more = node('button', 'history-more', 'Load earlier history');
  more.type = 'button';
  more.hidden = history.cursor <= 1;
  section.append(more, content);
  Object.assign(view, { history, section, content, more });
  renderSavedHistory(view);
  if (content.childElementCount || !more.hidden) dom.conversation.prepend(section);
  dom.conversation.hidden = !dom.conversation.childElementCount;
  dom.welcome.hidden = !dom.conversation.hidden;
  state.pinned = true;
  scrollToBottomSoon();
  view.scrollTop = dom.main.scrollTop;
  more.addEventListener('click', () => void loadEarlierSavedHistory(view));
}

function renderSavedHistory(view) {
  const { content, history, recoveredRun } = view;
  // The event stream may already have delivered events to the old page.
  // Keep committed source items when reattaching after a Windows refresh.
  view.historyExcludesRun = view.keepRecordedHistory ? undefined : recoveredRun?.run;
  view.historyImagesReady = view.restoreState === 'ready';
  renderHistory(view.historyExcludesRun
    ? history.items.filter(item => item.run !== view.historyExcludesRun) : history.items, content);
}

async function loadEarlierSavedHistory(view) {
  if (!currentSavedView(view) || !view.section?.isConnected || view.more.disabled || view.history.cursor <= 1) return;
  const { history, content, more } = view;
  more.disabled = true;
  view.olderFailed = false;
  more.textContent = 'Loading earlier history…';
  try {
    const page = await loadHistoryPage(`${view.path}/history`, history.cursor, view.historyOptions);
    if (!currentSavedView(view)) return;
    const top = dom.main.getBoundingClientRect().top;
    const anchor = [...content.children].find(element => element.getBoundingClientRect().bottom >= top);
    const position = anchor?.getBoundingClientRect().top;
    history.items = mergeHistoryItems(history.items, page.items);
    history.cursor = page.cursor;
    state.pinned = false;
    renderSavedHistory(view);
    more.hidden = history.cursor <= 1;
    more.textContent = 'Load earlier history';
    const replacement = anchor && [...content.children].find(element =>
      element.dataset.historySequence === anchor.dataset.historySequence
      || (element.dataset.historySequenceEnd
        && Number(element.dataset.historySequence) <= Number(anchor.dataset.historySequence)
        && Number(element.dataset.historySequenceEnd) >= Number(anchor.dataset.historySequence)));
    if (replacement) dom.main.scrollTop += replacement.getBoundingClientRect().top - position;
    view.scrollTop = dom.main.scrollTop;
    updateJumpLatest();
  } catch (error) {
    if (!currentSavedView(view)) return;
    if (error?.status === 401) markUnauthorized();
    else {
      view.olderFailed = true;
      more.textContent = 'Could not load earlier history. Retry';
    }
  } finally {
    more.disabled = false;
  }
}

function maybeLoadEarlierSavedHistory(scrollTop, upward = false) {
  const view = state.savedView;
  if (!view?.history) return;
  const movedUp = upward || scrollTop < view.scrollTop;
  view.scrollTop = scrollTop;
  if (movedUp && scrollTop <= 120 && !view.olderFailed) void loadEarlierSavedHistory(view);
}

function loadHistoryPreview(path, options) {
  return loadHistoryPage(path, 'latest', options);
}

async function loadHistoryPage(path, before, options) {
  const reply = await api(`${path}?before=${before}&limit=100`, options);
  if (!Array.isArray(reply?.items) || !Number.isSafeInteger(reply.next_before) || reply.next_before < 1
    || (before !== 'latest' && reply.next_before >= before)) {
    throw new Error('Invalid history pagination response.');
  }
  return { items: reply.items, cursor: reply.next_before };
}

function mergeHistoryItems(...pages) {
  return [...new Map(pages.flat().map(item => [item.sequence, item])).values()]
    .sort((left, right) => left.sequence - right.sequence);
}

function renderHistoricalAssistant(text) {
  const article = node('article', 'message assistant');
  if (continuesAssistantReply()) article.dataset.continued = 'true';
  const head = node('div', 'message-head');
  head.append(node('span', 'message-author', 'NXA'));
  const body = node('div', 'message-body');
  const prose = node('div', 'prose');
  renderMarkdown(prose, text, state.session);
  body.append(prose);
  article.append(head, body);
  appendNode(article);
}

// A helper result delivered at a model boundary or as a follow-up. The text is
// untrusted model output, rendered only through the DOM-building Markdown path.
function renderChildCompletion(item) {
  const status = typeof item.status === 'string' ? item.status : 'unknown';
  const job = typeof item.job_id === 'string' ? item.job_id : '';
  const known = job ? state.delegateJobs.get(job) : null;
  // An adopted follow-up and its own event can both report the same job.
  if (known?.shown) return;
  if (job) {
    if (known?.response) updateHelperResponse(known, status, item.text, item.truncated === true);
    state.delegateJobs.set(job, Object.assign(known || {}, { state: status, shown: true }));
  }
  const result = node('details', 'helper-card');
  result.dataset.status = status;
  const summary = node('summary');
  summary.append(node('span', 'helper-card-icon'));
  summary.append(node('span', 'helper-card-title', known?.task
    ? `${delegateRoleLabel(known.role)} · ${known.task}`
    : `Helper result${job ? ` · ${shortJob(job)}` : ''}`));
  summary.append(node('span', 'helper-card-status', delegateStatusLabel(status)));
  result.append(summary);
  const body = node('div', 'helper-card-body');
  if (typeof item.text === 'string' && item.text) {
    const prose = node('div', 'prose');
    renderMarkdown(prose, item.text);
    body.append(prose);
  } else {
    body.append(node('p', 'tool-note', 'The result was delivered to the agent. Its text is available in saved history.'));
  }
  const facts = [];
  const usage = delegateUsageText(item.input_tokens, item.output_tokens);
  if (usage) facts.push(usage);
  if (item.truncated === true) facts.push('Result truncated');
  if (facts.length) body.append(node('div', 'tool-meta', facts.join(' · ')));
  result.append(body);
  appendNode(result);
  renderHelperStatus();
}

function renderHistory(items, target) {
  flushText();
  const { tools, delegateJobs } = state;
  state.tools = new Map();
  state.delegateJobs = new Map();
  target.replaceChildren();
  state.historyRender = { target, sequence: 0 };
  try {
    renderHistoryItems(items);
  } finally {
    state.historyRender = null;
    state.tools = tools;
    state.delegateJobs = delegateJobs;
  }
}

function renderHistoryItems(items) {
  for (const item of items) {
    if (!item || typeof item.kind !== 'string') continue;
    state.historyRender.sequence = item.sequence;
    state.historyRender.run = item.run;
    if (item.kind === 'user' && typeof item.text === 'string') {
      appendUserMessage(item.text);
    } else if (item.kind === 'assistant' && typeof item.text === 'string') {
      renderHistoricalAssistant(item.text);
    } else if (item.kind === 'child-completion' && typeof item.text === 'string') {
      renderChildCompletion(item);
    } else if (item.kind === 'tool-call' && typeof item.call === 'string') {
      startTool({
        call: item.call,
        tool: typeof item.tool === 'string' ? item.tool : 'tool',
        args_preview: `${item.tool} ${typeof item.args === 'string' ? item.args : ''}`,
      });
    } else if (item.kind === 'tool-result' && typeof item.call === 'string') {
      if (!state.tools.has(item.call)) {
        startTool({ call: item.call, tool: typeof item.tool === 'string' ? item.tool : 'tool' });
      }
      finishTool({
        call: item.call,
        outcome: {
          status: item.status,
          content: item.content,
          effect: item.effect,
          evidence: item.evidence,
          truncated: item.truncated === true,
        },
      });
    } else if (item.kind === 'tool-denied' && typeof item.call === 'string') {
      startTool({ call: item.call, tool: typeof item.tool === 'string' ? item.tool : 'tool' });
      finishTool({
        call: item.call,
        outcome: { status: 'Denied', content: 'Denied by policy', effect: 'NotStarted', evidence: 'HostObserved' },
      });
    }
  }
  markUnfinishedTools();
}

function currentSavedView(view) {
  return state.savedView === view && state.session === view.id && state.connected
    && !view.historyController.signal.aborted && state.credential === view.credential;
}

function savedRestorePending(id) {
  return Boolean(id && (state.savedRestore?.view.id === id
    || (state.savedView?.id === id && state.savedView.restoreState === 'pending')));
}

function clearSavedView({ keepSelection = false } = {}) {
  const view = state.savedView;
  if (!keepSelection) state.savedView = null;
  state.historyLoading = false;
  if (view?.timer != null) clearTimeout(view.timer);
  view?.historyController.abort();
}

function scheduleSavedRestore(view) {
  view.restoreState = 'pending';
  view.restoreError = null;
  const job = state.savedRestore;
  if (job?.view.id === view.id && job.view.generation === view.generation
      && job.view.credential === view.credential && job.binding === JSON.stringify(view.body)) {
    job.view = view;
    return;
  }
  // Don't abort a restore POST: closing fetch would not stop server-side work.
  // A single slot plus the current view bounds work during rapid switching.
  view.timer = setTimeout(() => {
    view.timer = null;
    startSavedRestore();
  }, 200);
}

function startSavedRestore() {
  const view = state.savedView;
  if (state.savedRestore || !view || !currentSavedView(view)
      || view.restoreState !== 'pending' || view.timer != null) return;
  const job = { view, binding: JSON.stringify(view.body) };
  state.savedRestore = job;
  void restoreSavedView(job);
}

async function restoreSavedView(job) {
  const { view: requested } = job;
  const options = { credential: requested.credential };
  try {
    const reply = await api(`${requested.path}/restore`, { ...options, method: 'POST', body: requested.body });
    if (reply?.session !== requested.id) throw new Error('Server returned an unexpected session identity.');
    if (!currentSavedView(job.view)) return;
    let inbox = null;
    try {
      inbox = await api(`${requested.path}/inbox`, options);
    } catch (error) {
      if (error?.status === 401) throw error;
    }
    const { view } = job;
    if (!currentSavedView(view)) return;
    if (Object.hasOwn(reply, 'project')) {
      state.sessionProjectId = reply.project ?? null;
      const project = state.projectChoices.find(entry => entry.id === state.sessionProjectId);
      if (project) state.projectSelection = project;
      ensureProjectExpanded(state.sessionProjectId || '');
    }
    state.sessionDelegationActive = typeof reply.delegation === 'boolean' ? reply.delegation : null;
    state.sessionWritableHelpers = reply.writable_helpers === true;
    rememberSession(view.id, {
      title: state.sessionTitle,
      provider: state.sessionProvider,
      model: state.sessionModel,
      project: state.sessionProjectId,
    });
    view.inbox = inbox;
    view.recoveredRun = inbox?.recent?.find(item => item.run === inbox.active_run);
    view.restoreState = 'ready';
    finishSavedRestore(view);
  } catch (error) {
    const { view } = job;
    if (!currentSavedView(view)) return;
    if (error?.status === 401) markUnauthorized();
    else {
      view.restoreState = 'failed';
      view.restoreError = error instanceof ApiError ? error.message : 'Check the server connection and try again.';
      if (view.waitingToSend) showSavedRestoreError(view);
    }
  } finally {
    state.savedRestore = null;
    startSavedRestore();
    updateControls();
  }
}

function finishSavedRestore(view) {
  if (view.restoreState !== 'ready' || state.historyLoading || view.historyFailed) return;
  renderPromptInbox(view.inbox);
  if (view.recoveredRun && !state.active) {
    if (!view.keepRecordedHistory && view.historyExcludesRun !== view.recoveredRun.run
      && view.history?.items.some(item => item.run === view.recoveredRun.run)) renderSavedHistory(view);
    const active = view.recoveredRun;
    const hasRecordedInput = view.keepRecordedHistory
      && view.history?.items.some(item => item.run === active.run && item.kind === 'user');
    startDisplayingRun(active.run, hasRecordedInput ? null : active.input, inboxImageRetry(active));
  } else if (view.waitingToSend) {
    setRunStatus('Ready to send', 'ok');
  }
  view.waitingToSend = false;
  if (!view.historyImagesReady) {
    for (const prose of view.content?.querySelectorAll('.prose') || []) {
      observeProjectImages(prose, view.id);
    }
  }
  updateSessionDisplay();
}

function showSavedRestoreError(view) {
  view.waitingToSend = true;
  setRunStatus('Could not prepare session', 'error');
  addNotice('error', `Could not prepare the session: ${view.restoreError}`, 'restore-session-failed', {
    label: 'Retry',
    run: () => {
      if (!currentSavedView(view) || view.restoreState !== 'failed') return;
      scheduleSavedRestore(view);
      savedSessionCanSend();
    },
  });
}

function savedSessionCanSend() {
  const view = state.savedView;
  if (!view || state.session !== view.id) return true;
  if (!currentSavedView(view)) {
    setRunStatus('Reopen the session before sending', 'error');
    return false;
  }
  if (view.needsModel) {
    setRunStatus('Select a model to continue this session', 'warning');
    return false;
  }
  if (view.restoreState === 'failed') {
    showSavedRestoreError(view);
    return false;
  }
  if (view.historyFailed) {
    showSavedHistoryError(view);
    return false;
  }
  if (view.restoreState !== 'ready' || state.historyLoading) {
    view.waitingToSend = true;
    setRunStatus(view.restoreState === 'ready' ? 'Loading history…' : 'Preparing model…', 'busy');
    return false;
  }
  return true;
}

function showSavedHistoryError(view) {
  setRunStatus('History unavailable', 'error');
  addNotice('error', 'Could not load saved history.', 'history-load-failed', {
    label: 'Retry',
    run: () => {
      if (currentSavedView(view) && view.historyFailed) return loadLatestSavedHistory(view);
    },
  });
}

async function loadLatestSavedHistory(view) {
  view.historyFailed = false;
  state.historyLoading = true;
  setRunStatus('Loading history…', 'busy');
  updateControls();
  try {
    await loadSessionHistory(view);
  } catch (error) {
    if (!currentSavedView(view)) return;
    if (error instanceof ApiError && error.status === 401) markUnauthorized();
    else {
      view.historyFailed = true;
      showSavedHistoryError(view);
    }
  } finally {
    if (currentSavedView(view)) {
      state.historyLoading = false;
      if (!view.historyFailed) {
        if (view.needsModel) setRunStatus('Select a model to continue this session', 'warning');
        else if (!view.waitingToSend) setRunStatus('Ready', 'ok');
        else if (view.restoreState !== 'ready') savedSessionCanSend();
      }
      finishSavedRestore(view);
      updateControls();
    }
  }
}

async function openSavedSession(id) {
  if (!state.connected || !id || sessionSwitchLocked() || state.projectSaving) return;
  const switching = state.session !== id;
  if (!switching && (!state.savedView || currentSavedView(state.savedView))) return;
  const parked = state.parkedSessions?.get(id);
  if (switching && !canParkCurrentSession() && (state.attachmentDraft?.length || (parked && dom.message.value.trim()))
    && !window.confirm('Switch sessions and discard the unsent draft?')) return;
  if (parked) {
    leaveCurrentSession();
    showParkedSession(id, parked);
    return;
  }
  const meta = savedSessionMeta(id) || {};
  const listed = state.savedSessions.find((saved) => saved.session === id);
  let choice = state.selection;
  let needsModel = false;
  if (meta.provider && meta.model) {
    choice = state.choices.find((entry) => !entry.demo
      && entry.provider === meta.provider && entry.model === meta.model) || choice;
  }
  const nativeHistory = state.projects?.mode === 'windows-beta';
  if (nativeHistory) {
    const binding = listed && Object.hasOwn(listed, 'provider') ? listed : meta;
    choice = state.choices.find((entry) => entry.provider === binding.provider && entry.model === binding.model);
    if (!choice && listed === binding) {
      // Reattach to an existing runtime even if its model was edited or
      // deleted. No new provider binding or tool grant is created.
      choice = { provider: binding.provider, model: binding.model, demo: !binding.provider };
    }
    needsModel = !choice;
  }
  const serverBound = listed && Object.hasOwn(listed, 'project');
  const storedProject = serverBound ? listed.project : state.embedded ? null : meta.project;
  let project = null;
  if (state.projects?.enabled) {
    project = typeof storedProject === 'string'
      ? state.projectChoices.find((entry) => entry.id === storedProject) || null
      : null;
    if ((storedProject && !project) || (state.savedProjectBindings && !serverBound && !project)) {
      addNotice('warning', 'This session has no available project assignment. Import its assignment from the original browser before reopening it.', 'saved-project-unavailable');
      return;
    }
  }
  const body = {};
  if (choice && !choice.demo) {
    body.provider = choice.provider;
    body.model = choice.model;
  }
  if (state.projects?.enabled && project) body.project = project.id;
  if (nativeHistory && typeof listed?.delegation_requested === 'boolean') {
    if (!listed.delegation_requested) body.delegation = false;
  } else if (state.teamwork === false) body.delegation = false;
  leaveCurrentSession();
  projectImageObserver?.disconnect();
  state.session = id;
  renderPromptInbox(null);
  if (switching && state.attachmentDraft?.length) clearDraftAttachments();
  state.sessionProvider = body.provider || null;
  state.sessionModel = body.model || null;
  state.sessionProjectId = project?.id || null;
  state.sessionDelegation = body.delegation !== false;
  state.sessionDelegationActive = null;
  state.sessionWritableHelpers = false;
  state.context = null;
  state.selection = choice || state.selection;
  populateModels();
  if (project) state.projectSelection = project;
  ensureProjectExpanded(state.sessionProjectId || '');
  state.sessionTitle = plainTitle(typeof meta.title === 'string' ? meta.title : listed?.title) || 'Saved session';
  rememberCurrentSession(id);
  const historyController = new AbortController();
  const view = {
    id, path: `/sessions/${encodeURIComponent(id)}`, body, needsModel, keepRecordedHistory: nativeHistory,
    generation: state.connectGeneration, credential: state.credential,
    historyController, historyOptions: { credential: state.credential, signal: historyController.signal },
  };
  state.savedView = view;
  dom.conversation.replaceChildren();
  dom.conversation.hidden = true;
  dom.welcome.hidden = true;
  dom.main.scrollTop = 0;
  if (needsModel) {
    state.selection = null;
    updateModelDisplay();
  } else scheduleSavedRestore(view);
  renderSidebarTree();
  updateSessionDisplay();
  await loadLatestSavedHistory(view);
}

function updateControls() {
  updateComposerActivity();
  updateConfigBusy();
  updateProjectFormControls();
  dom.main.setAttribute('aria-busy', String(state.historyLoading));
  const connected = state.connected;
  const busy = state.active || state.submitting || state.connecting;
  const blocked = state.inFlightUnknown;
  const canNewSession = connected && !sessionSwitchLocked();

  dom.newSession.disabled = !canNewSession;
  dom.newSessionMobile.disabled = !canNewSession;
  dom.message.disabled = !connected || blocked;
  if (dom.attachFile) {
    dom.attachFile.disabled = dom.message.disabled || state.submitting || !state.selection || state.selection.demo;
  }
  dom.send.disabled = !connected || state.submitting || state.connecting || state.projectSaving
    || blocked || (!state.session && !state.selection)
    || (!dom.message.value.trim() && !state.attachmentDraft?.length);
  const sendLabel = state.active || state.inbox?.items?.length ? 'Queue' : 'Send';
  dom.send.setAttribute('aria-label', sendLabel);
  dom.send.title = state.active ? 'Queue for after the current run' : sendLabel;
  if (dom.steerRun) {
    dom.steerRun.hidden = !state.active;
    dom.steerRun.disabled = dom.send.disabled || !state.run || state.cancelRequested || Boolean(state.skillDraft);
  }
  const projectEnabled = Boolean(state.projects?.enabled);
  if (dom.previewProjectImport) {
    dom.previewProjectImport.hidden = state.embedded || !connected || !projectEnabled || !state.savedProjectBindings;
  }
  dom.model.disabled = !connected || state.connecting || state.historyLoading || state.submitting || blocked;
  // The native select is the data source; the composer shows the model menu trigger.
  dom.model.hidden = true;
  dom.model.title = 'Model for the next task; active runs keep their current model';
  dom.modelTrigger.disabled = !connected || state.connecting || state.historyLoading;
  dom.modelLabel.hidden = true;
  dom.project.disabled = !connected || busy || Boolean(state.session) || !projectEnabled;
  dom.project.hidden = Boolean(state.session) || !projectEnabled;
  dom.projectLabel.hidden = !state.session || !projectEnabled;
  dom.composerProject.hidden = !projectEnabled;
  dom.cancel.hidden = !state.active;
  dom.cancel.disabled = !connected || !state.active || state.cancelling || state.cancelRequested || !state.run;
  dom.cancel.title = state.cancelling || state.cancelRequested ? 'Cancelling…' : 'Cancel run';
  dom.connect.disabled = state.connecting || (connected && anyRunningSession());
  dom.disconnect.disabled = !connected || busy || anyRunningSession() || state.projectPicking || state.projectSaving;
  dom.taskThinking.disabled = !connected || state.thinkingSaving || Boolean(state.configSaving);
  dom.saveThinking.disabled = !connected || state.thinkingSaving || Boolean(state.configSaving);
  dom.message.placeholder = !connected
    ? 'Connect to start a task…'
    : blocked
      ? 'Resolve the previous submission first…'
      : state.active
        ? 'A run is active. Send to queue the next task, or Steer to redirect it…'
        : 'Message or run a task · / commands · @ project files';
  const savedBusy = sessionSwitchLocked() || Boolean(state.projectSaving);
  for (const button of dom.sidebarTree.querySelectorAll('.tree-session-open')) {
    button.disabled = savedBusy;
  }
  for (const button of dom.sidebarTree.querySelectorAll('.tree-session-delete')) {
    button.disabled = savedBusy || state.historyLoading || sessionDeleteLocked(button.dataset?.session);
  }
  for (const record of state.approvals.values()) {
    const available = connected && !record.attempted && !state.runTerminal;
    record.approve.disabled = !available;
    if (record.approveRun) record.approveRun.disabled = !available;
    if (record.approveSession) record.approveSession.disabled = !available;
    record.deny.disabled = !available;
    record.actions.hidden = record.attempted || state.runTerminal;
    if (!available && !record.attempted && !connected && !state.runTerminal && !record.result.textContent) {
      record.result.textContent = 'Reconnect before deciding.';
    } else if (available && record.result.textContent === 'Reconnect before deciding.') {
      record.result.textContent = '';
    }
  }
  updateModelDisplay();
  updateProjectDisplay();
  updateSidebarProjectControls();
}

function resetRunState() {
  state.imageRetry = null;
  state.run = null;
  state.active = false;
  state.cancelling = false;
  state.cancelRequested = false;
  state.inFlightUnknown = false;
  state.runTerminal = false;
  state.streaming = false;
  state.lastSeq = null;
  state.lastOutcome = null;
  state.lastUsage = null;
  state.pendingApprovalSeen = false;
  for (const record of state.assistantItems.values()) {
    if (record.renderTimer) clearTimeout(record.renderTimer);
  }
  state.assistantItems.clear();
  state.reasoningItems.clear();
  state.tools.clear();
  state.approvals.clear();
  state.noticeKeys.clear();
  state.notices.clear();
  for (const [id, job] of state.delegateJobs) {
    if (job.state !== 'running') state.delegateJobs.delete(id);
  }
}

// Run rendering and composer state belong to the visible view. Park their
// existing nodes and state together; the independently owned stream can keep
// receiving events while the DOM is detached.
const PARKED_SESSION_FIELDS = [
  'session', 'sessionTitle', 'sessionProvider', 'sessionModel', 'sessionProjectId',
  'sessionDelegation', 'sessionDelegationActive', 'sessionWritableHelpers', 'selection', 'savedView',
  'run', 'active', 'runTerminal', 'inFlightUnknown', 'cancelRequested',
  'lastSeq', 'lastOutcome', 'lastUsage', 'context', 'inbox', 'imageRetry',
  'assistantItems', 'reasoningItems', 'tools', 'approvals', 'pendingApprovalSeen',
  'noticeKeys', 'notices', 'delegateJobs', 'pinned', 'attachmentDraft',
  'attachmentDraftId', 'skillDraft', 'readOnlyNextTask',
];
const MAX_PARKED_EVENT_CHARS = 4 * MAX_SSE_FRAME_CHARS;
const MAX_REVISITABLE_COMPLETED_SESSIONS = 8;

function canParkCurrentSession() {
  return Boolean(state.session && (state.active || state.sessionStreams?.has(state.session)
    || state.inboxFollowers?.has(state.session)
    || state.inbox?.items?.length || state.inbox?.pending_child_results));
}

function trimCompletedSessionViews() {
  const saved = new Set(state.savedSessions.map(entry => entry.session));
  const replaceable = [...state.parkedSessions].filter(([id, view]) =>
    saved.has(id) && view.activity === 'completed' && !view.draft
    && !view.fields.attachmentDraft?.length && !view.fields.skillDraft
    && !state.sessionStreams.has(id) && !state.inboxFollowers.has(id)
    && !view.inbox?.items?.length && !view.inbox?.pending_child_results);
  for (const [id, view] of replaceable.slice(0, Math.max(0, replaceable.length - MAX_REVISITABLE_COMPLETED_SESSIONS))) {
    view.fields.savedView?.historyController.abort();
    state.parkedSessions.delete(id);
  }
}

function leaveCurrentSession() {
  state.sessionViewGeneration += 1;
  state.allowHelperEditsNextTask = false;
  flushText();
  if (canParkCurrentSession()) {
    for (const record of state.assistantItems.values()) {
      if (record.renderTimer) renderAssistant(record, false);
    }
    const fields = Object.fromEntries(PARKED_SESSION_FIELDS.map(key => [key, state[key]]));
    const approvals = new Set([...state.approvals.values()]
      .filter(record => !record.settled && !record.root.dataset.decision).map(record => record.call));
    const activity = state.active
      ? !state.sessionStreams.has(state.session) ? 'interrupted' : approvals.size ? 'approval' : 'active'
      : state.runTerminal ? 'completed' : 'queued';
    const view = {
      fields, nodes: [...dom.conversation.childNodes], scrollTop: dom.main.scrollTop,
      draft: dom.message.value, status: [dom.runStatus.textContent, dom.runStatus.dataset.state],
      run: state.run, lastSeq: state.lastSeq, approvals, inbox: state.inbox, outcome: state.lastOutcome,
      activity,
      events: [], eventChars: 0, pendingApprovalEvents: new Map(), transcriptTruncated: false,
    };
    state.parkedSessions.set(state.session, view);
    // Resetting the foreground must not clear the parked collections.
    for (const key of ['assistantItems', 'reasoningItems', 'tools', 'approvals', 'notices', 'delegateJobs']) {
      state[key] = new Map();
    }
    state.noticeKeys = new Set();
    state.savedView = null;
    state.historyLoading = false;
    dom.message.value = '';
    if (state.attachmentDraft?.length) clearDraftAttachments();
    if (state.skillDraft) selectDraftSkill(null);
    state.readOnlyNextTask = false;
  } else {
    clearSavedView();
    stopStream();
  }
  resetRunState();
}

function showParkedSession(id, view) {
  state.parkedSessions.delete(id);
  Object.assign(state, view.fields);
  state.streaming = state.sessionStreams.get(id)?.receiving === true;
  dom.conversation.replaceChildren(...view.nodes);
  dom.conversation.hidden = !dom.conversation.childElementCount;
  dom.welcome.hidden = !dom.conversation.hidden;
  dom.message.value = view.draft;
  renderDraftAttachments();
  selectDraftSkill(state.skillDraft);
  setRunStatus(...view.status);
  state.replayingSession = true;
  try {
    for (const entry of view.events) {
      if (entry.start) {
        startDisplayingRun(entry.start.run, entry.start.input, inboxImageRetry(entry.start));
        if (entry.start.kind === 'child-completion') renderChildCompletion(entry.start);
      } else handleEvent(entry.event);
    }
    for (const event of view.pendingApprovalEvents.values()) handleEvent(event);
    state.lastSeq = view.lastSeq;
    if (view.transcriptTruncated) {
      addNotice('warning', 'Some transcript content was omitted while this conversation was in the background.',
        'background-transcript-truncated');
    }
  } finally {
    state.replayingSession = false;
  }
  for (const helper of state.delegateJobs.values()) {
    if (helper.response) void watchHelperResponse(helper);
  }
  state.streaming = state.sessionStreams.get(id)?.receiving === true;
  renderPromptInbox(view.inbox);
  populateModels();
  const project = state.projectChoices.find(entry => entry.id === state.sessionProjectId);
  if (project) state.projectSelection = project;
  ensureProjectExpanded(state.sessionProjectId || '');
  rememberCurrentSession(id);
  renderSidebarTree();
  updateSessionDisplay();
  updateControls();
  if (state.pinned) scrollToBottomSoon();
  else dom.main.scrollTop = view.scrollTop;
  for (const prose of dom.conversation.querySelectorAll('.prose')) observeProjectImages(prose, id);
  if (!state.sessionStreams.has(id)) {
    if (state.active) {
      void handleStreamFailure(view.streamError || new Error('The event stream was disconnected.'));
    } else if (state.runTerminal || view.activity === 'queued') {
      void refreshPromptInbox(id, { adopt: true, follow: true });
    }
  }
}

function stopStream() {
  stopSessionStream(state.session);
  state.streaming = false;
}

function startNewSession({ force = false } = {}) {
  if (!state.connected || (sessionSwitchLocked() && !(force && state.inFlightUnknown
    && !state.submitting && !state.connecting && !state.cancelInFlight && !state.deciding && !state.askingAside))) return;
  if (state.inFlightUnknown && !force) {
    addNotice(
      'error',
      'The previous submission has an unknown outcome. Starting a new session does not cancel any run that may still be executing.',
      `unknown-session-${Date.now()}`,
    );
    return;
  }
  if (!force && !canParkCurrentSession() && (dom.conversation.childElementCount > 0 || state.attachmentDraft?.length)) {
    const question = state.attachmentDraft?.length
      ? 'Start a new session and discard unsent attachments?'
      : 'Start a new session? The current session remains available in saved history.';
    if (!window.confirm(question)) return;
  }
  leaveCurrentSession();
  state.session = null;
  renderPromptInbox(null);
  state.sessionProvider = null;
  state.sessionModel = null;
  state.sessionProjectId = null;
  state.sessionDelegation = null;
  state.sessionDelegationActive = null;
  state.sessionWritableHelpers = false;
  state.context = null;
  state.delegateJobs.clear();
  state.sessionTitle = '';
  rememberCurrentSession('');
  if (state.connected) {
    populateModels();
    populateProjects();
  }
  projectImageObserver?.disconnect();
  dom.conversation.replaceChildren();
  dom.conversation.hidden = true;
  dom.welcome.hidden = false;
  dom.main.scrollTop = 0;
  state.pinned = true;
  updateJumpLatest();
  dom.message.value = '';
  if (state.attachmentDraft?.length) clearDraftAttachments();
  updateSessionDisplay();
  renderSidebarTree();
  updateControls();
  setRunStatus('Ready', 'ok');
  dom.message.focus();
}

function setSessionTitleFromInput(text) {
  if (state.sessionTitle) return;
  const compact = plainTitle(text);
  state.sessionTitle = compact.length > MAX_TITLE_CHARS
    ? `${compact.slice(0, MAX_TITLE_CHARS).trimEnd()}…`
    : compact;
  if (state.session) rememberSession(state.session, { title: state.sessionTitle });
}

async function ensureSession({ restore = false } = {}) {
  if (!state.selection) throw new ApiError(400, 'Select a model before sending.');
  if (state.session) {
    const provider = state.selection.demo ? null : state.selection.provider;
    const model = state.selection.demo ? null : state.selection.model;
    const delegation = state.teamwork !== false;
    if (!restore && provider === state.sessionProvider && model === state.sessionModel
        && delegation === (state.sessionDelegation ?? true)) return;
    if (!state.savedPersistence) {
      if (restore) throw new ApiError(409, 'This session has expired and was not saved. Copy your draft before starting a new session.');
      throw new ApiError(409, 'Switching models or teamwork in an existing session requires --session-store. Start a new session to apply it.');
    }
    const body = {};
    if (provider) Object.assign(body, { provider, model });
    if (state.sessionProjectId) body.project = state.sessionProjectId;
    if (!delegation) body.delegation = false;
    const restored = await api(`/sessions/${encodeURIComponent(state.session)}/restore`, { method: 'POST', body });
    state.sessionProvider = provider;
    state.sessionModel = model;
    state.sessionDelegation = delegation;
    state.sessionDelegationActive = typeof restored?.delegation === 'boolean' ? restored.delegation : null;
    state.sessionWritableHelpers = restored?.writable_helpers === true;
    rememberSession(state.session, { provider, model, delegation });
    return;
  }
  const body = {};
  if (!state.selection.demo) {
    body.provider = state.selection.provider;
    body.model = state.selection.model;
  }
  if (state.projects?.enabled && state.projectSelection) {
    body.project = state.projectSelection.id;
  }
  if (state.teamwork === false) body.delegation = false;
  const reply = await api('/sessions', { method: 'POST', body });
  if (!reply || typeof reply.session !== 'string' || !reply.session) {
    throw new ApiError(200, 'Server did not return a session identity.');
  }
  state.session = reply.session;
  state.sessionProvider = state.selection.demo ? null : state.selection.provider;
  state.sessionModel = state.selection.demo ? null : state.selection.model;
  state.sessionProjectId = state.projects?.enabled && state.projectSelection
    ? state.projectSelection.id
    : null;
  state.sessionDelegation = state.teamwork !== false;
  state.sessionDelegationActive = typeof reply.delegation === 'boolean' ? reply.delegation : null;
  state.sessionWritableHelpers = reply.writable_helpers === true;
  ensureProjectExpanded(state.sessionProjectId || '');
  rememberSession(state.session, {
    title: state.sessionTitle || 'New conversation',
    provider: state.sessionProvider,
    model: state.sessionModel,
    project: state.sessionProjectId,
  });
  rememberCurrentSession(state.session);
  renderSidebarTree();
  updateSessionDisplay();
  void refreshSavedSessions();
}

/* Sending */

function renderPromptInbox(inbox) {
  state.inbox = inbox;
  renderHelperStatus();
  const session = state.session || '';
  const panel = dom.promptInbox;
  const previous = panel.dataset.session === session ? [...panel.children] : [];
  panel.dataset.session = session;
  const items = inbox?.items || [];
  const expired = inbox?.expired_child_results || 0;
  const rows = [];
  const statusRow = (kind, text) => {
    const row = previous.find(child => child.dataset.inboxStatus === kind) || node('div');
    row.dataset.inboxStatus = kind;
    if (row.textContent !== text) row.textContent = text;
    rows.push(row);
  };
  if (expired) statusRow('expired', `${expired} helper result${expired === 1 ? '' : 's'} expired before delivery.`);
  if (items.length) statusRow('heading', inbox.paused || 'Pending prompts');
  const byId = new Map(previous.filter(row => row.dataset.promptId).map(row => [row.dataset.promptId, row]));
  for (const [index, item] of items.entries()) {
    const row = byId.get(item.id) || createPromptInboxRow(session, item.id);
    const label = item.kind === 'child-completion' ? `Helper result · ${delegateStatusLabel(item.status)}`
      : item.delivery === 'steer' ? `Steer: ${item.input}`
        : item.allow_helper_edits === true ? `Helper edits allowed · ${item.input}` : item.input;
    const details = [item.mode === 'read_only' ? 'Read only' : '', item.skill_id ? `Skill: ${item.skill_id}` : ''].filter(Boolean);
    const [text, actions] = row.children;
    const summary = [label, ...details].join(' · ');
    if (text.textContent !== summary) text.textContent = summary;
    const [resume] = actions.children;
    resume.hidden = index !== 0 || !inbox.paused;
    rows.push(row);
  }
  panel.hidden = !rows.length;
  syncListChildren(panel, rows);
}

function createPromptInboxRow(session, id) {
  const row = node('div', 'prompt-inbox-row');
  row.dataset.promptId = id;
  const actions = node('span');
  const resume = node('button', '', 'Resume');
  resume.type = 'button';
  resume.addEventListener('click', () => void changePromptInbox(session, id, true));
  const remove = node('button', '', 'Remove');
  remove.type = 'button';
  remove.addEventListener('click', () => void changePromptInbox(session, id, false));
  actions.append(resume, remove);
  row.append(node('span'), actions);
  return row;
}

async function changePromptInbox(session, id, resume) {
  if (!session || session !== state.session || state.submitting) return;
  state.submitting = true;
  updateControls();
  try {
    const path = `/sessions/${encodeURIComponent(session)}/inbox/${encodeURIComponent(id)}`;
    await api(resume ? `${path}/start` : path, { method: resume ? 'POST' : 'DELETE' });
    await refreshPromptInbox(session, { adopt: resume });
  } catch (error) {
    addNotice('error', `Could not update queued prompts: ${error.message}`, 'inbox-update');
  } finally {
    state.submitting = false;
    updateControls();
  }
}

function inboxMayStartRun(inbox) {
  return Boolean(!inbox?.paused && (inbox?.items?.length || inbox?.pending_child_results > 0));
}

function resumeInboxFollowers() {
  if (document.hidden || !state.connected) return;
  if (state.session && !state.active && !state.sessionStreams.has(state.session) && inboxMayStartRun(state.inbox)) {
    void refreshPromptInbox(state.session, { adopt: true, follow: true });
  }
  for (const [session, view] of state.parkedSessions) {
    if ((view.activity !== 'queued' && view.activity !== 'completed')
      || state.sessionStreams.has(session) || !inboxMayStartRun(view.inbox)) continue;
    void refreshPromptInbox(session, { adopt: true, follow: true, previousRun: view.run });
  }
}

async function refreshPromptInbox(session = state.session, { adopt = false, follow = false, previousRun = state.run } = {}) {
  if (!session || !state.connected) return;
  const follower = { run: previousRun };
  if (follow && state.inboxFollowers) {
    if (state.inboxFollowers.get(session)?.run === previousRun) return;
    state.inboxFollowers.set(session, follower);
  }
  const credential = state.credential;
  const current = () => state.connected && state.credential === credential
    && (state.session === session ? state.run === previousRun : state.parkedSessions?.get(session)?.run === previousRun);
  try {
    const until = Date.now() + 60_000;
    for (let attempt = 0; ; attempt += 1) {
      const inbox = await api(`/sessions/${encodeURIComponent(session)}/inbox`, { credential });
      if (!current()) return;
      const view = state.parkedSessions?.get(session);
      if (view) view.inbox = inbox;
      else {
        renderPromptInbox(inbox);
        updateControls();
      }
      const active = view ? view.activity === 'active' || view.activity === 'approval' : state.active;
      if (adopt && !active) {
        const recent = inbox.recent || [];
        const previousIndex = recent.findIndex(item => item.run === previousRun);
        const next = previousIndex >= 0 ? recent[previousIndex + 1]
          : previousRun === null ? recent.find(item => item.run === inbox.active_run)
            : recent.find(item => item.kind === 'child-completion' && item.parent_run === previousRun);
        if (next) {
          if (view) {
            view.events.push({ start: next });
            view.run = next.run;
            view.lastSeq = null;
            view.approvals.clear();
            view.activity = 'active';
            renderSidebarTree();
            void connectSessionStream(session, next.run);
          } else {
            startDisplayingRun(next.run, next.input, inboxImageRetry(next));
            if (next.kind === 'child-completion') renderChildCompletion(next);
          }
          return;
        }
      }
      const waitingForChild = inbox.pending_child_results > 0;
      if (view && (view.activity === 'completed' || view.activity === 'queued')) {
        const activity = (inbox.items?.length && !inbox.paused) || waitingForChild ? 'queued' : 'completed';
        if (view.activity !== activity) {
          view.activity = activity;
          renderSidebarTree();
        }
      }
      if (!follow || inbox.paused || Date.now() >= until
          || (!waitingForChild && (!inbox.items?.length || attempt >= 11))
          || document.hidden) return;
      await new Promise(resolve => setTimeout(resolve, waitingForChild ? 2000 : 150));
      if (!current() || document.hidden) return;
    }
  } catch (error) {
    if (current() && error?.status === 401) markUnauthorized();
    else if (current() && state.session === session && error?.status !== 404) {
      addNotice('warning', 'Could not refresh queued prompts.', 'inbox-refresh');
    }
  } finally {
    if (follow && state.inboxFollowers?.get(session) === follower) {
      state.inboxFollowers.delete(session);
      if (state.parkedSessions.has(session)) {
        trimCompletedSessionViews();
        renderSidebarTree();
        updateControls();
      }
    }
  }
}

function inboxImageRetry(item) {
  return typeof item.image_prompt === 'string' ? { text: item.image_prompt, files: [] } : null;
}

function startDisplayingRun(run, text, imageRetry = null, pending = null) {
  if (!state.replayingSession) stopStream();
  resetRunState();
  if (typeof text === 'string') {
    setSessionTitleFromInput(text);
    if (pending) pending.status.remove();
    else appendUserMessage(text);
  }
  state.run = run;
  state.imageRetry = imageRetry;
  state.active = true;
  updateSessionDisplay();
  setRunStatus('Starting…', 'busy');
  updateControls();
  if (!state.replayingSession) void attachStream();
}

async function askSideQuestion(draft, question) {
  if (!question) {
    addNotice('warning', 'Enter a question after /btw.', 'side-question-input');
    return;
  }
  if (!state.session || state.askingAside) return;
  const session = state.session;
  state.askingAside = true;
  state.sideAnswer = '';
  dom.sideQuestion.dataset.state = 'loading';
  dom.sideQuestionText.textContent = question;
  dom.sideQuestionAnswer.textContent = '';
  dom.sideQuestionLoading.hidden = false;
  dom.sideQuestionUsage.textContent = '';
  dom.sideQuestionCopy.disabled = true;
  if (!dom.sideQuestion.open) dom.sideQuestion.showModal();
  try {
    const reply = await api(`/sessions/${encodeURIComponent(session)}/side-question`, {
      method: 'POST', body: { question },
    });
    if (state.session !== session) return;
    state.sideAnswer = reply.answer || '';
    renderMarkdown(dom.sideQuestionAnswer, state.sideAnswer);
    dom.sideQuestion.dataset.state = 'done';
    dom.sideQuestionCopy.disabled = !state.sideAnswer;
    const [input, output] = [reply.usage?.input, reply.usage?.output];
    dom.sideQuestionUsage.textContent = !Number.isFinite(input) && !Number.isFinite(output)
      ? 'Usage not reported'
      : `${Number.isFinite(input) ? formatCompactTokens(input) : '—'} in · ${Number.isFinite(output) ? formatCompactTokens(output) : '—'} out`;
    if (dom.message.value === draft) dom.message.value = '';
  } catch (error) {
    if (state.session === session) {
      dom.sideQuestion.dataset.state = 'error';
      dom.sideQuestionAnswer.textContent = `Could not answer: ${error.message}`;
    }
  } finally {
    dom.sideQuestionLoading.hidden = true;
    state.askingAside = false;
    updateControls();
  }
}

async function sendMessage({ steer = false } = {}) {
  const draft = dom.message.value;
  const text = draft.trim();
  const files = state.attachmentDraft || [];
  if ((!text && !files.length) || !state.connected || state.submitting || state.connecting
    || state.projectSaving || state.inFlightUnknown) return;
  if (text.toLowerCase() === '/skills') {
    dom.message.value = '';
    updateControls();
    await openSkills();
    return;
  }
  if (!savedSessionCanSend()) return;
  if (steer && (!state.active || !state.run || state.cancelRequested)) return;
  const skill = state.skillDraft;
  if (skill && (steer || /^\/btw(?:\s|$)/.test(text) || !state.selection || state.selection.demo)) {
    setAttachmentStatus('Use Send or Queue with a configured model to use a skill.');
    return;
  }
  const imageFiles = files.filter((file) => imageMime(file));
  const textFiles = files.filter((file) => !imageMime(file));
  if (imageFiles.length && steer) {
    setAttachmentStatus('Use Send or Queue for images; Steer only accepts text.');
    return;
  }
  if (/^\/btw(?:\s|$)/.test(text)) {
    if (files.length) {
      setAttachmentStatus('Side questions do not accept attachments. Remove them or send a regular message.');
      return;
    }
    await askSideQuestion(draft, text.slice(4).trim());
    return;
  }
  const display = files.length ? [text, `Attached: ${files.map((file) => file.name).join(', ')}`].filter(Boolean).join('\n\n') : text;
  const queued = state.active || Boolean(state.inbox?.items?.length);
  const steerRun = steer ? state.run : null;
  const readOnly = !steer && state.readOnlyNextTask;
  const allowHelperEdits = !steer && !readOnly && state.allowHelperEditsNextTask === true;
  if (!steer) state.allowHelperEditsNextTask = false;
  const attachmentId = state.attachmentDraftId;
  state.submitting = true;
  state.pinned = true;
  const pending = showPendingSubmission(display, queued, steer);
  dom.message.value = '';
  if (skill) selectDraftSkill(null);
  if (files.length) clearDraftAttachments();
  let submittingRun = false;
  if (!state.active) setRunStatus(state.session ? 'Starting run…' : 'Creating session…', 'busy');
  updateControls();

  try {
    await ensureSession();
    if (allowHelperEdits && state.sessionWritableHelpers !== true) {
      throw new ApiError(409, 'This session does not support writable Helpers. Restore the draft to send it without Helper edits.');
    }
    const path = `/sessions/${encodeURIComponent(state.session)}/runs`;
    const options = {
      method: 'POST',
      body: { input: text, delivery: steer ? 'steer' : 'queue', submission_id: crypto.randomUUID(),
        ...(readOnly ? { mode: 'read_only' } : {}),
        ...(allowHelperEdits ? { allow_helper_edits: true } : {}),
        ...(skill ? { skill_id: skill.id } : {}),
        ...(steerRun ? { run: steerRun } : {}) },
    };
    let upload;
    if (files.length) {
      if (!state.selection || state.selection.demo) throw new ApiError(409, 'Select a configured model to send attachments.');
      const payload = await readDraftAttachments(textFiles);
      upload = { id: attachmentId || crypto.randomUUID(), files: payload };
      if (imageFiles.length) {
        upload.images = await readDraftImages(imageFiles);
      }
      options.body.attachment_id = upload.id;
    }
    const submit = async () => {
      if (upload) {
        await api(`/sessions/${encodeURIComponent(state.session)}/attachments`, { method: 'POST', body: upload });
      }
      submittingRun = true;
      return api(path, options);
    };
    if (!state.active) setRunStatus('Starting run…', 'busy');
    let reply;
    try {
      reply = await submit();
    } catch (error) {
      if (steer || state.active || !(error instanceof ApiError)
          || error.status !== 404 || error.message !== 'unknown session') throw error;
      if (allowHelperEdits) {
        throw new ApiError(409, 'The session expired. Restore the draft, reopen the session, and explicitly allow Helper edits again.');
      }
      // Session lookup rejected the request before a run could start.
      submittingRun = false;
      setRunStatus('Restoring session…', 'busy');
      try {
        await ensureSession({ restore: true });
      } catch (restoreError) {
        if (restoreError instanceof ApiError) throw restoreError;
        throw new ApiError(0, 'Could not restore the session. Check the server connection and try again.');
      }
      setRunStatus('Starting run…', 'busy');
      reply = await submit();
    }
    if (reply?.reply === 'queued' || reply?.reply === 'steering') {
      pending.status.textContent = reply.reply === 'steering' ? 'Steering queued' : 'Queued';
      await refreshPromptInbox(state.session, { adopt: !state.active });
      pending.root.remove();
      return;
    }
    if (!reply || reply.reply !== 'accepted' || typeof reply.run !== 'string') {
      throw new Error('Missing or invalid submission acknowledgment.');
    }

    if (queued) pending.root.remove();
    startDisplayingRun(reply.run, display, imageFiles.length ? {
      text: draft, files: textFiles,
    } : null, queued ? null : pending);
  } catch (error) {
    if (error instanceof ApiError) {
      pending.root.remove();
      showFailedSubmission(`Request failed: ${error.message}`, { draft, files, skill });
      if (!state.active) setRunStatus(error.status === 401 ? 'Authentication required' : 'Request failed', 'error');
      if (error.status === 401) markUnauthorized();
    } else if (submittingRun) {
      state.inFlightUnknown = true;
      if (queued) pending.root.remove();
      else pending.status.textContent = 'Submission unknown';
      const notice = addNotice(
        'error',
        'The submission outcome is unknown. The server may have started a run; this page cannot verify or cancel it. Do not resend blindly.',
        'submit-unknown',
        { label: 'Start new session', run: () => startNewSession({ force: true }) },
      );
      if (queued) notice?.append(node('div', 'message-body', display));
      setRunStatus('Submission outcome unknown', 'error');
    } else {
      pending.root.remove();
      showFailedSubmission(files.length ? 'Could not stage attachments.' : 'Could not create a session. Check the server connection.', { draft, files, skill });
      setRunStatus(files.length ? 'Attachment staging failed' : 'Session creation failed', 'error');
    }
  } finally {
    state.submitting = false;
    updateSessionDisplay();
    updateControls();
  }
}

function showPendingSubmission(text, queued, steer) {
  const status = node('span', 'submission-status', steer ? 'Sending steer…' : queued ? 'Queueing…' : 'Sending…');
  status.setAttribute('role', 'status');
  if (!queued) return { root: appendUserMessage(text, status), status };
  const root = node('div', 'prompt-inbox');
  const row = node('div', 'prompt-inbox-row');
  row.append(node('span', '', text), status);
  root.append(row);
  dom.promptInbox.before(root);
  return { root, status };
}

function showFailedSubmission(message, { draft, files, skill }) {
  const notice = addNotice('error', message, null);
  const restore = node('button', 'notice-action', 'Restore draft');
  restore.type = 'button';
  const feedback = node('span', 'notice-text');
  feedback.setAttribute('role', 'status');
  restore.addEventListener('click', () => {
    if (state.submitting || state.inFlightUnknown || state.historyLoading) return;
    if (dom.message.value || state.attachmentDraft?.length || state.skillDraft) {
      feedback.textContent = 'Clear your current draft before restoring.';
      return;
    }
    dom.message.value = draft;
    if (files.length) {
      state.attachmentDraft = files;
      state.attachmentDraftId = null;
      renderDraftAttachments();
    }
    if (skill) selectDraftSkill(skill);
    restore.remove();
    feedback.textContent = 'Draft restored.';
    updateControls();
    dom.message.focus();
  });
  notice.append(restore, feedback);
}

function appendUserMessage(text, status = null) {
  flushText();
  const article = node('article', 'message user');
  const head = node('div', 'message-head');
  head.append(node('span', 'message-author', 'YOU'));
  if (status) head.append(status);
  const body = node('div', 'message-body', text);
  article.append(head, body);
  appendNode(article);
  return article;
}

// True when an assistant message already follows the latest user message,
// so a new assistant item continues the same reply visually.
function continuesAssistantReply() {
  const target = state.historyRender?.target || dom.conversation;
  for (let element = target.lastElementChild; element; element = element.previousElementSibling) {
    if (element.classList.contains('user')) return false;
    if (element.classList.contains('assistant')) return true;
  }
  return false;
}

/* SSE */

async function attachStream({ automatic = false } = {}) {
  if (!state.session || !state.run || state.runTerminal || !state.connected) return;
  if (!automatic) setRunStatus('Connecting to run…', 'busy');
  return connectSessionStream(state.session, state.run);
}

function stopSessionStream(session) {
  const stream = state.sessionStreams?.get(session);
  if (!stream) return;
  state.sessionStreams.delete(session);
  stream.controller.abort();
  clearTimeout(stream.retryTimer);
}

function stopAllSessionStreams() {
  for (const id of state.sessionStreams?.keys() || []) {
    const view = state.parkedSessions.get(id);
    if (view && view.activity !== 'completed') {
      view.activity = 'interrupted';
      view.streamError = new Error('The event stream was disconnected.');
    }
    stopSessionStream(id);
  }
  state.streaming = false;
}

function foregroundStream(stream) {
  return state.session === stream.session && state.run === stream.run;
}

function streamIsCurrent(stream) {
  return state.sessionStreams.get(stream.session) === stream
    && state.connected && state.credential === stream.credential;
}

async function connectSessionStream(session, run, retries = 0) {
  stopSessionStream(session);
  const controller = new AbortController();
  const stream = { session, run, controller, credential: state.credential, receiving: false };
  state.sessionStreams.set(session, stream);
  const headers = { Accept: 'text/event-stream' };
  if (stream.credential) headers.Authorization = `Bearer ${stream.credential}`;

  try {
    const response = await fetch(
      `/sessions/${encodeURIComponent(session)}/runs/${encodeURIComponent(run)}/events`,
      {
        headers,
        signal: controller.signal,
        cache: 'no-store',
        credentials: 'omit',
        redirect: 'error',
      },
    );
    if (!response.ok) {
      let payload = null;
      try {
        payload = await response.json();
      } catch {
        // The status is enough when the error body is unavailable.
      }
      throw new ApiError(response.status, payload?.error || `Server returned HTTP ${response.status}.`);
    }
    if (!response.body) throw new Error('Stream body is unavailable.');
    if (!streamIsCurrent(stream)) return;
    stream.receiving = true;
    retries = 0;
    if (foregroundStream(stream)) {
      state.streaming = true;
      removeNotice('stream-lost-active');
      removeNotice('stream-attached');
      setRunStatus('Running', 'busy');
      updateSessionDisplay();
    }
    await readEventStream(response.body, stream);
  } catch (error) {
    if (!streamIsCurrent(stream)) return;
    stream.receiving = false;
    if (!(error instanceof ApiError) && !stream.terminal && retries < MAX_STREAM_RETRIES) {
      if (foregroundStream(stream)) {
        state.streaming = false;
        setRunStatus(`Connection lost · retrying ${retries + 1}/${MAX_STREAM_RETRIES}`, 'busy');
      }
      stream.retryTimer = setTimeout(() => {
        if (streamIsCurrent(stream)) void connectSessionStream(session, run, retries + 1);
      }, 700 * (retries + 1));
      return;
    }
    await settleSessionStream(stream, error);
    return;
  }

  if (streamIsCurrent(stream)) {
    await settleSessionStream(stream, new Error('The event stream closed before the run finished.'));
  }
}

async function settleSessionStream(stream, error) {
  const { session, run } = stream;
  state.sessionStreams.delete(session);
  if (foregroundStream(stream)) {
    state.streaming = false;
    flushText();
    if (!state.runTerminal) {
      await handleStreamFailure(error);
      return;
    }
  } else if (!stream.terminal) {
    const view = state.parkedSessions.get(session);
    if (!view || view.run !== run) return;
    view.activity = 'interrupted';
    view.streamError = error;
    renderSidebarTree();
    if (error instanceof ApiError && error.status === 401) markUnauthorized();
    return;
  } else {
    void refreshSavedSessions();
  }
  void refreshPromptInbox(session, { adopt: true, follow: true, previousRun: run });
}

async function readEventStream(body, stream) {
  const reader = body.getReader();
  const decoder = new TextDecoder();
  let buffer = '';
  for (;;) {
    if (!streamIsCurrent(stream)) {
      await reader.cancel().catch(() => {});
      return;
    }
    const { done, value } = await reader.read();
    if (!streamIsCurrent(stream)) {
      await reader.cancel().catch(() => {});
      return;
    }
    if (done) break;
    buffer += decoder.decode(value, { stream: true });
    buffer = drainFrames(buffer, stream);
    if (buffer.length > MAX_SSE_FRAME_CHARS) {
      throw new Error('The server sent an oversized event frame.');
    }
  }
  buffer += decoder.decode();
  drainFrames(buffer, stream);
}

function drainFrames(buffer, stream) {
  for (;;) {
    const lf = buffer.indexOf('\n\n');
    const crlf = buffer.indexOf('\r\n\r\n');
    let index = -1;
    let width = 2;
    if (lf >= 0 && (crlf < 0 || lf <= crlf)) {
      index = lf;
    } else if (crlf >= 0) {
      index = crlf;
      width = 4;
    }
    if (index < 0) return buffer;
    if (index > MAX_SSE_FRAME_CHARS) throw new Error('The server sent an oversized event frame.');
    const frame = buffer.slice(0, index);
    buffer = buffer.slice(index + width);
    handleFrame(frame, stream);
  }
}

function handleFrame(frame, stream) {
  const data = [];
  for (const line of frame.split(/\r?\n/)) {
    if (!line || line.startsWith(':')) continue;
    if (line.startsWith('data:')) {
      data.push(line.slice(5).replace(/^ /, ''));
    }
  }
  if (!data.length) return;
  let event;
  try {
    event = JSON.parse(data.join('\n'));
  } catch {
    if (foregroundStream(stream)) addNotice('error', 'A malformed server event was ignored.', 'malformed-event');
    return;
  }
  if (!event || typeof event !== 'object') return;
  if (event.terminal === true || event.kind === 'run-finished') stream.terminal = true;
  if (foregroundStream(stream)) handleEvent(event);
  else recordParkedEvent(stream, event, frame.length);
}

function recordParkedEvent(stream, event, length) {
  const view = state.parkedSessions.get(stream.session);
  if (!view || view.run !== stream.run) return;
  const seq = Number(event.seq);
  if (Number.isInteger(seq) && seq > 0) {
    if (view.lastSeq !== null && seq <= view.lastSeq) return;
    view.lastSeq = seq;
  }
  const call = event.detail?.call;
  const buffered = !view.transcriptTruncated && view.eventChars + length <= MAX_PARKED_EVENT_CHARS;
  if (buffered) {
    view.events.push({ event });
    view.eventChars += length;
  } else if (stream.terminal) {
    view.events.push({ event });
  } else {
    // Bound the transcript, not the stream. Keep full approval details only
    // while needed, and retain denials for cards already in the transcript.
    view.transcriptTruncated = true;
    if (event.kind === 'approval-required' && typeof call === 'string') {
      view.pendingApprovalEvents.set(call, event);
    } else if (event.kind === 'tool-finished' && view.approvals.has(call)
      && !view.pendingApprovalEvents.has(call)
      && event.detail.outcome?.status === 'Denied' && event.detail.outcome.effect === 'NotStarted') {
      view.events.push({ event: {
        ...event, detail: { call, outcome: { status: 'Denied', effect: 'NotStarted' } },
      } });
    }
  }
  if (event.kind === 'approval-required') view.approvals.add(call);
  if (event.kind === 'tool-started' || event.kind === 'tool-finished') {
    view.approvals.delete(call);
    view.pendingApprovalEvents.delete(call);
  }
  if (stream.terminal) {
    view.approvals.clear();
    view.pendingApprovalEvents.clear();
    view.outcome = event.detail?.outcome ?? null;
  }
  const activity = stream.terminal ? 'completed' : view.approvals.size ? 'approval' : 'active';
  if (activity !== view.activity) {
    view.activity = activity;
    renderSidebarTree();
  }
}

function handleEvent(event) {
  if (!event || typeof event !== 'object') return;
  const seq = Number(event.seq);
  if (Number.isInteger(seq) && seq > 0) {
    if (state.lastSeq !== null && seq <= state.lastSeq) return;
    if (state.lastSeq === null ? seq !== 1 : seq !== state.lastSeq + 1) {
      addNotice(
        'warning',
        'Some earlier events were unavailable. This transcript may be incomplete.',
        'stream-gap',
      );
    }
    state.lastSeq = seq;
  }

  const kind = event.kind;
  const detail = event.detail && typeof event.detail === 'object' ? event.detail : {};
  switch (kind) {
    case 'user-steered':
      if (typeof detail.text === 'string') {
        markStreamingDone();
        appendUserMessage(detail.text);
        if (!state.replayingSession) void refreshPromptInbox();
      }
      break;
    case 'child-completion':
      if (typeof detail.text === 'string') {
        markStreamingDone();
        renderChildCompletion(detail);
      }
      break;
    case 'run-started':
      setRunStatus('Running', 'busy');
      break;
    case 'assistant-text':
      appendAssistantText(detail);
      break;
    case 'assistant-reasoning':
      appendReasoning(detail);
      setRunStatus('Thinking…', 'busy');
      break;
    case 'reasoning-redacted':
      setRunStatus('Reasoning content is hidden', 'busy');
      break;
    case 'model-request-started':
      setRunStatus(detail.purpose === 'summary' ? 'Preparing context…' : 'Waiting for model…', 'busy');
      if (detail.purpose !== 'summary') updateContextEstimate(detail);
      break;
    case 'model-request-finished':
      setRunStatus('Model response received', 'busy');
      markStreamingDone();
      break;
    case 'model-response-discarded':
      addNotice('warning', 'A model response was discarded. The run may retry.', 'response-discarded');
      break;
    case 'context-reduced':
      appendContextNotice(detail);
      break;
    case 'tool-call-preview':
      setRunStatus('Preparing tool call', 'busy');
      break;
    case 'tool-started':
      startTool(detail);
      break;
    case 'tool-output':
      updateToolOutput(detail);
      break;
    case 'tool-finished':
      finishTool(detail);
      break;
    case 'approval-required':
      showApproval(detail);
      break;
    case 'usage':
      updateUsage(detail);
      break;
    case 'run-finished':
      finishRun(detail, { fromSnapshot: false });
      break;
    default:
      break;
  }
  if (event.terminal === true && kind !== 'run-finished') {
    finishRun({ outcome: null }, { fromSnapshot: true });
  }
}

/* Markdown */

const LIVE_MARKDOWN_LIMIT = 40_000;
const MARKDOWN_RENDER_DELAY_MS = 90;
const HIDDEN_TOOL_NAMES = new Set(['host_read', 'host_list']);

function isWordChar(character) {
  return Boolean(character) && /[A-Za-z0-9_]/.test(character);
}

function safeMarkdownHref(raw) {
  let text = raw.trim();
  if (text.startsWith('<') && text.endsWith('>')) text = text.slice(1, -1);
  try {
    const parsed = new URL(text, location.href);
    if (parsed.protocol === 'http:' || parsed.protocol === 'https:' || parsed.protocol === 'mailto:') {
      return parsed.href;
    }
  } catch {
    // Invalid or unsafe targets stay as plain label text.
  }
  return null;
}

function appendMarkdownLink(parent, label, url, depth, inLink = false) {
  const href = safeMarkdownHref(url);
  if (!href) {
    appendInlineMarkdown(parent, label || url, depth + 1, inLink);
    return;
  }
  const link = node('a');
  link.href = href;
  link.target = '_blank';
  link.rel = 'noopener noreferrer';
  appendInlineMarkdown(link, label || url, depth + 1, true);
  parent.append(link);
}

const MARKDOWN_IMAGE = /!\[((?:\\[\[\]\\]|[^[\]\\\n])*)\]\([ \t]*(?:<([^<>\n]+)>|((?:[^\s()<>]|\([^\s()<>]*\))+))(?:[ \t]+(?:"([^"\n]*)"|'([^'\n]*)'))?[ \t]*\)/y;
const PROJECT_IMAGE_TYPES = new Map([
  ['png', 'image/png'],
  ['jpg', 'image/jpeg'],
  ['jpeg', 'image/jpeg'],
  ['webp', 'image/webp'],
  ['svg', 'image/svg+xml'],
]);
let projectImageObserver;
let projectImageQueue = Promise.resolve();

function projectImageTarget(target) {
  if (/^(?:[a-z][a-z0-9+.-]*:|\/\/)/i.test(target)
    || /^\/assets\/icon-(?:192|512)\.png(?:[?#]|$)/.test(target)) return null;
  let path;
  try {
    path = decodeURIComponent(target);
  } catch {
    path = target;
  }
  const type = PROJECT_IMAGE_TYPES.get(path.split('.').at(-1)?.toLowerCase());
  return type && path.includes('.') ? { path, type } : null;
}

async function loadProjectImage(placeholder, session, target) {
  const credential = state.credential;
  if (!placeholder.isConnected || state.session !== session || !credential) return;
  const { path, type } = projectImageTarget(target);
  let url;
  try {
    const response = await fetch(`/sessions/${encodeURIComponent(session)}/project-image`, {
      method: 'POST',
      headers: { Authorization: `Bearer ${credential}`, 'Content-Type': 'application/json' },
      body: JSON.stringify({ path }),
      signal: AbortSignal.timeout(10000),
      cache: 'no-store',
      credentials: 'omit',
      redirect: 'error',
    });
    if (!response.ok || response.headers.get('content-type') !== 'application/octet-stream') {
      throw new Error('Image unavailable');
    }
    const bytes = await response.blob();
    if (!placeholder.isConnected || state.session !== session || state.credential !== credential) return;
    url = URL.createObjectURL(bytes.slice(0, bytes.size, type));
    const image = document.createElement('img');
    image.src = url;
    await image.decode();
    if (!placeholder.isConnected || state.session !== session || state.credential !== credential) return;
    // Keep the blob URL private to the image decoder, especially for untrusted SVG.
    const canvas = node('canvas', 'md-image');
    const scale = Math.min(1, 1600 / Math.max(image.naturalWidth, image.naturalHeight));
    canvas.width = Math.max(1, Math.round(image.naturalWidth * scale));
    canvas.height = Math.max(1, Math.round(image.naturalHeight * scale));
    canvas.getContext('2d').drawImage(image, 0, 0, canvas.width, canvas.height);
    canvas.tabIndex = 0;
    canvas.setAttribute('role', 'button');
    canvas.setAttribute('aria-label', `Enlarge ${placeholder.textContent || 'project image'}`);
    placeholder.replaceWith(canvas);
  } catch {
    placeholder.append(document.createTextNode(' (project image unavailable)'));
  } finally {
    if (url) URL.revokeObjectURL(url);
  }
}

function observeProjectImages(container, session) {
  const view = state.savedView;
  if (view && view.id === session && view.restoreState !== 'ready') return;
  const previews = Array.from(container.querySelectorAll('[data-project-image]')).slice(0, 4);
  if (!previews.length) return;
  projectImageObserver ??= new IntersectionObserver((entries, observer) => {
    for (const { target, isIntersecting } of entries) {
      if (!isIntersecting) continue;
      observer.unobserve(target);
      const { session, projectImage } = target.dataset;
      projectImageQueue = projectImageQueue.then(() => loadProjectImage(target, session, projectImage));
    }
  });
  for (const preview of previews) {
    preview.dataset.session = session;
    projectImageObserver.observe(preview);
  }
}

function appendMarkdownImage(parent, label, target, title, inLink) {
  if (projectImageTarget(target)) {
    const placeholder = node('span', 'md-project-image', label || 'Project image');
    placeholder.dataset.projectImage = target;
    parent.append(placeholder);
    return;
  }
  let url;
  try {
    url = new URL(target, location.href);
  } catch {
    // Keep the description when the URL is invalid.
  }
  const sameOrigin = url?.origin === location.origin;
  if (!url || url.username || url.password
    || !(url.protocol === 'https:' || (sameOrigin && url.protocol === 'http:'))) {
    parent.append(document.createTextNode(label || 'Image'));
    return;
  }
  const image = node('img', 'md-image');
  image.alt = label;
  if (title) image.title = title;
  image.tabIndex = 0;
  image.setAttribute('role', 'button');
  image.setAttribute('aria-label', label ? `Enlarge image: ${label}` : 'Enlarge image');
  image.loading = 'lazy';
  image.decoding = 'async';
  image.referrerPolicy = 'no-referrer';
  if (sameOrigin) {
    image.src = url.href;
    parent.append(image);
  } else if (!inLink) {
    const load = node('button', 'md-image-load', label ? `Load image: ${label}` : 'Load image');
    load.type = 'button';
    load.title = url.hostname;
    load.addEventListener('click', () => {
      image.src = url.href;
      load.replaceWith(image);
    }, { once: true });
    parent.append(load);
  } else {
    parent.append(document.createTextNode(label || 'Image'));
  }
}

function imagePreviewSource(source) {
  if (!source) return null;
  if (source.tagName === 'CANVAS') {
    try {
      return {
        src: source.toDataURL('image/png'),
        alt: source.getAttribute('aria-label') || 'Project image',
      };
    } catch {
      return null;
    }
  }
  if (source.tagName === 'IMG') {
    const src = source.currentSrc || source.src;
    return src ? { src, alt: source.alt || source.getAttribute('aria-label') || 'Image' } : null;
  }
  return null;
}

let imageLightboxReturnFocus = null;

function enlargeImage(source, returnFocus = source) {
  const preview = imagePreviewSource(source);
  if (!preview || !dom.imageLightbox || !dom.imageLightboxImage) return false;
  imageLightboxReturnFocus = returnFocus?.focus ? returnFocus : null;
  dom.imageLightboxImage.src = preview.src;
  dom.imageLightboxImage.alt = preview.alt;
  dom.imageLightbox.hidden = false;
  document.body.classList.add('image-lightbox-open');
  dom.imageLightbox.focus?.();
  return true;
}

function closeImageLightbox() {
  if (!dom.imageLightbox || dom.imageLightbox.hidden) return;
  dom.imageLightbox.hidden = true;
  dom.imageLightboxImage?.removeAttribute('src');
  document.body.classList.remove('image-lightbox-open');
  const target = imageLightboxReturnFocus;
  imageLightboxReturnFocus = null;
  if (target?.isConnected !== false) target?.focus?.();
}

function imageFromEvent(event) {
  return event.target?.closest?.('img.md-image, canvas.md-image') || null;
}

const MATH_SOURCE_LIMIT = 4096;
const MATH_NAMESPACE = 'http://www.w3.org/1998/Math/MathML';
const MATH_IDENTIFIERS = new Map(Array.from(
  'alpha beta gamma delta epsilon zeta eta theta iota kappa lambda mu nu xi pi rho sigma tau upsilon phi chi psi omega Gamma Delta Theta Lambda Xi Pi Sigma Upsilon Phi Psi Omega'.split(' '),
  (name, index) => [name, 'αβγδεζηθικλμνξπρστυφχψωΓΔΘΛΞΠΣΥΦΨΩ'[index]],
));
for (const [name, symbol] of Object.entries({
  epsilon: 'ϵ', varepsilon: 'ε', vartheta: 'ϑ', varpi: 'ϖ', varrho: 'ϱ', varsigma: 'ς',
  phi: 'ϕ', varphi: 'φ', varkappa: 'ϰ', ell: 'ℓ', hbar: 'ℏ', imath: 'ı', jmath: 'ȷ',
  Re: 'ℜ', Im: 'ℑ', aleph: 'ℵ', wp: '℘', emptyset: '∅', varnothing: '∅',
})) MATH_IDENTIFIERS.set(name, symbol);
const MATH_OPERATORS = new Map(Object.entries({
  times: '×', cdot: '⋅', div: '÷', pm: '±', mp: '∓', le: '≤', leq: '≤',
  ge: '≥', geq: '≥', ne: '≠', neq: '≠', approx: '≈', equiv: '≡', sim: '∼',
  simeq: '≃', cong: '≅', asymp: '≍', propto: '∝', ll: '≪', gg: '≫',
  prec: '≺', succ: '≻', preceq: '≼', succeq: '≽',
  in: '∈', ni: '∋', notin: '∉', subset: '⊂', subseteq: '⊆', supset: '⊃',
  supseteq: '⊇', subsetneq: '⊊', cup: '∪', cap: '∩', setminus: '∖',
  wedge: '∧', land: '∧', vee: '∨', lor: '∨', neg: '¬', lnot: '¬',
  forall: '∀', exists: '∃', nexists: '∄', top: '⊤', bot: '⊥', perp: '⊥',
  parallel: '∥', mid: '∣', nmid: '∤', colon: ':',
  to: '→', gets: '←', rightarrow: '→', leftarrow: '←', leftrightarrow: '↔',
  Rightarrow: '⇒', Leftarrow: '⇐', Leftrightarrow: '⇔', implies: '⟹', iff: '⟺',
  longrightarrow: '⟶', longleftarrow: '⟵', longleftrightarrow: '⟷',
  Longrightarrow: '⟹', Longleftarrow: '⟸', Longleftrightarrow: '⟺',
  mapsto: '↦', longmapsto: '⟼', uparrow: '↑', downarrow: '↓', updownarrow: '↕',
  hookrightarrow: '↪', hookleftarrow: '↩', rightleftharpoons: '⇌',
  sum: '∑', prod: '∏', coprod: '∐', bigcup: '⋃', bigcap: '⋂',
  bigvee: '⋁', bigwedge: '⋀', bigoplus: '⨁', bigotimes: '⨂', bigodot: '⨀',
  int: '∫', iint: '∬', iiint: '∭', oint: '∮', oiint: '∯',
  infty: '∞', partial: '∂', nabla: '∇', prime: '′', degree: '°',
  dots: '…', ldots: '…', cdots: '⋯', vdots: '⋮', ddots: '⋱',
  ast: '∗', star: '⋆', circ: '∘', bullet: '•', oplus: '⊕', ominus: '⊖',
  otimes: '⊗', oslash: '⊘', odot: '⊙', triangle: '△', angle: '∠',
  triangleq: '≜', square: '□', Box: '□', diamond: '⋄', therefore: '∴',
  because: '∵', opencorner: '⌜', checkmark: '✓',
}));
const MATH_FUNCTIONS = new Set(
  'sin cos tan cot sec csc arcsin arccos arctan sinh cosh tanh coth log ln lg exp lim liminf limsup min max sup inf det gcd arg deg dim ker Pr hom'.split(' '),
);
const MATH_LIMITS = new Set('sum prod coprod bigcup bigcap bigvee bigwedge bigoplus bigotimes bigodot lim liminf limsup min max sup inf'.split(' '));
const MATH_SPACES = new Map([
  ['\\,', '0.167em'], ['\\:', '0.222em'], ['\\;', '0.278em'],
  ['\\ ', '0.333em'], ['\\enspace', '0.5em'], ['\\quad', '1em'], ['\\qquad', '2em'],
  ['\\thinspace', '0.167em'], ['\\medspace', '0.222em'], ['\\thickspace', '0.278em'],
]);
const MATH_FIXED_DELIMITERS = new Set('()[]{}|');
const MATH_DELIMITERS = new Map(Object.entries({
  lbrace: '{', rbrace: '}', lbrack: '[', rbrack: ']', langle: '⟨', rangle: '⟩',
  lvert: '|', rvert: '|', vert: '|', lVert: '‖', rVert: '‖', Vert: '‖',
  lfloor: '⌊', rfloor: '⌋', lceil: '⌈', rceil: '⌉', backslash: '∖',
  uparrow: '↑', downarrow: '↓', updownarrow: '↕',
}));
for (const value of MATH_DELIMITERS.values()) MATH_FIXED_DELIMITERS.add(value);
MATH_FIXED_DELIMITERS.add('∥');
const MATH_ACCENTS = new Map(Object.entries({
  hat: '^', widehat: '^', tilde: '~', widetilde: '~', bar: '¯', overline: '¯',
  vec: '→', overrightarrow: '→', overleftarrow: '←', overleftrightarrow: '↔',
  dot: '˙', ddot: '¨', dddot: '⃛', breve: '˘', check: 'ˇ', acute: '´', grave: '`',
  underleftarrow: '←', underrightarrow: '→', underline: '_', overbrace: '⏞', underbrace: '⏟',
}));
const MATH_ENVIRONMENTS = new Map(Object.entries({
  matrix: '', pmatrix: '()', bmatrix: '[]', Bmatrix: '{}', vmatrix: '||',
  Vmatrix: '‖‖', smallmatrix: '', cases: '{', dcases: '{',
  aligned: '', align: '', 'align*': '', split: '', alignedat: '', alignat: '', 'alignat*': '',
  gathered: '', gather: '', 'gather*': '', equation: '', 'equation*': '', array: '',
}));
const MATH_ALIGNMENTS = new Set(['aligned', 'align', 'align*', 'split', 'alignedat', 'alignat', 'alignat*']);
const MATH_ALPHABETS = new Map([
  ['mathbf', [0x1d400, 0x1d41a, 0x1d7ce, 0x1d6a8, 0x1d6c2]],
  ['boldsymbol', [0x1d468, 0x1d482, 0x1d7ce, 0x1d71c, 0x1d736]],
  ['mathit', [0x1d434, 0x1d44e]], ['mathbb', [0x1d538, 0x1d552, 0x1d7d8]],
  ['mathcal', [0x1d49c, 0x1d4b6]], ['mathscr', [0x1d49c, 0x1d4b6]],
  ['mathfrak', [0x1d504, 0x1d51e]], ['mathsf', [0x1d5a0, 0x1d5ba, 0x1d7e2]],
  ['mathtt', [0x1d670, 0x1d68a, 0x1d7f6]], ['mathrm', []],
]);
const MATH_LETTER_EXCEPTIONS = new Map([
  [0x1d455, 'ℎ'], [0x1d49d, 'ℬ'], [0x1d4a0, 'ℰ'], [0x1d4a1, 'ℱ'],
  [0x1d4a3, 'ℋ'], [0x1d4a4, 'ℐ'], [0x1d4a7, 'ℒ'], [0x1d4a8, 'ℳ'],
  [0x1d4ad, 'ℛ'], [0x1d4ba, 'ℯ'], [0x1d4bc, 'ℊ'], [0x1d4c4, 'ℴ'],
  [0x1d506, 'ℭ'], [0x1d50b, 'ℌ'], [0x1d50c, 'ℑ'], [0x1d515, 'ℜ'],
  [0x1d51d, 'ℨ'], [0x1d53a, 'ℂ'], [0x1d53f, 'ℍ'], [0x1d545, 'ℕ'],
  [0x1d547, 'ℙ'], [0x1d548, 'ℚ'], [0x1d549, 'ℝ'], [0x1d551, 'ℤ'],
]);

function mathElement(name, ...children) {
  const element = document.createElementNS(MATH_NAMESPACE, name);
  element.append(...children);
  return element;
}

function mathOperator(value, stretchy = false) {
  const operator = mathElement('mo', value);
  if (stretchy || MATH_FIXED_DELIMITERS.has(value)) {
    operator.setAttribute('stretchy', String(stretchy));
  }
  return operator;
}

function buildMarkdownMath(source, display) {
  if (!source.trim() || source.length > MATH_SOURCE_LIMIT) return null;
  const token = /(\\(?:[A-Za-z]+|.)|\d+(?:\.\d+)?|.)/syu;
  const textGroup = /\{((?:\\[{}\\%$#_&]|[^{}\\])*)\}/y;
  const input = source.trim();
  let index = 0;
  let alphabet;
  const operatorLimits = new WeakSet();
  const invalid = new Error('Unsupported math');

  function peek() {
    while (index < input.length && /\s/.test(input[index])) index += 1;
    return input[index];
  }

  function nextToken() {
    peek();
    token.lastIndex = index;
    return token.exec(input)?.[0];
  }

  function take() {
    const value = nextToken();
    if (!value) throw invalid;
    index += value.length;
    return value;
  }

  function rawGroup(pattern) {
    if (take() !== '{') throw invalid;
    const end = input.indexOf('}', index);
    if (end < 0) throw invalid;
    const value = input.slice(index, end);
    if (!pattern.test(value)) throw invalid;
    index = end + 1;
    return value;
  }

  function styled(child, style, level) {
    const wrapper = mathElement('mstyle', child);
    if (style !== undefined) wrapper.setAttribute('displaystyle', String(style));
    if (level !== undefined) wrapper.setAttribute('scriptlevel', level);
    return wrapper;
  }

  function letter(value) {
    let text = value;
    if (alphabet) {
      const ascii = value.charCodeAt(0);
      const group = /^[A-Z]$/.test(value) ? [0, 65] : /^[a-z]$/.test(value) ? [1, 97]
        : /^[Α-Ω]$/.test(value) ? [3, 0x391] : /^[α-ω]$/.test(value) ? [4, 0x3b1] : null;
      if (group && alphabet[group[0]]) {
        const transformed = alphabet[group[0]] + ascii - group[1];
        text = MATH_LETTER_EXCEPTIONS.get(transformed) || String.fromCodePoint(transformed);
      }
    }
    const element = mathElement('mi', text);
    if ((alphabet && text === value) || text !== value) element.setAttribute('mathvariant', 'normal');
    return element;
  }

  function delimiter() {
    const value = take();
    if (value === '.') return '';
    if (value === '\\|') return '‖';
    if (/^\\[{}]$/.test(value)) return value[1];
    if (/^[()[\]|⟨⟩‖⌊⌋⌈⌉]$/.test(value)) return value;
    const mapped = value.startsWith('\\') && MATH_DELIMITERS.get(value.slice(1));
    if (!mapped) throw invalid;
    return mapped;
  }

  function fenced(content, left, right) {
    if (!left && !right) return content;
    const row = mathElement('mrow');
    if (left) row.append(mathOperator(left, true));
    row.append(content);
    if (right) row.append(mathOperator(right, true));
    return row;
  }

  function table(depth, displayStyle) {
    const name = rawGroup(/^[a-zA-Z]+\*?$/);
    if (!MATH_ENVIRONMENTS.has(name)) throw invalid;
    const columns = name === 'array' ? rawGroup(/^[lcr|]{1,24}$/).replace(/\|/g, '') : '';
    if (name === 'array' && !columns) throw invalid;
    if (name.startsWith('alignat') || name === 'alignedat') rawGroup(/^[1-9]\d?$/);
    const layout = mathElement('mtable');
    const isCases = name === 'cases' || name === 'dcases';
    const aligned = MATH_ALIGNMENTS.has(name);
    const singleColumn = /^(?:gather|equation)/.test(name);
    const maxColumns = singleColumn ? 1 : isCases ? 2 : columns.length || 24;
    for (let rowIndex = 0; rowIndex < 64; rowIndex += 1) {
      const row = mathElement('mtr');
      for (let column = 0; column < maxColumns; column += 1) {
        const wrap = sequence(depth + 1, value => value === '&' || value === '\\\\' || value === '\\end',
          name === 'dcases' || aligned || (singleColumn && displayStyle));
        const cell = mathElement('mtd', wrap);
        const alignment = columns[column] || (isCases ? 'l' : aligned ? (column % 2 ? 'l' : 'r') : 'c');
        cell.setAttribute('class', `md-math-${alignment}`);
        row.append(cell);
        if (nextToken() !== '&') break;
        take();
        if (column + 1 === maxColumns) throw invalid;
      }
      layout.append(row);
      if (nextToken() === '\\\\') {
        take();
        const gap = input.slice(index).match(/^\s*\[\s*-?\d+(?:\.\d+)?(?:em|ex|pt|px|mm|cm)\s*\]/);
        if (gap) index += gap[0].length;
        if (nextToken() !== '\\end') continue;
      }
      if (take() !== '\\end' || rawGroup(/^[a-zA-Z]+\*?$/) !== name) throw invalid;
      const [left, right] = MATH_ENVIRONMENTS.get(name);
      return fenced(name === 'smallmatrix' ? styled(layout, false, '+1')
        : (name === 'dcases' || aligned) ? styled(layout, true) : layout, left, right);
    }
    throw invalid;
  }

  function atom(depth, single = false, displayStyle = false) {
    if (depth > 24) throw invalid;
    const value = single && /^\d$/.test(peek() || '') ? input[index++] : take();
    if (value === '{') {
      const row = sequence(depth + 1, undefined, displayStyle);
      if (take() !== '}') throw invalid;
      return row;
    }
    if (value === '\\left') {
      const left = delimiter();
      const content = mathElement('mrow');
      const end = command => command === '\\middle' || command === '\\right';
      if (left) content.append(mathOperator(left, true));
      content.append(sequence(depth + 1, end, displayStyle));
      while (nextToken() === '\\middle') {
        take();
        const middle = delimiter();
        if (middle) content.append(mathOperator(middle, true));
        content.append(sequence(depth + 1, end, displayStyle));
      }
      if (take() !== '\\right') throw invalid;
      const right = delimiter();
      // Keep middle delimiters in the same row as the outer fences.
      if (right) content.append(mathOperator(right, true));
      return content;
    }
    if (value === '\\begin') return table(depth, displayStyle);
    if (value === '\\sqrt') {
      if (peek() !== '[') return mathElement('msqrt', atom(depth + 1, true));
      take();
      const degree = sequence(depth + 1, part => part === ']');
      if (take() !== ']') throw invalid;
      return mathElement('mroot', atom(depth + 1, true), degree);
    }
    if (['\\frac', '\\dfrac', '\\tfrac', '\\binom', '\\dbinom', '\\tbinom'].includes(value)) {
      let fraction = mathElement('mfrac', atom(depth + 1, true), atom(depth + 1, true));
      if (value.endsWith('binom')) {
        fraction.setAttribute('linethickness', '0');
        fraction = fenced(fraction, '(', ')');
      }
      return value[1] === 'd' ? styled(fraction, true) : value[1] === 't' ? styled(fraction, false) : fraction;
    }
    if (['\\text', '\\mbox', '\\textnormal', '\\operatorname', '\\tag'].includes(value)) {
      const starred = (value === '\\operatorname' || value === '\\tag') && peek() === '*';
      if (starred) take();
      peek();
      textGroup.lastIndex = index;
      const text = textGroup.exec(input);
      if (!text) throw invalid;
      index = textGroup.lastIndex;
      const label = text[1].replace(/\\([{}\\%$#_&])/g, '$1');
      const element = mathElement(value === '\\operatorname' ? 'mo' : 'mtext',
        value === '\\tag' && !starred ? ` (${label})` : label);
      if (value === '\\operatorname' && starred) operatorLimits.add(element);
      if (value === '\\tag') element.setAttribute('class', 'md-math-tag');
      return element;
    }
    if (MATH_SPACES.has(value)) {
      const space = mathElement('mspace');
      space.setAttribute('width', MATH_SPACES.get(value));
      return space;
    }
    const name = value.slice(1);
    if (value.startsWith('\\')) {
      if (MATH_ALPHABETS.has(name) || name === 'bm') {
        const previous = alphabet;
        alphabet = MATH_ALPHABETS.get(name === 'bm' ? 'boldsymbol' : name);
        const content = atom(depth + 1, true, displayStyle);
        alphabet = previous;
        return content;
      }
      if (MATH_ACCENTS.has(name)) {
        const below = name.startsWith('under');
        const accent = mathElement('mo', MATH_ACCENTS.get(name));
        const wide = /^(?:over|under|wide)/.test(name);
        accent.setAttribute('stretchy', String(wide));
        const accented = mathElement(below ? 'munder' : 'mover', atom(depth + 1, true), accent);
        accented.setAttribute(below ? 'accentunder' : 'accent', 'true');
        if (name.endsWith('brace')) operatorLimits.add(accented);
        return accented;
      }
      if (['overset', 'stackrel', 'underset'].includes(name)) {
        const script = atom(depth + 1, true);
        return mathElement(name === 'underset' ? 'munder' : 'mover', atom(depth + 1, true), script);
      }
      if (name === 'not') {
        const relation = take();
        const symbol = relation.startsWith('\\') ? MATH_OPERATORS.get(relation.slice(1)) : relation;
        if (!symbol || !/^[\p{Sm}=<>]$/u.test(symbol)) throw invalid;
        const negations = { '=': '≠', '∈': '∉', '∋': '∌', '≡': '≢', '⊂': '⊄', '⊆': '⊈', '∥': '∦', '∣': '∤' };
        return mathOperator(negations[symbol] || `${symbol}\u0338`);
      }
      if (name === 'boxed' || name === 'phantom') {
        const child = atom(depth + 1, true, displayStyle);
        const wrapper = mathElement(name === 'boxed' ? 'mrow' : 'mphantom', child);
        if (name === 'boxed') wrapper.setAttribute('class', 'md-math-box');
        return wrapper;
      }
      if (name === 'substack') {
        if (take() !== '{') throw invalid;
        const layout = mathElement('mtable');
        for (let rowIndex = 0; rowIndex < 64; rowIndex += 1) {
          const line = sequence(depth + 1, part => part === '\\\\', false);
          layout.append(mathElement('mtr', mathElement('mtd', line)));
          const separator = take();
          if (separator === '}') return styled(layout, false, '1');
          if (separator !== '\\\\') throw invalid;
        }
        throw invalid;
      }
      if (name === 'xrightarrow' || name === 'xleftarrow') {
        let below;
        if (peek() === '[') {
          take();
          below = sequence(depth + 1, part => part === ']');
          if (take() !== ']') throw invalid;
        }
        const arrow = mathOperator(name === 'xrightarrow' ? '→' : '←', true);
        const above = atom(depth + 1, true);
        return below ? mathElement('munderover', arrow, below, above) : mathElement('mover', arrow, above);
      }
      if (/^(?:big|Big|bigg|Bigg)[lmr]?$/.test(name)) {
        const sizes = { big: '1.2em', Big: '1.5em', bigg: '1.8em', Bigg: '2.2em' };
        const content = delimiter();
        if (!content) return mathElement('mrow');
        const operator = mathOperator(content, true);
        const size = sizes[name.replace(/[lmr]$/, '')];
        operator.setAttribute('minsize', size);
        operator.setAttribute('maxsize', size);
        return operator;
      }
      if (MATH_IDENTIFIERS.has(name)) return letter(MATH_IDENTIFIERS.get(name));
      if (MATH_OPERATORS.has(name)) return mathOperator(MATH_OPERATORS.get(name));
      if (MATH_FUNCTIONS.has(name)) return mathElement('mo', name);
      if (MATH_DELIMITERS.has(name)) return mathOperator(MATH_DELIMITERS.get(name));
      if (name === 'notag' || name === 'nonumber') return mathElement('mrow');
      if (name === '|') return mathOperator('‖');
      if (/^[{}%$#&_!]$/.test(name)) return name === '!' ? mathElement('mrow') : mathOperator(name);
      throw invalid;
    }
    if (/^\d/.test(value)) {
      const digits = alphabet?.[2];
      return mathElement('mn', digits ? value.replace(/\d/g, digit => String.fromCodePoint(digits + Number(digit))) : value);
    }
    if (/^\p{L}$/u.test(value)) return letter(value);
    if (/^[+\-−*=<>()[\]|!.,:;/\p{Sm}]$/u.test(value)) return mathOperator(value === '-' ? '−' : value);
    throw invalid;
  }

  function sequence(depth, stop = () => false, displayStyle = display, allowInfix = true) {
    if (depth > 24) throw invalid;
    const row = mathElement('mrow');
    let command;
    while ((command = nextToken()) && command !== '}' && !stop(command)) {
      if (['\\over', '\\atop', '\\choose'].includes(command)) {
        if (!allowInfix) throw invalid;
        take();
        const fraction = mathElement('mfrac', row, sequence(depth + 1, stop, false, false));
        if (command !== '\\over') fraction.setAttribute('linethickness', '0');
        return command === '\\choose' ? fenced(fraction, '(', ')') : fraction;
      }
      if (['\\displaystyle', '\\textstyle', '\\scriptstyle', '\\scriptscriptstyle'].includes(command)) {
        take();
        const large = command === '\\displaystyle';
        const level = command === '\\scriptstyle' ? '1' : command === '\\scriptscriptstyle' ? '2' : '0';
        row.append(styled(sequence(depth + 1, stop, large, allowInfix), large, level));
        break;
      }
      const base = atom(depth, false, displayStyle);
      let sub;
      let sup;
      let primes = '';
      let limits = operatorLimits.has(base) && /brace$/.test(command)
        || (displayStyle && (operatorLimits.has(base) || MATH_LIMITS.has(command.slice(1))));
      let modifier = nextToken();
      if (['\\limits', '\\nolimits', '\\displaylimits'].includes(modifier)) {
        take();
        limits = modifier === '\\limits' || (modifier === '\\displaylimits' && displayStyle);
      }
      while ((modifier = nextToken()) && ['_', '^', "'", '′', '″', '‴'].includes(modifier)) {
        take();
        if (modifier === '_' || modifier === '^') {
          if ((modifier === '_' && sub) || (modifier === '^' && sup)) throw invalid;
          if (modifier === '_') sub = atom(depth + 1, true);
          else sup = atom(depth + 1, true);
        } else {
          primes += modifier === "'" ? '′' : modifier;
        }
      }
      if (primes) {
        const prime = mathOperator(primes);
        sup = sup ? mathElement('mrow', prime, sup) : prime;
      }
      row.append(sub && sup ? mathElement(limits ? 'munderover' : 'msubsup', base, sub, sup)
        : sub ? mathElement(limits ? 'munder' : 'msub', base, sub)
          : sup ? mathElement(limits ? 'mover' : 'msup', base, sup) : base);
    }
    return row;
  }

  try {
    const row = sequence(0);
    if (peek()) return null;
    const math = mathElement('math', row);
    if (display) math.setAttribute('display', 'block');
    return math;
  } catch (error) {
    if (error !== invalid) throw error;
    return null;
  }
}

function matchInlineMath(text, start) {
  const dollar = text[start] === '$';
  if (dollar ? (text[start - 1] === '$' || !/[^\s$]/.test(text[start + 1] || ''))
    : !text.startsWith('\\(', start)) return null;
  const body = start + (dollar ? 1 : 2);
  for (let index = body; index < text.length && index - body <= MATH_SOURCE_LIMIT; index += 1) {
    if (text[index] === '`') return null;
    if (text[index] === '\\') {
      if (!dollar && text[index + 1] === ')') return { body, end: index, after: index + 2 };
      if (!dollar && text[index + 1] === '(') return null;
      index += 1;
    } else if (dollar && text[index] === '$') {
      if (index > body && !/\s/.test(text[index - 1]) && !/[\d$]/.test(text[index + 1] || '')) {
        return { body, end: index, after: index + 1 };
      }
      return null;
    }
  }
  return null;
}

function appendInlineMarkdown(parent, text, depth = 0, inLink = false) {
  if (!text) return;
  if (depth > 12) {
    parent.append(document.createTextNode(text));
    return;
  }
  let index = 0;
  let buffer = '';
  const flush = () => {
    if (buffer) {
      parent.append(document.createTextNode(buffer));
      buffer = '';
    }
  };

  while (index < text.length) {
    const character = text[index];

    if (character === '$' || character === '\\') {
      const match = matchInlineMath(text, index);
      if (match) {
        flush();
        parent.append(buildMarkdownMath(text.slice(match.body, match.end), false)
          || document.createTextNode(text.slice(index, match.after)));
        index = match.after;
        continue;
      }
      if (text.startsWith('\\(', index) || text.startsWith('\\[', index)) {
        buffer += text.slice(index, index + 2);
        index += 2;
        continue;
      }
    }

    if (character === '\\' && index + 1 < text.length && /[\\`*{}\[\]()#+\-.!_>~|$]/.test(text[index + 1])) {
      buffer += text[index + 1];
      index += 2;
      continue;
    }

    if (character === '!' && text[index + 1] === '[') {
      MARKDOWN_IMAGE.lastIndex = index;
      const image = MARKDOWN_IMAGE.exec(text);
      if (image) {
        flush();
        appendMarkdownImage(parent, image[1].replace(/\\([\[\]\\])/g, '$1'),
          image[2] ?? image[3], image[4] ?? image[5], inLink);
        index += image[0].length;
        continue;
      }
    }

    if (character === '`') {
      let run = 1;
      while (text[index + run] === '`') run += 1;
      const marker = '`'.repeat(run);
      const end = text.indexOf(marker, index + run);
      if (end > index + run) {
        const content = text.slice(index + run, end).replace(/\n/g, ' ');
        flush();
        const code = node('code', '', content);
        parent.append(code);
        index = end + run;
        continue;
      }
    }

    if (character === '[' && !inLink) {
      const close = text.indexOf('](', index + 1);
      if (close > index) {
        const end = text.indexOf(')', close + 2);
        if (end > close) {
          const label = text.slice(index + 1, close);
          const target = text.slice(close + 2, end).trim().split(/\s+/)[0];
          flush();
          appendMarkdownLink(parent, label, target, depth);
          index = end + 1;
          continue;
        }
      }
    }

    if (text.startsWith('**', index) || text.startsWith('__', index)) {
      const delimiter = text.slice(index, index + 2);
      const end = text.indexOf(delimiter, index + 2);
      if (end > index + 2) {
        flush();
        const strong = node('strong');
        appendInlineMarkdown(strong, text.slice(index + 2, end), depth + 1, inLink);
        parent.append(strong);
        index = end + 2;
        continue;
      }
    }

    if (text.startsWith('~~', index)) {
      const end = text.indexOf('~~', index + 2);
      if (end > index + 2) {
        flush();
        const deleted = node('del');
        appendInlineMarkdown(deleted, text.slice(index + 2, end), depth + 1, inLink);
        parent.append(deleted);
        index = end + 2;
        continue;
      }
    }

    if (character === '_') {
      const previous = index > 0 ? text[index - 1] : '';
      if (previous && isWordChar(previous)) {
        buffer += character;
        index += 1;
        continue;
      }
      let end = -1;
      for (let cursor = index + 1; cursor < text.length; cursor += 1) {
        if (text[cursor] === '_'
          && !/\s/.test(text[cursor - 1])
          && (cursor + 1 >= text.length || !isWordChar(text[cursor + 1]))) {
          end = cursor;
          break;
        }
      }
      if (end > index + 1 && !/\s/.test(text[index + 1])) {
        flush();
        const emphasis = node('em');
        appendInlineMarkdown(emphasis, text.slice(index + 1, end), depth + 1, inLink);
        parent.append(emphasis);
        index = end + 1;
        continue;
      }
    }

    if (character === '*' && text[index + 1] !== '*') {
      const end = text.indexOf('*', index + 1);
      if (end > index + 1 && !/\s/.test(text[index + 1]) && !/\s/.test(text[end - 1])) {
        flush();
        const emphasis = node('em');
        appendInlineMarkdown(emphasis, text.slice(index + 1, end), depth + 1, inLink);
        parent.append(emphasis);
        index = end + 1;
        continue;
      }
    }

    if (!inLink
      && (text.startsWith('http://', index) || text.startsWith('https://', index))
      && (index === 0 || !isWordChar(text[index - 1]))) {
      const match = text.slice(index).match(/^https?:\/\/[^\s<>()]+/);
      if (match) {
        let url = match[0];
        const trailing = url.match(/[.,;:!?]+$/);
        if (trailing) url = url.slice(0, -trailing[0].length);
        if (url.length > 8) {
          flush();
          appendMarkdownLink(parent, url, url, depth);
          index += url.length;
          continue;
        }
      }
    }

    buffer += character;
    index += 1;
  }
  flush();
}

function leadingIndent(line) {
  let width = 0;
  for (const character of line) {
    if (character === ' ') width += 1;
    else if (character === '\t') width += 4;
    else break;
  }
  return width;
}

function stripIndent(line, amount) {
  let index = 0;
  let removed = 0;
  while (index < line.length && removed < amount) {
    if (line[index] === ' ') {
      removed += 1;
      index += 1;
    } else if (line[index] === '\t') {
      removed += 4;
      index += 1;
    } else {
      break;
    }
  }
  return line.slice(index);
}

function matchFence(line) {
  const match = line.match(/^\s{0,3}(`{3,}|~{3,})(.*)$/);
  if (!match) return null;
  if (match[1][0] === '`' && match[2].includes('`')) return null;
  return { marker: match[1], info: match[2].trim() };
}

function matchHeading(line) {
  return line.match(/^\s{0,3}(#{1,6})\s+(.*)$/);
}

function isHorizontalRule(line) {
  return /^\s{0,3}(?:(?:\*\s*){3,}|(?:-\s*){3,}|(?:_\s*){3,})$/.test(line);
}

function matchBlockquote(line) {
  return /^\s{0,3}>\s?/.test(line);
}

function matchListItem(line) {
  const match = line.match(/^(\s*)([-+*]|\d+[.)])\s+(.*)$/);
  if (!match) return null;
  return {
    indent: leadingIndent(line),
    ordered: /\d/.test(match[2]),
    start: Number.parseInt(match[2], 10) || 1,
    text: match[3],
  };
}

function splitTableRow(line) {
  let text = line.trim();
  if (text.startsWith('|')) text = text.slice(1);
  if (text.endsWith('|')) text = text.slice(0, -1);
  const cells = [];
  let current = '';
  for (let index = 0; index < text.length; index += 1) {
    const character = text[index];
    const math = (character === '$' || character === '\\') && matchInlineMath(text, index);
    if (math) {
      current += text.slice(index, math.after);
      index = math.after - 1;
    } else if (character === '\\' && index + 1 < text.length) {
      current += text.slice(index, index + 2);
      index += 1;
    } else if (character === '|') {
      cells.push(current);
      current = '';
    } else {
      current += character;
    }
  }
  cells.push(current);
  return cells;
}

function tableSeparator(line) {
  if (!line.includes('|')) return null;
  const cells = splitTableRow(line).map((cell) => cell.trim());
  if (!cells.length) return null;
  const alignments = [];
  for (const cell of cells) {
    const match = cell.match(/^(:?)-{3,}(:?)$/);
    if (!match) return null;
    alignments.push(match[1] && match[2] ? 'center' : match[1] ? 'left' : match[2] ? 'right' : '');
  }
  return alignments;
}

function startsMarkdownBlock(lines, index) {
  const line = lines[index];
  if (!line || !line.trim()) return true;
  if (matchFence(line) || matchHeading(line) || isHorizontalRule(line) || matchBlockquote(line) || matchListItem(line)
    || matchDisplayMath(lines, index)) {
    return true;
  }
  return line.includes('|') && index + 1 < lines.length && tableSeparator(lines[index + 1]) !== null;
}

function matchDisplayMath(lines, start) {
  const first = lines[start].trim();
  const name = first.match(/^\\begin\{([a-zA-Z]+\*?)\}/)?.[1];
  const environment = MATH_ENVIRONMENTS.has(name) ? name : null;
  const open = first.startsWith('$$') ? '$$' : first.startsWith('\\[') ? '\\[' : null;
  if (!open && !environment) return null;
  if (first.length > MATH_SOURCE_LIMIT + 4) return null;
  if (environment && !open) {
    let depth = 0;
    let size = 0;
    for (let index = start; index < lines.length; index += 1) {
      const line = lines[index].trim();
      size += lines[index].length + 1;
      if (size > MATH_SOURCE_LIMIT || !line || matchFence(line)) return null;
      for (const match of line.matchAll(/\\(begin|end)\{([a-zA-Z]+\*?)\}/g)) {
        if (match[2] !== environment) continue;
        depth += match[1] === 'begin' ? 1 : -1;
        if (depth === 0) {
          if (match.index + match[0].length !== line.length) return null;
          return { source: lines.slice(start, index + 1).join('\n'), end: index };
        }
      }
    }
    return null;
  }
  const close = open === '$$' ? '$$' : '\\]';
  if (first.length >= 4 && first.endsWith(close)) {
    return { source: first.slice(2, -2), end: start };
  }
  const source = [first.slice(2)];
  let size = source[0].length;
  for (let index = start + 1; index < lines.length; index += 1) {
    const line = lines[index].trimEnd();
    size += line.length + 1;
    if (size > MATH_SOURCE_LIMIT || !line.trim() || matchFence(line)) return null;
    if (line.endsWith(close)) {
      source.push(line.slice(0, -2));
      return { source: source.join('\n'), end: index };
    }
    source.push(line);
  }
  return null;
}

const CODE_KEYWORDS = new Set((
  'abstract and as assert async await begin break case catch chan class const continue crate def default defer delete do done elif else elseif end enum esac except export extends extern false fi finally fn for foreach from func function global go if impl implements import in include instanceof interface is let local loop map match mod module mut namespace new nil none not null of on or package pass private protected pub public raise range ref require return select self set static struct super switch then this throw throws trait true try type typeof unless unsafe until use using var void when where while with yield'
).split(' '));
const CODE_HIGHLIGHT_CHARS = 20_000;
const CODE_HIGHLIGHT_TOKENS = 4_000;
const CODE_LINE_HASH = /^(?:py|py3|python3?|rb|ruby|sh|bash|zsh|shell|fish|yaml|yml|toml|perl|r|makefile|dockerfile|ini|conf|coffee|elixir|exs?)$/;
const CODE_LINE_DASH = /^(?:sql|lua|hs|haskell|elm|ada)$/;
const CODE_MARKUP = /^(?:html?|xml|svg|vue|svelte|jsx|tsx)$/;
const CODE_PLAIN = /^(?:text|txt|plain|plaintext|none|markdown|md|diff|patch|log)$/;
const CODE_CSS = /^(?:css|scss|less|sass|styl)$/;

function codeLineComment(language) {
  if (CODE_LINE_HASH.test(language)) return '#';
  if (CODE_LINE_DASH.test(language)) return '--';
  if (CODE_MARKUP.test(language) && !/^(?:jsx|tsx)$/.test(language)) return '';
  return '//';
}

function codeTokens(source, language) {
  const lang = String(language || '').toLowerCase().replace(/^language-/, '');
  if (!lang || CODE_PLAIN.test(lang) || source.length > CODE_HIGHLIGHT_CHARS) return null;
  const line = codeLineComment(lang);
  const markup = CODE_MARKUP.test(lang);
  const css = CODE_CSS.test(lang);
  const parts = [
    '/\\*[\\s\\S]*?\\*/',
    '<!--[\\s\\S]*?-->',
    line ? `${line}[^\\n]*` : '',
    '"""[\\s\\S]*?"""',
    "'''[\\s\\S]*?'''",
    '"(?:\\\\[\\s\\S]|[^"\\\\\\n])*"',
    "'(?:\\\\[\\s\\S]|[^'\\\\\\n])*'",
    '`(?:\\\\[\\s\\S]|[^`\\\\])*`',
    '@[A-Za-z_$][\\w$]*',
    '\\$[A-Za-z_][\\w]*',
    css ? '#[0-9a-fA-F]{3,8}\\b' : '',
    '\\b(?:0[xX][\\da-fA-F]+|\\d+(?:\\.\\d+)?(?:[eE][+-]?\\d+)?)\\b',
    markup ? '</?[A-Za-z][\\w:-]*' : '',
    '[A-Za-z_$][\\w$]*',
  ].filter(Boolean);
  const pattern = new RegExp(parts.join('|'), 'g');
  const tokens = [];
  let last = 0;
  let match;
  while ((match = pattern.exec(source))) {
    if (tokens.length >= CODE_HIGHLIGHT_TOKENS) return null;
    if (match.index > last) tokens.push(['', source.slice(last, match.index)]);
    const text = match[0];
    let kind = '';
    if (text.startsWith('/*') || text.startsWith('<!--') || (line && text.startsWith(line))) {
      kind = 'cmt';
    } else if (/^["'`]/.test(text)) {
      kind = 'str';
    } else if (text.startsWith('@') || text.startsWith('$')) {
      kind = 'fn';
    } else if ((css && text.startsWith('#')) || /^(?:0[xX]|\d)/.test(text)) {
      kind = 'num';
    } else if (text.startsWith('<')) {
      kind = 'tag';
    } else if (CODE_KEYWORDS.has(text.toLowerCase())) {
      kind = 'kw';
    } else if (/^\s*\(/.test(source.slice(pattern.lastIndex, pattern.lastIndex + 8))) {
      kind = 'fn';
    }
    tokens.push([kind, text]);
    last = pattern.lastIndex;
  }
  if (last < source.length) tokens.push(['', source.slice(last)]);
  return tokens;
}

function appendHighlightedCode(code, source, language) {
  const tokens = codeTokens(source, language);
  if (!tokens) {
    code.textContent = source;
    return;
  }
  for (const [kind, text] of tokens) {
    if (kind) code.append(node('span', `md-${kind}`, text));
    else code.append(document.createTextNode(text));
  }
}

function appendMarkdownBlocks(parent, lines) {
  let index = 0;
  while (index < lines.length) {
    const line = lines[index];
    if (!line.trim()) {
      index += 1;
      continue;
    }

    const fence = matchFence(line);
    if (fence) {
      const markerCharacter = fence.marker[0];
      let end = index + 1;
      let closed = false;
      while (end < lines.length) {
        const close = lines[end].match(/^\s{0,3}(`{3,}|~{3,})\s*$/);
        if (close && close[1][0] === markerCharacter && close[1].length >= fence.marker.length) {
          closed = true;
          break;
        }
        end += 1;
      }
      const codeBlock = node('div', 'md-code-block');
      const language = fence.info.split(/\s+/)[0];
      const source = lines.slice(index + 1, end).join('\n');
      const header = node('div', 'md-code-header');
      header.append(node('span', 'md-code-lang', language || 'Code block'), copyButton(source, 'Copy code'));
      const pre = node('pre');
      const code = node('code');
      appendHighlightedCode(code, source, language);
      pre.append(code);
      codeBlock.append(header, pre);
      parent.append(codeBlock);
      index = closed ? end + 1 : lines.length;
      continue;
    }

    const displayMath = matchDisplayMath(lines, index);
    if (displayMath) {
      const math = buildMarkdownMath(displayMath.source, true);
      if (math) {
        const wrapper = node('div', 'md-math-display');
        wrapper.append(math);
        parent.append(wrapper);
      } else {
        parent.append(node('p', 'md-math-source', lines.slice(index, displayMath.end + 1).join('\n')));
      }
      index = displayMath.end + 1;
      continue;
    }

    const heading = matchHeading(line);
    if (heading) {
      const level = Math.min(6, heading[1].length);
      const title = heading[2].replace(/\s+#+\s*$/, '');
      const element = node(`h${level}`);
      appendInlineMarkdown(element, title);
      parent.append(element);
      index += 1;
      continue;
    }

    if (isHorizontalRule(line)) {
      parent.append(node('hr'));
      index += 1;
      continue;
    }

    if (matchBlockquote(line)) {
      const inner = [];
      while (index < lines.length && matchBlockquote(lines[index])) {
        inner.push(lines[index].replace(/^\s{0,3}>\s?/, ''));
        index += 1;
      }
      const quote = node('blockquote');
      appendMarkdownBlocks(quote, inner);
      parent.append(quote);
      continue;
    }

    if (line.includes('|') && index + 1 < lines.length) {
      const alignments = tableSeparator(lines[index + 1]);
      const headerCells = splitTableRow(line);
      if (alignments && alignments.length === headerCells.length) {
        const wrap = node('div', 'md-table-wrap');
        const table = node('table');
        const head = node('thead');
        const headRow = node('tr');
        headerCells.forEach((cell, column) => {
          const th = node('th', alignments[column] ? `md-align-${alignments[column]}` : '');
          appendInlineMarkdown(th, cell.trim());
          headRow.append(th);
        });
        head.append(headRow);
        table.append(head);
        index += 2;
        const body = node('tbody');
        while (index < lines.length && lines[index].trim() && lines[index].includes('|')) {
          const cells = splitTableRow(lines[index]);
          const row = node('tr');
          for (let column = 0; column < headerCells.length; column += 1) {
            const td = node('td', alignments[column] ? `md-align-${alignments[column]}` : '');
            appendInlineMarkdown(td, (cells[column] || '').trim());
            row.append(td);
          }
          body.append(row);
          index += 1;
        }
        if (body.childElementCount) table.append(body);
        wrap.append(table);
        parent.append(wrap);
        continue;
      }
    }

    const item = matchListItem(line);
    if (item) {
      const baseIndent = item.indent;
      const ordered = item.ordered;
      const list = node(ordered ? 'ol' : 'ul');
      if (ordered && item.start !== 1) list.start = item.start;
      while (index < lines.length) {
        const current = matchListItem(lines[index]);
        if (!current || current.indent !== baseIndent || current.ordered !== ordered) break;
        const content = [current.text];
        index += 1;
        while (index < lines.length) {
          if (!lines[index].trim()) {
            if (index + 1 < lines.length && leadingIndent(lines[index + 1]) > baseIndent) {
              content.push('');
              index += 1;
              continue;
            }
            break;
          }
          const next = matchListItem(lines[index]);
          if (next && leadingIndent(lines[index]) === baseIndent) break;
          if (leadingIndent(lines[index]) > baseIndent) {
            content.push(stripIndent(lines[index], baseIndent + 2));
            index += 1;
            continue;
          }
          break;
        }
        const listItem = node('li');
        let itemText = content.join('\n');
        const task = itemText.match(/^\[([ xX])\]\s+([\s\S]*)$/);
        if (task) {
          listItem.classList.add('md-task');
          const checkbox = document.createElement('input');
          checkbox.type = 'checkbox';
          checkbox.disabled = true;
          checkbox.checked = task[1].toLowerCase() === 'x';
          listItem.append(checkbox);
          itemText = task[2];
        }
        itemText.split('\n').forEach((part, lineIndex) => {
          if (lineIndex) listItem.append(document.createElement('br'));
          appendInlineMarkdown(listItem, part);
        });
        list.append(listItem);
      }
      parent.append(list);
      continue;
    }

    const paragraph = node('p');
    const start = index;
    index += 1;
    while (index < lines.length && !startsMarkdownBlock(lines, index)) index += 1;
    for (let lineIndex = start; lineIndex < index; lineIndex += 1) {
      if (lineIndex > start) paragraph.append(document.createElement('br'));
      appendInlineMarkdown(paragraph, lines[lineIndex].trim());
    }
    parent.append(paragraph);
  }
}

function renderMarkdown(container, text, projectSession = null) {
  flushText();
  container.replaceChildren();
  appendMarkdownBlocks(container, text.replace(/\r\n?/g, '\n').split('\n'));
  if (projectSession && state.credential) observeProjectImages(container, projectSession);
}

function assistantWarning(record) {
  if (!record.truncated) return;
  record.prose.append(node('span', 'inline-warning', 'Message truncated in this view.'));
}

function renderAssistant(record, final) {
  if (!record) return;
  if (record.renderTimer) {
    clearTimeout(record.renderTimer);
    record.renderTimer = 0;
  }
  const useMarkdown = final || record.text.length <= LIVE_MARKDOWN_LIMIT;
  if (record.renderedLength === record.text.length
    && record.finalized === final
    && record.mdRendered === useMarkdown) {
    return;
  }
  flushText();
  record.textNode = null;
  if (useMarkdown) {
    record.mdRendered = true;
    record.prose.classList.remove('plain-text');
    renderMarkdown(record.prose, record.text, final ? state.session : null);
  } else {
    record.mdRendered = false;
    record.prose.classList.add('plain-text');
    record.textNode = document.createTextNode(record.text);
    record.prose.replaceChildren(record.textNode);
  }
  assistantWarning(record);
  record.renderedLength = record.text.length;
  record.finalized = final;
  if (state.pinned) {
    if (final) scrollToBottomSoon();
    else scrollToBottom();
  }
  updateJumpLatest();
}

function scheduleAssistantRender(record) {
  if (record.renderTimer) return;
  record.renderTimer = setTimeout(() => {
    record.renderTimer = 0;
    renderAssistant(record, false);
  }, MARKDOWN_RENDER_DELAY_MS);
}

/* Assistant text */

function markStreamingDone() {
  for (const record of state.reasoningItems.values()) {
    record.card.dataset.streaming = 'false';
    record.label.textContent = 'Thoughts';
  }
  for (const record of state.assistantItems.values()) {
    record.article.dataset.streaming = 'false';
    renderAssistant(record, true);
  }
}

function appendAssistantText(detail) {
  const text = typeof detail.text === 'string' ? detail.text : '';
  if (!text) return;
  const key = `${detail.turn ?? ''}:${detail.item ?? ''}`;
  let record = state.assistantItems.get(key);
  if (!record) {
    markStreamingDone();
    const article = node('article', 'message assistant');
    if (continuesAssistantReply()) article.dataset.continued = 'true';
    article.dataset.streaming = 'true';
    const head = node('div', 'message-head');
    head.append(node('span', 'message-author', 'NXA'));
    const body = node('div', 'message-body');
    const prose = node('div', 'prose plain-text');
    const textNode = document.createTextNode('');
    prose.append(textNode);
    body.append(prose);
    article.append(head, body);
    appendNode(article);
    record = {
      article,
      prose,
      textNode,
      text: '',
      chars: 0,
      truncated: false,
      mdRendered: false,
      renderTimer: 0,
      renderedLength: -1,
      finalized: false,
    };
    state.assistantItems.set(key, record);
  }
  record.article.dataset.streaming = 'true';
  record.finalized = false;
  if (record.chars >= MAX_ASSISTANT_CHARS) {
    if (!record.truncated) {
      flushText();
      record.truncated = true;
      assistantWarning(record);
    }
    return;
  }
  const remaining = MAX_ASSISTANT_CHARS - record.chars;
  const piece = text.length > remaining ? clip(text, remaining) : text;
  record.text += piece;
  record.chars += piece.length;
  if (piece.length < text.length) record.truncated = true;

  if (!record.mdRendered) {
    queueText(record.textNode, piece);
    if (record.text.length <= LIVE_MARKDOWN_LIMIT) scheduleAssistantRender(record);
  } else if (record.text.length <= LIVE_MARKDOWN_LIMIT) {
    scheduleAssistantRender(record);
  } else {
    if (record.renderTimer) {
      clearTimeout(record.renderTimer);
      record.renderTimer = 0;
    }
    flushText();
    record.mdRendered = false;
    record.prose.classList.add('plain-text');
    record.textNode = document.createTextNode(record.text);
    record.prose.replaceChildren(record.textNode);
    assistantWarning(record);
    if (state.pinned) scrollToBottom();
  }
}

/* Live reasoning (historical reasoning remains hidden). */

function scrollReasoning(record) {
  record.preview.scrollTop = record.preview.scrollHeight;
  if (record.card.open && record.follow) record.body.scrollTop = record.body.scrollHeight;
}

function appendReasoning(detail) {
  const text = typeof detail.text === 'string' ? detail.text : '';
  if (!text) return;
  const key = `${detail.turn ?? ''}:${detail.item ?? ''}`;
  let record = state.reasoningItems.get(key);
  if (!record) {
    markStreamingDone();
    const card = node('details', 'tool-card reasoning-card');
    card.open = false;
    const summary = node('summary', 'reasoning-summary');
    const label = node('span', 'tool-name reasoning-label', 'Thinking…');
    const preview = node('span', 'reasoning-preview');
    preview.setAttribute('aria-hidden', 'true');
    const previewText = document.createTextNode('');
    preview.append(previewText);
    summary.append(label, preview);
    const body = node('div', 'reasoning-body');
    body.tabIndex = 0;
    body.setAttribute('role', 'region');
    body.setAttribute('aria-label', 'Live thinking');
    const textNode = document.createTextNode('');
    body.append(textNode);
    const warning = node('p', 'reasoning-limit', 'Thinking display limit reached; further text is not shown.');
    warning.hidden = true;
    card.append(summary, body, warning);
    record = { card, label, preview, previewText, body, textNode, warning, chars: 0, follow: true };
    card.addEventListener('toggle', () => {
      record.follow = true;
      requestAnimationFrame(() => {
        scrollReasoning(record);
        if (state.pinned) scrollToBottom();
      });
    });
    body.addEventListener('scroll', () => {
      record.follow = body.scrollHeight - body.scrollTop - body.clientHeight < 48;
    });
    appendNode(card);
    state.reasoningItems.set(key, record);
  }
  record.card.dataset.streaming = 'true';
  record.label.textContent = 'Thinking…';
  const remaining = MAX_ASSISTANT_CHARS - record.chars;
  const piece = text.slice(0, remaining);
  record.chars += piece.length;
  if (piece.length < text.length) record.warning.hidden = false;
  if (piece) {
    queueText(record.previewText, piece);
    queueText(record.textNode, piece);
  }
}

function appendContextNotice(detail) {
  const removed = Number.isFinite(detail.removed_items) ? detail.removed_items : 'some';
  const method = typeof detail.method === 'string' ? detail.method : 'unknown method';
  const retainedItems = Number.isFinite(detail.retained_items) ? detail.retained_items : null;
  const itemLimit = Number.isFinite(detail.item_limit) ? detail.item_limit : null;
  const retainedBytes = Number.isFinite(detail.retained_bytes) ? detail.retained_bytes : null;
  const byteLimit = Number.isFinite(detail.byte_limit) ? detail.byte_limit : null;
  const itemText = retainedItems !== null && itemLimit !== null
    ? ` · ${retainedItems}/${itemLimit} items retained`
    : '';
  const byteText = retainedBytes !== null && byteLimit !== null
    ? ` · ${retainedBytes}/${byteLimit} bytes retained`
    : '';
  const reduction = method === 'bounded-history' && removed === 0
    ? 'archived tool output shortened for the local limit'
    : `${removed} item${removed === 1 ? '' : 's'} removed using ${method}`;
  addNotice(
    'info',
    `Context reduced: ${reduction}${itemText}${byteText}.`,
    `context-${detail.removed_items ?? 'unknown'}`,
  );
}

/* Tools */

function toolPresentation(tool, preview) {
  let args;
  try {
    const text = typeof preview === 'string' ? preview.trim() : '';
    args = JSON.parse(text.startsWith(`${tool} `) ? text.slice(tool.length + 1) : text);
  } catch {
    // Previews may be truncated; keep the original text available below.
  }
  const kind = tool === 'host_exec' ? 'exec' : tool === 'host_write' ? 'write'
    : tool === 'host_patch' ? 'patch' : tool === 'host_search' ? 'search' : 'generic';
  const result = {
    label: kind === 'exec' ? 'RUN' : kind === 'write' ? 'WRITE'
      : kind === 'patch' ? 'EDIT' : kind === 'search' ? 'SEARCH' : tool,
    target: kind === 'exec' ? 'Command preview unavailable'
      : kind === 'search' ? 'Search preview unavailable' : kind !== 'generic' ? 'Preview unavailable' : '',
    targetKnown: false,
    kind, sections: [],
  };
  if (tool === 'delegate_start' || tool === 'delegate_await') {
    return delegatePresentation(tool, args && typeof args === 'object' && !Array.isArray(args) ? args : {});
  }
  if (!args || typeof args !== 'object' || Array.isArray(args)) return result;
  if (HIDDEN_TOOL_NAMES.has(tool) && typeof args.path === 'string') {
    result.target = args.path;
    result.targetKnown = true;
  }
  if (kind === 'search' && typeof args.query === 'string' && typeof args.path === 'string') {
    result.target = `${JSON.stringify(args.query)} in ${args.path === '.' ? 'project root' : args.path}`;
    result.targetKnown = true;
  }
  if (tool === 'host_exec' && Array.isArray(args.argv)
    && args.argv.length && args.argv.every((arg) => typeof arg === 'string')) {
    const command = args.argv.map((arg) => /^[\w./:=@%+,-]+$/.test(arg)
      ? arg : `'${arg.replaceAll("'", "'\\''")}'`).join(' ');
    return {
      label: 'RUN', target: command, kind: 'exec', targetKnown: true,
      sections: [{ label: 'Command', text: command }],
      directory: typeof args.write_dir === 'string' ? args.write_dir : '',
    };
  }
  if ((tool === 'host_write' || tool === 'host_patch') && typeof args.path === 'string') {
    result.target = args.path;
    result.targetKnown = true;
    if (tool === 'host_write' && typeof args.content === 'string') {
      result.sections.push({ label: 'Proposed file content', text: args.content, style: 'content' });
    } else if (tool === 'host_patch') {
      if (typeof args.old_text === 'string' && typeof args.new_text === 'string') {
        result.sections.push(toolPatchDiff(args.old_text, args.new_text));
      }
    }
  }
  return result;
}

const DELEGATE_ROLES = { explore: 'Explore', propose: 'Propose', edit: 'Edit' };

function delegateRoleLabel(role) {
  return DELEGATE_ROLES[role] || 'Helper';
}

function shortJob(id) {
  const text = String(id || '');
  return text.length > 14 ? `${text.slice(0, 12)}…` : text;
}

// Helper tools are shown as the task they delegate, not as raw JSON calls.
function delegatePresentation(tool, args) {
  if (tool === 'delegate_start') {
    const task = typeof args.task === 'string' ? args.task : '';
    const role = typeof args.role === 'string' ? args.role : '';
    const facts = [];
    if (typeof args.model === 'string') facts.push(`Model: ${args.model}`);
    if (typeof args.thinking === 'string') facts.push(`Thinking: ${args.thinking}`);
    facts.push(`Delivery: ${typeof args.delivery === 'string' ? args.delivery : role === 'edit' ? 'await' : 'default'}`);
    return {
      label: 'HELPER', kind: 'delegate', targetKnown: Boolean(task),
      target: task ? `${delegateRoleLabel(role)} · ${task.replace(/\s+/g, ' ').trim()}` : 'Task preview unavailable',
      sections: task ? [{ label: args.task_preview ? 'Task preview' : 'Task', text: task }] : [],
      facts: args.task_preview ? [] : facts,
      delegate: { start: true, role, task },
    };
  }
  const job = typeof args.job_id === 'string' ? args.job_id : '';
  const known = job ? state.delegateJobs.get(job) : null;
  return {
    label: 'COLLECT', kind: 'delegate', targetKnown: Boolean(job),
    target: known?.task ? `${delegateRoleLabel(known.role)} · ${known.task}` : job ? `Result of ${shortJob(job)}` : 'Helper result',
    sections: [], facts: [],
    delegate: { start: false, job },
  };
}

function delegateStatusLabel(status) {
  switch (status) {
    case 'accepted': return 'Started';
    case 'running': return 'Running';
    case 'completed': return 'Completed';
    case 'collected': return 'Already collected';
    case 'timed-out': return 'Timed out';
    case 'limit-reached': return 'Limit reached';
    case 'cancelled': return 'Cancelled';
    case 'failed': return 'Failed';
    case 'refused': return 'Refused';
    case 'parent-ended': return 'Parent finished';
    default: return status ? String(status) : 'Unknown';
  }
}

function delegateUsageText(input, output) {
  if (!Number.isFinite(input) && !Number.isFinite(output)) return '';
  const part = (value) => Number.isFinite(value) ? formatCompactTokens(value) : '—';
  return `Helper usage ${part(input)} in · ${part(output)} out`;
}

// Only inspect a live helper while its card or Markdown dialog is open.
// Each watcher belongs to a single card and stops on settlement or detachment.
let openHelperResponse = null;
let helperResponseDialog = null;

function helperInspect(onInspect) {
  const inspect = node('button', 'helper-inspect', 'Inspect');
  inspect.type = 'button';
  inspect.setAttribute('aria-haspopup', 'dialog');
  inspect.addEventListener('click', onInspect);
  return inspect;
}

function helperSectionHeading(label, inspect) {
  const heading = node('div', 'helper-response-heading');
  heading.append(node('span', 'tool-label', label));
  if (inspect) heading.append(inspect);
  return heading;
}

function createHelperResponse(record, job, status = 'running') {
  const section = node('div', 'tool-section helper-response');
  const text = node('pre');
  const note = node('p', 'tool-note');
  const edits = node('section', 'helper-effects');
  note.setAttribute('role', 'status');
  const helper = {
    role: record.delegate.role, task: record.delegate.task, state: status,
    run: state.historyRender?.run ?? state.run,
    session: state.historyRender && record.delegate.role !== 'edit' ? null : state.session,
    record, job, text: '', truncated: false, edits: [], response: { text, note, edits },
    controller: null,
  };
  section.append(helperSectionHeading('Response', helperInspect(() => showHelperResponse(helper))), note, edits, text);
  record.resultSlot.append(section);
  record.root.addEventListener('toggle', () => watchHelperResponse(helper));
  paintHelperResponse(helper);
  if (record.root.open) watchHelperResponse(helper);
  return helper;
}

function helperResponseNotice(helper) {
  if (helper.role === 'edit' && (helper.unavailable || (helper.response && (!helper.session || !helper.run)))) {
    return 'Live edit receipt unavailable. Unrecorded effects are unknown; inspect the workspace.';
  }
  if (helper.role === 'edit' && helper.state === 'unknown') {
    return 'Helper start was not confirmed. Open Inspect to check for a live receipt.';
  }
  if (helper.role === 'edit' && helper.state === 'parent-ended') {
    return 'Open Inspect to check the final file effects. Cancellation is not a rollback.';
  }
  return helper.unavailable ? 'Live preview unavailable.'
    : helper.truncated ? 'Response preview truncated.'
    : helper.text || helper.diff ? ''
    : helper.role === 'propose' ? 'Proposals are shown in Collect after verification.'
    : helper.state === 'running' ? helper.session ? 'Waiting for a reply…' : 'Live replies are not saved.'
    : 'No reply available.';
}

function editReceipt(value) {
  const outcomes = ['applied', 'conflict', 'failed', 'not-run', 'unconfirmed'];
  return Array.isArray(value) ? value.slice(0, 8).filter(row =>
    row && typeof row.path === 'string' && row.path.length <= 1024
    && Number.isInteger(row.applied_patches) && row.applied_patches >= 0
    && outcomes.includes(row.last_outcome)) : [];
}

function paintEditReceipt(element, rows, inspect) {
  if (!element) return;
  element.replaceChildren();
  element.hidden = !rows?.length;
  if (!rows?.length) return;
  const list = node('ul', 'helper-edit-list');
  for (const row of rows) {
    const item = node('li');
    item.append(node('code', '', row.path), node('span', '',
      ` · ${row.applied_patches} ${row.applied_patches === 1 ? 'patch' : 'patches'} applied · ${row.last_outcome}`));
    list.append(item);
  }
  element.append(helperSectionHeading('Host-observed file effects', inspect), list);
  if (rows.some(row => row.last_outcome === 'unconfirmed')) {
    element.append(node('p', 'tool-note', 'Some effects are not yet confirmed. Inspect the workspace; do not retry blindly.'));
  }
}

function paintHelperResponse(helper) {
  const { text, note, edits } = helper.response;
  const message = helperResponseNotice(helper);
  if (text.textContent !== helper.text) {
    const follow = text.scrollHeight - text.scrollTop - text.clientHeight < 48;
    text.textContent = helper.text;
    if (follow) text.scrollTop = text.scrollHeight;
  }
  text.hidden = !helper.text;
  note.textContent = message;
  note.hidden = !message;
  paintEditReceipt(edits, helper.edits);
  if (openHelperResponse === helper) paintHelperDialog(helper);
}

function paintHelperDialog(helper) {
  const status = helperResponseDialog.querySelector('#helper-response-status');
  const prose = helperResponseDialog.querySelector('#helper-response-markdown');
  const body = helperResponseDialog.querySelector('.helper-response-modal-body');
  const follow = helperResponseDialog.open && body.scrollHeight - body.scrollTop - body.clientHeight < 48;
  const label = delegateStatusLabel(helper.state);
  const message = helperResponseNotice(helper);
  status.textContent = message ? `${label} · ${message}` : label;
  paintEditReceipt(helperResponseDialog.querySelector('#helper-response-edits'), helper.edits);
  if (helper.diff) {
    prose.replaceChildren();
    appendToolSection(prose, helper.diff);
  } else {
    renderMarkdown(prose, helper.text);
  }
  if (follow) body.scrollTop = body.scrollHeight;
}

function helperNeedsPreview(helper) {
  return helper.state === 'running'
    || (helper.role === 'edit' && (helper.state === 'parent-ended' || !helper.edits?.length
      || helper.edits.some(row => row.last_outcome === 'unconfirmed')));
}

function updateHelperResponse(helper, status, text, truncated, edits) {
  const changed = status !== helper.state || text !== helper.text
    || truncated !== helper.truncated || helper.unavailable
    || (edits && JSON.stringify(edits) !== JSON.stringify(helper.edits));
  helper.state = status;
  helper.text = text;
  helper.truncated = truncated;
  if (edits?.length) helper.edits = edits;
  helper.unavailable = false;
  if (!helperNeedsPreview(helper)) helper.controller?.abort();
  if (!changed) return;
  const tone = status === 'running' ? 'running' : status === 'completed' ? 'ok'
    : status === 'failed' || status === 'refused' ? 'error' : 'busy';
  setStatus(helper.record.status, delegateStatusLabel(status), tone);
  helper.record.root.dataset.state = tone;
  paintHelperResponse(helper);
  renderHelperStatus();
}

function showHelperResponse(helper) {
  if (!helperResponseDialog) {
    helperResponseDialog = document.querySelector('#helper-response-dialog');
    helperResponseDialog.addEventListener('close', () => {
      const previous = openHelperResponse;
      openHelperResponse = null;
      helperResponseDialog.querySelector('#helper-response-markdown').replaceChildren();
      if (previous?.response) watchHelperResponse(previous);
    });
  }
  openHelperResponse = helper;
  const title = helperResponseDialog.querySelector('#helper-response-title');
  title.textContent = `${delegateRoleLabel(helper.role)} ${helper.response ? 'response' : 'result'}`;
  const task = helperResponseDialog.querySelector('#helper-response-task');
  task.textContent = helper.task || `Job ${shortJob(helper.job)}`;
  helperResponseDialog.querySelector('.helper-response-modal-body').scrollTop = 0;
  paintHelperDialog(helper);
  helperResponseDialog.showModal();
  if (helper.response) watchHelperResponse(helper);
}

async function watchHelperResponse(helper) {
  const { session, run, job, record } = helper;
  const visible = () => record.root.isConnected && session === state.session
    && (record.root.open || (openHelperResponse === helper && helperResponseDialog?.open));
  if (!session || !run || !helperNeedsPreview(helper) || !visible()) {
    helper.controller?.abort();
    return;
  }
  if (helper.controller && !helper.controller.signal.aborted) return;
  const controller = new AbortController();
  helper.controller = controller;
  const path = `/sessions/${encodeURIComponent(session)}/runs/${encodeURIComponent(run)}/helpers/${encodeURIComponent(job)}`;
  try {
    while (!controller.signal.aborted && visible() && helperNeedsPreview(helper)) {
      try {
        const preview = await api(path, { signal: controller.signal });
        if (controller.signal.aborted || !visible()) break;
        if (typeof preview?.text !== 'string' || typeof preview.status !== 'string') {
          helper.unavailable = true;
          paintHelperResponse(helper);
          break;
        }
        updateHelperResponse(helper, preview.status, preview.text, preview.truncated === true,
          editReceipt(preview.edits));
      } catch (error) {
        if (controller.signal.aborted || !visible()) break;
        if (!helper.unavailable) {
          helper.unavailable = true;
          paintHelperResponse(helper);
        }
        if (error.status === 404 || error.status === 401) break;
      }
      if (helperNeedsPreview(helper) && !controller.signal.aborted) {
        await new Promise(resolve => setTimeout(resolve, 500));
      }
    }
  } finally {
    if (helper.controller === controller) helper.controller = null;
  }
}

// Replaces the raw JSON output of a helper tool with its task state, result
// text, or verified proposal. Unparseable output keeps the raw view.
function finishDelegateTool(record, content, toolSucceeded) {
  let value;
  try {
    value = JSON.parse(content);
  } catch {
    return null;
  }
  if (!value || typeof value !== 'object') return null;
  const status = typeof value.status === 'string' ? value.status : '';
  const job = typeof value.job_id === 'string' ? value.job_id : record.delegate.job;
  const edits = editReceipt(value.edits);
  if (record.delegate.start) {
    if (toolSucceeded && status === 'accepted' && job) {
      if (value.role === 'edit') record.delegate.role = 'edit';
      state.delegateJobs.set(job, createHelperResponse(record, job));
      if (!record.targetKnown) record.target.textContent = `${value.role === 'edit' ? 'Edit · ' : ''}Job ${shortJob(job)} · Task preview unavailable`;
    }
  } else if (job) {
    const known = state.delegateJobs.get(job);
    const text = typeof value.text === 'string' ? value.text : '';
    const truncated = value.truncated === true;
    if (known?.response && status && status !== 'collected') {
      known.controller?.abort();
      updateHelperResponse(known, status, text, truncated, edits);
      if (known.role === 'edit') watchHelperResponse(known);
    }
    const result = { role: edits.length ? 'edit' : known?.role, task: known?.task, job, state: status, truncated, text, edits };
    if (edits.length) {
      const effects = node('section', 'helper-effects');
      paintEditReceipt(effects, edits, text ? null : helperInspect(() => showHelperResponse(result)));
      record.resultSlot.append(effects);
    }
    if (text) appendToolSection(record.resultSlot, { label: 'Result', text },
      helperInspect(() => showHelperResponse(result)));
    const proposal = value.proposal && typeof value.proposal === 'object' ? value.proposal : null;
    if (toolSucceeded && proposal && typeof proposal.old_text === 'string' && typeof proposal.new_text === 'string') {
      const diff = toolPatchDiff(proposal.old_text, proposal.new_text);
      diff.label = `Proposed edit · ${typeof proposal.path === 'string' ? proposal.path : 'file'}`;
      appendToolSection(record.resultSlot, diff,
        helperInspect(() => showHelperResponse({ ...result, role: 'propose', diff })));
      record.resultSlot.append(node('p', 'tool-note', 'A proposal is data only; the agent applies it with its normal edit tool if it chooses to.'));
    }
    if (value.truncated === true) record.resultSlot.append(node('span', 'inline-warning', 'The helper result was truncated.'));
  }
  record.outputSection.hidden = true;
  renderHelperStatus();
  return {
    label: delegateStatusLabel(status),
    tone: !toolSucceeded || ['failed', 'cancelled', 'timed-out', 'limit-reached'].includes(status)
      ? status === 'failed' || !toolSucceeded ? 'error' : 'busy'
      : 'ok',
    usage: delegateUsageText(value.input_tokens, value.output_tokens),
    editReceipt: edits.length > 0,
    helperUsage: Number.isFinite(value.input_tokens) || Number.isFinite(value.output_tokens)
      ? { input: value.input_tokens, output: value.output_tokens }
      : null,
  };
}

function toolPatchDiff(oldText, newText) {
  const lines = (text) => text ? text.split('\n') : [];
  const before = lines(clip(oldText, MAX_TOOL_CHARS));
  const after = lines(clip(newText, MAX_TOOL_CHARS));
  let start = 0;
  while (start < before.length && start < after.length && before[start] === after[start]) start += 1;
  let end = 0;
  while (end < before.length - start && end < after.length - start
    && before[before.length - end - 1] === after[after.length - end - 1]) end += 1;
  const rows = [];
  // Keep comparison linear and bounded: one replacement region, not a minimal edit script.
  for (let index = Math.max(0, start - 3); index < start; index += 1) {
    rows.push({ style: 'context', text: `  ${before[index]}` });
  }
  for (let index = start; index < before.length - end; index += 1) {
    rows.push({ style: 'removed', text: `- ${before[index]}` });
  }
  for (let index = start; index < after.length - end; index += 1) {
    rows.push({ style: 'added', text: `+ ${after[index]}` });
  }
  for (let index = 0; index < Math.min(end, 3); index += 1) {
    rows.push({ style: 'context', text: `  ${after[after.length - end + index]}` });
  }
  return {
    label: 'Proposed diff · replacement excerpt', rows,
    truncated: oldText.length > MAX_TOOL_CHARS || newText.length > MAX_TOOL_CHARS,
    unchanged: oldText === newText,
  };
}

function appendToolSection(body, section, inspect = null) {
  const root = node('div', 'tool-section');
  root.append(inspect ? helperSectionHeading(section.label, inspect) : node('span', 'tool-label', section.label));
  if (section.rows) {
    const diff = node('pre', 'tool-diff');
    for (const row of section.rows) diff.append(node('span', `tool-diff-line ${row.style}`, row.text));
    if (section.unchanged) diff.textContent = 'No changes';
    root.append(diff);
    if (section.truncated) root.append(node('span', 'inline-warning', 'Diff preview truncated in this view'));
    body.append(root);
    return;
  }
  const pre = node('pre', section.style ? `tool-code ${section.style}` : 'tool-command');
  const text = clip(section.text, MAX_TOOL_CHARS);
  if (section.style) {
    for (const line of text.split('\n')) pre.append(node('span', 'tool-code-line', line));
  } else {
    pre.textContent = text;
  }
  root.append(pre);
  if (text.length < section.text.length) root.append(node('span', 'inline-warning', 'Preview truncated in this view'));
  body.append(root);
}

function commandOutputFilter() {
  // Keep only parser state between previews: an escape sequence can span
  // several events. Never interpret an escape as styling or a terminal action.
  let escape = '';
  return (chunk) => {
    let text = '';
    for (const char of chunk) {
      if (escape === 'string' || escape === 'string-escape') {
        if (char === '\x07' || char === '\x9c' || (escape === 'string-escape' && char === '\\')) {
          escape = '';
          continue;
        }
        if (char !== '\n' && char !== '\r') {
          escape = char === '\x1b' ? 'string-escape' : 'string';
          continue;
        }
      } else if (escape === 'csi') {
        if (char >= '@' && char <= '~') {
          escape = '';
          continue;
        }
        if (char >= ' ' && char <= '?') continue;
      } else if (escape === 'esc' || escape === 'intermediate') {
        if (escape === 'esc' && char === '[') {
          escape = 'csi';
          continue;
        }
        if (escape === 'esc' && ']PX^_'.includes(char)) {
          escape = 'string';
          continue;
        }
        if (char >= ' ' && char <= '/') {
          escape = 'intermediate';
          continue;
        }
        if (char >= '0' && char <= '~') {
          escape = '';
          continue;
        }
      }
      escape = '';
      if (char === '\x1b') escape = 'esc';
      else if (char === '\x9b') escape = 'csi';
      else if ('\x90\x98\x9d\x9e\x9f'.includes(char)) escape = 'string';
      else if (char < '\x80' || char > '\x9f') text += char;
    }
    return text;
  };
}

const commandGroups = new WeakMap();

function closeCommandGroup(row) {
  const group = commandGroups.get(row);
  if (!group || group.closed) return;
  group.closed = true;
  updateCommandGroup(group);
}

function updateCommandGroup(group) {
  if (!group.root) return;
  const { count, running, issues } = group;
  const showCount = group.closed && !running;
  group.label.textContent = showCount ? `RUN ${count} commands` : 'RUN';
  group.target.hidden = showCount;
  group.root.dataset.state = running ? 'running' : issues ? 'error' : 'ok';
  const status = [];
  if (running) status.push(running === 1 ? 'Running' : `${running} running`);
  if (issues) status.push(`${issues} not completed`);
  setStatus(group.status, status.join(' · ') || 'Completed', issues ? 'error' : group.root.dataset.state);
}

function appendCommandCard(card, target) {
  const history = state.historyRender;
  const previous = (history?.target || dom.conversation).lastElementChild;
  let group = commandGroups.get(previous);
  if (!group || group.closed || group.run !== (history?.run ?? state.run)) {
    group = { run: history?.run ?? state.run, count: 1, running: 1, issues: 0, closed: false };
    commandGroups.set(card, group);
    appendNode(card);
    return group;
  }

  if (!group.root) {
    group.root = node('details', 'command-group');
    group.root.open = previous.open;
    const summary = node('summary');
    group.label = node('span', 'command-group-label');
    group.target = node('span', 'tool-target');
    group.status = node('span', 'tool-status');
    summary.append(group.label, group.target, group.status);
    group.body = node('div', 'command-group-body');
    group.root.append(summary, group.body);
    if (history) group.root.dataset.historySequence = previous.dataset.historySequence;
    previous.replaceWith(group.root);
    group.body.append(previous);
    commandGroups.set(group.root, group);
  }
  if (history) group.root.dataset.historySequenceEnd = String(history.sequence);
  group.target.textContent = target.textContent;
  group.target.title = target.title;
  if (target.dataset.unavailable) group.target.dataset.unavailable = 'true';
  else delete group.target.dataset.unavailable;
  group.body.append(card);
  group.count++;
  group.running++;
  updateCommandGroup(group);
  if (!history && state.pinned) scrollToBottomSoon();
  return group;
}

function finishCommandCard(group, completed) {
  group.running--;
  if (!completed) group.issues++;
  updateCommandGroup(group);
}

function startTool(detail) {
  const call = String(detail.call ?? '');
  if (!call || state.tools.has(call)) return;
  flushText();
  if (!state.historyRender) markStreamingDone();
  const toolName = typeof detail.tool === 'string' ? detail.tool : 'tool';
  if (HIDDEN_TOOL_NAMES.has(toolName)) {
    setRunStatus(toolName === 'host_list' ? 'Listing project files…' : 'Reading project file…', 'busy');
    if (state.projects?.mode !== 'windows-read-only') return;
  } else {
    setRunStatus(toolName === 'host_search' ? 'Searching files…' : `Running tool: ${toolName}`, 'busy');
  }

  const root = node('details', 'tool-card');
  root.dataset.state = 'running';
  const presentation = toolPresentation(toolName, detail.args_preview);
  root.open = false;
  root.dataset.kind = presentation.kind;
  const summary = node('summary');
  summary.append(node('span', 'tool-name', presentation.label));
  let target = null;
  if (presentation.target) {
    const summaryText = presentation.kind === 'exec' ? presentation.target : clip(presentation.target, 500);
    target = node('span', 'tool-target', summaryText);
    target.title = presentation.targetKnown
      ? clip(presentation.target, MAX_TOOL_CHARS)
      : 'The server did not include this call\'s argument preview.';
    if (!presentation.targetKnown) target.dataset.unavailable = 'true';
    summary.append(target);
  }
  const status = node('span', 'tool-status', 'Running');
  status.dataset.state = 'running';
  summary.append(status);
  root.append(summary);

  const body = node('div', 'tool-body');
  for (const section of presentation.sections) appendToolSection(body, section);
  if (presentation.directory) body.append(node('div', 'tool-meta', `Write directory: ${presentation.directory}`));
  if (presentation.facts?.length) body.append(node('div', 'tool-meta', presentation.facts.join(' · ')));
  // Parsed helper results go above the raw argument and output views.
  const resultSlot = node('div', 'tool-result-slot');
  body.append(resultSlot);
  if (!presentation.targetKnown && presentation.kind !== 'generic') {
    body.append(node(
      'p',
      'tool-note',
      'The server did not provide an argument preview for this call. The tool still ran; its result is shown below.',
    ));
  }
  if (typeof detail.args_preview === 'string' && detail.args_preview) {
    const section = node('details', 'tool-arguments');
    section.append(node('summary', '', `Raw arguments · ${toolName}`));
    section.append(node('pre', '', clip(detail.args_preview, MAX_TOOL_CHARS)));
    body.append(section);
  }
  const outputSection = node('div', 'tool-section');
  outputSection.hidden = true;
  outputSection.append(node('span', 'tool-label', 'OUTPUT'));
  const output = node('pre');
  const outputText = document.createTextNode('');
  output.append(outputText);
  outputSection.append(output);
  body.append(outputSection);
  const meta = node('div', 'tool-meta');
  body.append(meta);
  root.append(body);
  const group = presentation.kind === 'exec' ? appendCommandCard(root, target) : null;
  if (!group) appendNode(root);

  const record = {
    root,
    status,
    target,
    targetKnown: presentation.targetKnown,
    kind: presentation.kind,
    hasDiff: presentation.kind === 'patch' && presentation.sections.some(
      (section) => section.rows?.some((row) => row.style === 'added' || row.style === 'removed'),
    ),
    group,
    delegate: presentation.delegate || null,
    resultSlot,
    outputSection,
    outputText,
    filterOutput: presentation.kind === 'exec' ? commandOutputFilter() : null,
    meta,
    chars: 0,
    truncated: false,
    finished: false,
    userToggled: false,
  };
  summary.addEventListener('click', () => { record.userToggled = true; });
  state.tools.set(call, record);
}

function updateToolOutput(detail) {
  const call = String(detail.call ?? '');
  const record = state.tools.get(call);
  if (!record || record.finished) return;
  const preview = typeof detail.preview === 'string' ? detail.preview : '';
  const visible = record.filterOutput ? record.filterOutput(preview) : preview;
  if (visible) {
    record.outputSection.hidden = false;
    if (record.chars < MAX_TOOL_CHARS) {
      const remaining = MAX_TOOL_CHARS - record.chars;
      const piece = clip(visible, remaining);
      queueText(record.outputText, piece);
      record.chars += piece.length;
      if (piece.length < visible.length && !record.truncated) {
        flushText();
        record.truncated = true;
        record.meta.append(node('span', '', 'Output truncated in this view'));
      }
    }
  }
  if (record.status.dataset.state === 'running') {
    setStatus(record.status, preview ? 'Receiving output' : 'Running', 'running');
  }
}

function finishTool(detail) {
  const call = String(detail.call ?? '');
  const outcome = detail.outcome && typeof detail.outcome === 'object' ? detail.outcome : {};
  const deniedBeforeStart = outcome.status === 'Denied' && outcome.effect === 'NotStarted';
  let hadApproval = false;
  if (deniedBeforeStart) {
    for (const approval of state.approvals.values()) {
      if (approval.call !== call) continue;
      hadApproval = true;
      if (approval.root.dataset.decision) continue;
      approval.settled = true;
      approval.attempted = true;
      approval.root.dataset.decision = 'denied';
      approval.result.textContent = outcome.content || 'This call is no longer awaiting approval.';
      state.pendingApprovalSeen = false;
      setRunStatus('Tool call denied', 'busy');
      updateSessionDisplay();
      updateControls();
      break;
    }
  }
  const record = state.tools.get(call);
  if (!record) {
    if (call && deniedBeforeStart && !hadApproval && state.projects?.mode === 'windows-read-only') {
      // No ToolStarted was emitted; the finish event has no tool name.
      flushText();
      if (!state.historyRender) markStreamingDone();
      const root = node('details', 'tool-card');
      root.dataset.state = 'error';
      root.open = true;
      const summary = node('summary');
      summary.append(node('span', 'tool-name', 'Tool not run'), node('span', 'tool-status', 'Denied'));
      root.append(summary);
      const body = node('div', 'tool-body');
      const reason = typeof outcome.content === 'string' ? clip(outcome.content, MAX_TOOL_CHARS) : '';
      if (reason) body.append(node('pre', '', reason));
      root.append(body);
      appendNode(root);
      state.tools.set(call, { root, finished: true });
    }
    return;
  }
  if (record.finished) return;
  flushText();
  record.finished = true;
  const status = typeof outcome.status === 'string' ? outcome.status : 'Unknown';
  const content = typeof outcome.content === 'string' ? outcome.content : '';
  if (content) {
    // The final result replaces the stream; it starts in plain text state.
    const visible = record.filterOutput ? commandOutputFilter()(content) : content;
    record.outputSection.hidden = !visible;
    record.outputText.data = clip(visible, MAX_TOOL_CHARS);
    record.chars = record.outputText.data.length;
    if (visible.length > MAX_TOOL_CHARS) record.truncated = true;
  }
  let tone = status === 'Succeeded' ? 'ok'
    : status === 'Cancelled' || status === 'Interrupted' || status === 'TimedOut' ? 'busy'
      : 'error';
  let label = status === 'Succeeded' ? 'Completed'
    : status === 'TimedOut' ? 'Timed out'
      : status;
  const delegated = record.delegate && content ? finishDelegateTool(record, content, status === 'Succeeded') : null;
  if (!delegated && outcome.effect === 'Unknown' && record.delegate?.start && record.delegate.role === 'edit') {
    state.delegateJobs.set(call, createHelperResponse(record, call, 'unknown'));
  }
  if (delegated) ({ label, tone } = delegated);
  setStatus(record.status, label, tone);
  record.root.dataset.state = tone;
  if (!record.targetKnown && record.target && (record.kind === 'write' || record.kind === 'patch')) {
    const result = typeof outcome.content === 'string' ? outcome.content.trim() : '';
    if (result) {
      record.target.textContent = clip(result, 240);
      record.target.title = clip(result, MAX_TOOL_CHARS);
      delete record.target.dataset.unavailable;
      record.targetKnown = true;
    }
  }
  setRunStatus(`Tool finished: ${label}`, tone === 'error' ? 'error' : 'busy');
  if (record.group) finishCommandCard(record.group, status === 'Succeeded');
  else if (record.kind === 'patch') {
    if (status !== 'Succeeded') record.root.open = false;
    else if (!record.userToggled) record.root.open = record.hasDiff;
  }
  else if (!record.delegate?.start && (!record.userToggled || tone !== 'ok')) record.root.open = tone !== 'ok';

  record.meta.replaceChildren();
  if (record.delegate?.role !== 'edit' && !delegated?.editReceipt) {
    if (typeof outcome.effect === 'string') record.meta.append(node('span', '', `Effect: ${outcome.effect}`));
    if (typeof outcome.evidence === 'string') record.meta.append(node('span', '', `Evidence: ${outcome.evidence}`));
  }
  if (outcome.truncated) record.meta.append(node('span', '', 'Server truncated output'));
  if (record.truncated) record.meta.append(node('span', '', 'View truncated output'));
  if (delegated?.usage) record.meta.append(node('span', '', delegated.usage));
  if (delegated?.helperUsage) record.helperUsage = delegated.helperUsage;
}

function markUnfinishedTools() {
  for (const [call, record] of state.tools) {
    if (!record.finished) {
      record.finished = true;
      setStatus(record.status, 'No final result received', 'error');
      record.root.dataset.state = 'error';
      if (record.group) finishCommandCard(record.group, false);
      else if (!record.delegate?.start) record.root.open = record.kind !== 'patch';
      if (record.delegate?.start && record.delegate.role === 'edit') {
        state.delegateJobs.set(call, createHelperResponse(record, call, 'unknown'));
      }
      record.meta.append(node('span', '', state.historyRender
        ? 'No result in the loaded history'
        : 'The run finished before this call reported a result'));
    }
  }
  closeCommandGroup((state.historyRender?.target || dom.conversation).lastElementChild);
}

/* Approvals */

function showApproval(detail) {
  const approval = typeof detail.approval === 'string' ? detail.approval : '';
  const call = typeof detail.call === 'string' ? detail.call : '';
  if (!approval || !call || state.approvals.has(approval)) return;
  flushText();
  removeNotice('approval-identity-missing');
  markStreamingDone();
  state.pendingApprovalSeen = true;
  setRunStatus('Waiting for approval', 'busy');
  updateSessionDisplay();

  const root = node('article', 'approval-card');
  root.setAttribute('aria-live', 'polite');
  const head = node('div', 'approval-head');
  head.append(node('span', 'approval-title', 'APPROVAL REQUIRED'));
  head.append(node('span', 'approval-scope', typeof detail.scope === 'string' ? detail.scope : ''));
  root.append(head);
  root.append(node('p', 'approval-summary', typeof detail.summary === 'string' ? detail.summary : 'Review this tool call.'));

  let directoryChoice = null;
  let argumentDetails = null;
  if (typeof detail.args_preview === 'string' && detail.args_preview) {
    const args = node('details', 'approval-args');
    const stdin = detail.args_preview.startsWith('{"argv":') && detail.args_preview.includes(',"stdin":');
    args.open = stdin;
    args.append(node('summary', '', stdin ? 'Command and complete JSON input' : 'Arguments'));
    args.append(node('pre', '', detail.args_preview));
    root.append(args);
    argumentDetails = args;
  }
  if (typeof detail.session_directory === 'string' && detail.session_directory) {
    root.append(node('p', 'approval-path', `Directory: ${detail.session_directory}`));
    const label = node('label', 'scope-choice');
    const checkbox = document.createElement('input');
    checkbox.type = 'checkbox';
    label.append(checkbox, node('span', '', 'Allow this directory for the rest of the session'));
    root.append(label);
    directoryChoice = checkbox;
  }

  const actions = node('div', 'approval-actions');
  const approve = node('button', 'primary', 'Approve once');
  approve.type = 'button';
  const deny = node('button', 'danger', 'Deny');
  deny.type = 'button';
  const result = node('p', 'approval-result', '');
  actions.append(approve);
  const approveRun = detail.run_tool === true ? node('button', '', 'Allow this tool for this task') : null;
  const approveSession = detail.run_tool === true ? node('button', '', 'Allow this tool for this session') : null;
  if (approveRun) {
    approveRun.type = 'button';
    approveSession.type = 'button';
    root.append(node('p', 'tool-note approval-run-note',
      'Later calls may use different arguments and targets. Session approval also covers later tasks in this chat.'));
    actions.append(approveRun, approveSession);
  }
  actions.append(deny);
  root.append(actions, result);
  appendNode(root);

  const record = {
    root,
    actions,
    approve,
    approveRun,
    approveSession,
    deny,
    result,
    directoryChoice,
    argumentDetails,
    approval,
    call,
    busy: false,
    attempted: false,
  };
  state.approvals.set(approval, record);
  updateControls();

  approve.addEventListener('click', () => void decide(record, true));
  approveRun?.addEventListener('click', () => void decide(record, true, 'run-tool'));
  approveSession?.addEventListener('click', () => void decide(record, true, 'session-tool'));
  deny.addEventListener('click', () => void decide(record, false));
  directoryChoice?.addEventListener('change', () => {
    approve.textContent = directoryChoice.checked ? 'Approve for directory' : 'Approve once';
  });
}

async function decide(record, approve, requestedScope) {
  if (record.busy || record.attempted) return;
  if (!state.connected) {
    record.result.textContent = 'Reconnect before deciding.';
    return;
  }
  const session = state.session;
  const run = state.run;
  record.busy = true;
  state.deciding = true;
  updateControls();
  record.attempted = true;
  record.approve.disabled = true;
  if (record.approveRun) record.approveRun.disabled = true;
  if (record.approveSession) record.approveSession.disabled = true;
  record.deny.disabled = true;
  const scope = approve ? requestedScope ?? (record.directoryChoice?.checked ? 'session-directory' : 'once') : 'once';
  const body = { approval: record.approval, call: record.call };
  if (scope !== 'once') body.scope = scope;
  record.result.textContent = approve ? 'Sending approval…' : 'Sending denial…';
  setRunStatus('Sending decision…', 'busy');

  try {
    const reply = await api(
      `/sessions/${encodeURIComponent(session)}/runs/${encodeURIComponent(run)}/${approve ? 'approve' : 'deny'}`,
      { method: 'POST', body },
    );
    if (record.settled) return;
    if (reply?.reply !== 'accepted') {
      throw new ApiError(200, reply?.reply || 'Decision was not accepted.');
    }
    record.root.dataset.decision = approve ? 'approved' : 'denied';
    if (record.argumentDetails) record.argumentDetails.open = false;
    record.result.textContent = approve
      ? scope === 'session-directory'
        ? 'Approved for the session directory.'
        : scope === 'session-tool' ? 'This tool is allowed for this session.'
          : scope === 'run-tool' ? 'This tool is allowed for the rest of this task.' : 'Approved once.'
      : 'Denied.';
    state.pendingApprovalSeen = false;
    if (state.session === session && state.run === run && !state.runTerminal) {
      setRunStatus(approve ? 'Approved · waiting for run' : 'Denied · waiting for run', 'busy');
    }
  } catch (error) {
    if (record.settled && !(error instanceof ApiError && error.status === 401)) return;
    record.result.textContent = error instanceof ApiError
      ? `Decision was not accepted: ${error.message}`
      : 'Decision outcome unknown. Do not retry blindly; cancel the run if it remains active.';
    if (state.session === session && state.run === run && !state.runTerminal) {
      setRunStatus('Decision not confirmed', 'error');
    }
    if (error instanceof ApiError && error.status === 401) {
      record.attempted = false;
      markUnauthorized();
    }
  } finally {
    state.deciding = false;
    updateSessionDisplay();
    updateControls();
  }
}

/* Usage */

// Token counts are displayed in thousands with at most two decimal places;
// trailing zeros are dropped so 1_200 renders as "1.2k" rather than "1.20k".
function formatTokenCount(value) {
  return `${Math.round((value / 1000) * 100) / 100}k`;
}

function usageParts() {
  const parts = [];
  if (state.lastUsage?.input !== null && state.lastUsage?.input !== undefined) {
    parts.push(`${formatTokenCount(state.lastUsage.input)} in`);
  }
  if (state.lastUsage?.output !== null && state.lastUsage?.output !== undefined) {
    parts.push(`${formatTokenCount(state.lastUsage.output)} out`);
  }
  if (state.lastUsage?.cacheRead !== null && state.lastUsage?.cacheRead !== undefined) {
    parts.push(`${formatTokenCount(state.lastUsage.cacheRead)} cache read`);
  }
  if (state.lastUsage?.cacheWrite !== null && state.lastUsage?.cacheWrite !== undefined) {
    parts.push(`${formatTokenCount(state.lastUsage.cacheWrite)} cache write`);
  }
  return parts;
}

function updateUsage(detail) {
  state.lastUsage = {
    input: Number.isFinite(detail.input) ? detail.input : null,
    output: Number.isFinite(detail.output) ? detail.output : null,
    cacheRead: Number.isFinite(detail.cache_read) ? detail.cache_read : null,
    cacheWrite: Number.isFinite(detail.cache_write) ? detail.cache_write : null,
    finality: typeof detail.finality === 'string' ? detail.finality : '',
  };
}

/* Terminal state */

function finishRun(detail, { fromSnapshot = false } = {}) {
  if (state.runTerminal) return;
  const session = state.session;
  const run = state.run;
  const lastSeq = state.lastSeq;
  flushText();
  markStreamingDone();
  markUnfinishedTools();
  removeNotice('stream-lost-active');
  removeNotice('stream-attached');
  removeNotice('approval-identity-missing');
  removeNotice('run-state-unknown');
  for (const record of state.approvals.values()) {
    record.approve.disabled = true;
    if (record.approveRun) record.approveRun.disabled = true;
    if (record.approveSession) record.approveSession.disabled = true;
    record.deny.disabled = true;
    if (!record.result.textContent) {
      record.result.textContent = 'Run finished before a decision was sent.';
    }
  }
  state.active = false;
  state.runTerminal = true;
  state.cancelling = false;
  state.cancelRequested = false;
  state.inFlightUnknown = false;
  state.lastOutcome = detail.outcome || null;
  for (const job of state.delegateJobs.values()) {
    if (job.run === run && job.role === 'edit') {
      if (job.response) {
        if (job.state === 'running') updateHelperResponse(job, 'parent-ended', job.text, job.truncated);
        void watchHelperResponse(job);
      }
      continue;
    }
    if (job.run === run && job.state === 'running' && detail.outcome !== 'completed') {
      if (job.response) updateHelperResponse(job, 'cancelled', '', false);
      else job.state = 'cancelled';
    }
  }
  const outcome = selectedOutcome(detail.outcome);
  setRunStatus(outcome, outcomeTone(detail.outcome));
  appendRunSummary(detail, fromSnapshot);
  state.imageRetry = null;
  renderHelperStatus();
  updateSessionDisplay();
  updateControls();
  scrollToBottomSoon();
  updateJumpLatest();
  if (!state.replayingSession) {
    void refreshSavedSessions();
    void verifyTerminalSnapshot(session, run, lastSeq, fromSnapshot);
    if (fromSnapshot) void refreshPromptInbox(session, { adopt: true, follow: true });
  }
}

function persistenceLabel(value) {
  switch (value) {
    case 'Saved':
      return 'Saved';
    case 'Ephemeral':
      return 'Not saved';
    case 'SaveFailed':
      return 'Save failed';
    default:
      return `Persistence: ${value}`;
  }
}

function appendRunSummary(detail, fromSnapshot) {
  const card = node('div', 'run-card');
  card.dataset.outcome = detail.outcome || 'unknown';
  const actions = node('div', 'run-actions');
  const text = [...state.assistantItems.values()].map((record) => record.text).filter(Boolean).join('\n\n');
  if (text) actions.append(copyButton(text));
  actions.append(usageChip(detail));
  if (detail.outcome !== 'completed') {
    const outcome = node('span', 'run-outcome', selectedOutcome(detail.outcome));
    outcome.dataset.outcome = detail.outcome || 'unknown';
    actions.append(outcome);
  }
  if (detail.persistence === 'SaveFailed') {
    const persistence = node('span', 'run-outcome', persistenceLabel(detail.persistence));
    persistence.dataset.outcome = 'failed';
    actions.append(persistence);
  }
  if (fromSnapshot) actions.append(node('span', 'run-fact', 'Confirmed by snapshot'));
  const time = node('time', 'run-time', new Date().toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' }));
  actions.append(time);
  card.append(actions);
  if (detail.error && typeof detail.error === 'object') {
    const errorBlock = node('details', 'run-detail');
    errorBlock.append(node('summary', '', `${detail.error.category || 'Error'} · ${retryLabel(detail.error.retry)}`));
    if (detail.error.message) {
      const message = String(detail.error.message);
      if (detail.error.category === 'ResourceLimit' && message.startsWith('context budget exhausted:')) {
        errorBlock.append(node('div', '', 'nxa reached its local context limit, not the model token window.'));
      }
      errorBlock.append(node('pre', '', message));
    }
    card.append(errorBlock);
  }
  if ((state.imageRetry?.text.trim() || state.imageRetry?.files.length)
      && detail.outcome === 'failed' && detail.error?.category === 'InvalidInput') {
    const { text, files } = state.imageRetry;
    const session = state.session;
    const edit = node('button', '', 'Edit without image');
    edit.type = 'button';
    edit.addEventListener('click', () => {
      if (state.session !== session || state.active || state.submitting || state.inFlightUnknown) return;
      if (dom.message.value || state.attachmentDraft?.length) {
        setAttachmentStatus('Clear your current draft before restoring the failed message.');
        return;
      }
      dom.message.value = text;
      clearDraftAttachments();
      if (files.length) addDraftAttachments(files);
      setAttachmentStatus('Image removed. Review the draft before sending again.');
      dom.message.focus();
      updateControls();
    });
    actions.append(edit);
  }
  if (fromSnapshot) {
    card.append(node('div', 'run-detail', 'The terminal event was not received; the final state comes from the server snapshot.'));
  }
  appendNode(card);
}

async function verifyTerminalSnapshot(session, run, lastSeq, fromSnapshot) {
  if (!session || !run) return;
  const result = await fetchSnapshot(session, run);
  if (result.error) return;
  if (state.session !== session || state.run !== run) return;
  const snapshot = result.snapshot;
  if (!snapshot) return;
  if (snapshot.content_truncated) {
    addNotice('warning', 'The server reports truncated run content. This transcript is incomplete.', 'snapshot-truncated');
  }
  if (Number.isInteger(snapshot.last_sequence)
      && lastSeq !== null
      && snapshot.last_sequence > lastSeq) {
    addNotice('warning', 'Some events were not delivered. This transcript may be incomplete.', 'terminal-gap');
  }
  if (fromSnapshot && snapshot.last_sequence > 0 && lastSeq === null) {
    addNotice('warning', 'No events were received for this run. Only its final state is shown.', 'no-events');
  }
}

/* Snapshot recovery */

async function fetchSnapshot(session = state.session, run = state.run) {
  if (!session || !run) return { error: new ApiError(404, 'No run is available.') };
  try {
    const snapshot = await api(
      `/sessions/${encodeURIComponent(session)}/snapshot?run=${encodeURIComponent(run)}`,
    );
    return { snapshot };
  } catch (error) {
    return { error };
  }
}

async function resumeIfNeeded() {
  if (!state.connected) return;
  if (!state.session || !state.run || state.runTerminal) {
    setRunStatus('Ready', 'ok');
    return;
  }
  if (state.streaming) return;
  const session = state.session;
  const run = state.run;
  const generation = state.sessionViewGeneration;
  const credential = state.credential;
  setRunStatus('Checking run…', 'busy');
  const result = await fetchSnapshot(session, run);
  if (!state.connected || state.credential !== credential || state.session !== session
    || state.run !== run || state.sessionViewGeneration !== generation) return;
  if (result.error) {
    if (result.error instanceof ApiError && result.error.status === 401) {
      markUnauthorized();
    } else if (result.error instanceof ApiError && result.error.status === 404) {
      state.active = false;
      state.inFlightUnknown = true;
      setRunStatus('Run state unavailable', 'error');
      addNotice(
        'error',
        'The server no longer retains this run. Its final state is unknown. Starting a new session does not cancel anything that may still be executing.',
        'run-state-unknown',
        { label: 'Start new session', run: () => startNewSession({ force: true }) },
      );
      updateSessionDisplay();
    } else {
      state.inFlightUnknown = true;
      setRunStatus('Run state unavailable', 'error');
      addNotice(
        'warning',
        'The server did not confirm the current run state. It may still be active.',
        'run-state-unknown',
        { label: 'Retry status', run: () => resumeIfNeeded() },
      );
    }
    updateControls();
    return;
  }
  removeNotice('run-state-unknown');
  const snapshot = result.snapshot;
  if (snapshot.lifecycle === 'finalized') {
    finishRun({ outcome: snapshot.outcome }, { fromSnapshot: true });
    return;
  }
  state.active = true;
  state.inFlightUnknown = false;
  updateSessionDisplay();
  updateControls();
  if (Array.isArray(snapshot.pending_approvals) && snapshot.pending_approvals.length && !state.pendingApprovalSeen) {
    addNotice(
      'warning',
      'An approval is pending, but its exact identity was not received. Reconnect the stream; if it does not arrive, cancel the run.',
      'approval-identity-missing',
      { label: 'Reconnect stream', run: () => attachStream({ automatic: true }) },
    );
  }
  await attachStream({ automatic: true });
}

async function handleStreamFailure(error) {
  if (error instanceof ApiError && error.status === 401) {
    markUnauthorized();
    return;
  }
  if (error instanceof ApiError && error.status === 409) {
    setRunStatus('Stream unavailable', 'error');
    addNotice(
      'warning',
      'Another client is already attached to this session stream. This page cannot receive events until it disconnects.',
      'stream-attached',
      { label: 'Retry stream', run: () => attachStream({ automatic: true }) },
    );
    updateControls();
    return;
  }
  await reconcileAfterLoss(error);
}

async function reconcileAfterLoss(error) {
  const session = state.session;
  const run = state.run;
  if (!session || !run) return;
  const generation = state.sessionViewGeneration;
  const credential = state.credential;
  setRunStatus('Checking run state…', 'busy');
  const result = await fetchSnapshot(session, run);
  if (!state.connected || state.credential !== credential || state.session !== session
    || state.run !== run || state.sessionViewGeneration !== generation) return;
  if (result.error) {
    if (result.error instanceof ApiError && result.error.status === 401) {
      markUnauthorized();
      return;
    }
    const notRetained = result.error instanceof ApiError && result.error.status === 404;
    state.inFlightUnknown = true;
    if (notRetained) {
      state.active = false;
      setRunStatus('Run state is no longer available', 'error');
    } else {
      setRunStatus('Run state unknown', 'error');
    }
    addNotice(
      'error',
      notRetained
        ? 'The server no longer retains this run. Its final state is unknown. Starting a new session does not cancel anything that may still be executing.'
        : 'The event stream was lost and the server did not confirm the run state. It may still be active. Do not resend the task blindly.',
      'run-state-unknown',
      notRetained
        ? { label: 'Start new session', run: () => startNewSession({ force: true }) }
        : { label: 'Retry status', run: () => reconcileAfterLoss(error) },
    );
    updateSessionDisplay();
    updateControls();
    return;
  }
  removeNotice('run-state-unknown');

  const snapshot = result.snapshot;
  if (snapshot.content_truncated) {
    addNotice('warning', 'The server reports truncated run content. This transcript is incomplete.', 'snapshot-truncated');
  }
  if (snapshot.lifecycle === 'finalized') {
    finishRun({ outcome: snapshot.outcome }, { fromSnapshot: true });
    return;
  }

  state.active = true;
  state.runTerminal = false;
  state.inFlightUnknown = false;
  updateSessionDisplay();
  updateControls();
  if (Array.isArray(snapshot.pending_approvals) && snapshot.pending_approvals.length && !state.pendingApprovalSeen) {
    addNotice(
      'warning',
      'An approval is pending, but its exact identity was not received. Reconnect the stream; if it does not arrive, cancel the run.',
      'approval-identity-missing',
      { label: 'Reconnect stream', run: () => attachStream({ automatic: true }) },
    );
  }
  setRunStatus('Stream disconnected · run still active', 'busy');
  addNotice(
    'warning',
    'The event stream was lost. The run is still active; reconnect to receive subsequent events. Earlier gaps cannot be recovered.',
    'stream-lost-active',
    { label: 'Reconnect stream', run: () => attachStream({ automatic: true }) },
  );
}

/* Interface settings */

// Text size, message width, spacing, and motion are browser preferences.
// Interface size uses CSS zoom on the page body, so popover coordinates and
// viewport-based heights are corrected by the same factor.
const INTERFACE_KEY = 'nxa.interface';
const INTERFACE_DEFAULTS = { uiScale: 100, contentSize: 15, contentWidth: 'default', lineSpacing: 'default', motion: 'system' };
const UI_SCALES = [90, 100, 110, 125];
const CONTENT_WIDTHS = { narrow: '720px', default: '860px', wide: '1080px', full: '100%' };
const LINE_SPACINGS = { compact: '1.55', default: '1.75', relaxed: '1.95' };

function parseInterfaceSettings(raw) {
  let value = {};
  try {
    value = JSON.parse(raw || '{}') || {};
  } catch {
    value = {};
  }
  const pick = (allowed, candidate, fallback) => Object.hasOwn(allowed, candidate) ? candidate : fallback;
  const scale = Number(value.uiScale);
  return {
    uiScale: UI_SCALES.includes(scale) ? scale : INTERFACE_DEFAULTS.uiScale,
    contentSize: clampStep(value.contentSize, 13, 20, 1, INTERFACE_DEFAULTS.contentSize),
    contentWidth: pick(CONTENT_WIDTHS, value.contentWidth, INTERFACE_DEFAULTS.contentWidth),
    lineSpacing: pick(LINE_SPACINGS, value.lineSpacing, INTERFACE_DEFAULTS.lineSpacing),
    motion: value.motion === 'reduce' ? 'reduce' : 'system',
  };
}

function interfaceZoom() {
  return Number(getComputedStyle(dom.root).getPropertyValue('--ui-scale')) || 1;
}

function applyInterfaceSettings(settings) {
  const style = dom.root.style;
  style.setProperty('--ui-scale', String(settings.uiScale / 100));
  style.setProperty('--content-font-size', `${settings.contentSize}px`);
  style.setProperty('--content-width', CONTENT_WIDTHS[settings.contentWidth]);
  style.setProperty('--content-line-height', LINE_SPACINGS[settings.lineSpacing]);
  if (settings.motion === 'reduce') dom.root.dataset.motion = 'reduce';
  else delete dom.root.dataset.motion;
  const values = { 'ui-scale': String(settings.uiScale), 'content-width': settings.contentWidth,
    'line-spacing': settings.lineSpacing, motion: settings.motion };
  for (const input of dom.interfaceSettings.querySelectorAll('input[type="radio"]')) {
    input.checked = values[input.name] === input.value;
  }
  dom.contentSize.value = String(settings.contentSize);
  dom.contentSizeValue.textContent = `${settings.contentSize} px`;
}

function currentInterfaceSettings() {
  const checked = (name) => dom.interfaceSettings.querySelector(`input[name="${name}"]:checked`)?.value;
  return parseInterfaceSettings(JSON.stringify({
    uiScale: checked('ui-scale'), contentSize: dom.contentSize.value,
    contentWidth: checked('content-width'), lineSpacing: checked('line-spacing'), motion: checked('motion'),
  }));
}

function saveInterfaceSettings(settings) {
  applyInterfaceSettings(settings);
  try {
    localStorage.setItem(INTERFACE_KEY, JSON.stringify(settings));
  } catch {
    // The values still apply to this page.
  }
}

try {
  applyInterfaceSettings(parseInterfaceSettings(localStorage.getItem(INTERFACE_KEY)));
} catch {
  applyInterfaceSettings({ ...INTERFACE_DEFAULTS });
}
dom.interfaceSettings.addEventListener('change', () => saveInterfaceSettings(currentInterfaceSettings()));
dom.contentSize.addEventListener('input', () => saveInterfaceSettings(currentInterfaceSettings()));
dom.interfaceReset.addEventListener('click', () => saveInterfaceSettings({ ...INTERFACE_DEFAULTS }));

/* Custom background */

// The image never leaves the browser: it is decoded, resized, and re-encoded
// locally (dropping metadata), then kept as image bytes in IndexedDB. Dim and blur
// are small settings in localStorage.
const BACKGROUND_SETTINGS_KEY = 'nxa.background';
const BACKGROUND_PALETTE_KEY = 'nxa.backgroundPalette';
const BACKGROUND_PALETTE_MODE_KEY = 'nxa.backgroundPaletteMode';
const BACKGROUND_DB = 'nxa-appearance';
const BACKGROUND_STORE = 'images';
const BACKGROUND_HISTORY_LIMIT = 5;
const BACKGROUND_MAX_EDGE = 2560;
const BACKGROUND_MAX_INPUT_BYTES = 40 * 1024 * 1024;
const BACKGROUND_TYPES = new Set(['image/png', 'image/jpeg', 'image/webp', 'image/gif', 'image/avif']);
const BACKGROUND_DEFAULTS = { dim: 55, blur: 0 };
let backgroundUrl = '';
let backgroundBlob = null;
let backgroundPaletteRevision = 0;
let backgroundPaletteMode = 'auto';
let recentBackgrounds = [];
let recentBackgroundUrls = [];
let currentBackgroundId = null;
let backgroundBusy = true;

function clampStep(value, min, max, step, fallback) {
  const number = Number(value);
  if (!Number.isFinite(number)) return fallback;
  return Math.min(max, Math.max(min, Math.round(number / step) * step));
}

function parseBackgroundSettings(raw) {
  let value = {};
  try {
    value = JSON.parse(raw || '{}') || {};
  } catch {
    value = {};
  }
  return {
    dim: clampStep(value.dim, 0, 90, 5, BACKGROUND_DEFAULTS.dim),
    blur: clampStep(value.blur, 0, 24, 2, BACKGROUND_DEFAULTS.blur),
  };
}

// Scales dimensions down so the longest edge fits; never scales up.
function fitWithin(width, height, maxEdge) {
  const longest = Math.max(width, height);
  if (!(longest > maxEdge)) return { width: Math.round(width), height: Math.round(height) };
  const scale = maxEdge / longest;
  return { width: Math.max(1, Math.round(width * scale)), height: Math.max(1, Math.round(height * scale)) };
}

// Color helpers for image palettes. Channels are 0–255; hue is degrees,
// saturation and lightness are 0–1.
function hexToRgb(hex) {
  const value = Number.parseInt(hex.slice(1), 16);
  return [(value >> 16) & 255, (value >> 8) & 255, value & 255];
}

function rgbToHex([r, g, b]) {
  return `#${[r, g, b].map((channel) => Math.round(Math.min(255, Math.max(0, channel))).toString(16).padStart(2, '0')).join('')}`;
}

function rgbToHsl([r, g, b]) {
  const [red, green, blue] = [r / 255, g / 255, b / 255];
  const max = Math.max(red, green, blue);
  const min = Math.min(red, green, blue);
  const lightness = (max + min) / 2;
  if (max === min) return [0, 0, lightness];
  const delta = max - min;
  const saturation = delta / (1 - Math.abs(2 * lightness - 1));
  const hue = max === red ? ((green - blue) / delta + 6) % 6 : max === green ? (blue - red) / delta + 2 : (red - green) / delta + 4;
  return [hue * 60, Math.min(1, saturation), lightness];
}

function hslToHex(hue, saturation, lightness) {
  const chroma = (1 - Math.abs(2 * lightness - 1)) * saturation;
  const x = chroma * (1 - Math.abs(((hue / 60) % 2) - 1));
  const m = lightness - chroma / 2;
  const [r, g, b] = hue < 60 ? [chroma, x, 0] : hue < 120 ? [x, chroma, 0] : hue < 180 ? [0, chroma, x]
    : hue < 240 ? [0, x, chroma] : hue < 300 ? [x, 0, chroma] : [chroma, 0, x];
  return rgbToHex([(r + m) * 255, (g + m) * 255, (b + m) * 255]);
}

function relativeLuminance(hex) {
  const linear = hexToRgb(hex).map((channel) => {
    const value = channel / 255;
    return value <= 0.03928 ? value / 12.92 : ((value + 0.055) / 1.055) ** 2.4;
  });
  return 0.2126 * linear[0] + 0.7152 * linear[1] + 0.0722 * linear[2];
}

function contrastRatio(a, b) {
  const [high, low] = [relativeLuminance(a), relativeLuminance(b)].sort((x, y) => y - x);
  return (high + 0.05) / (low + 0.05);
}

// Moves lightness away from the surfaces until the color reaches `minimum`
// contrast against all of them, keeping hue and saturation.
function readableColor(hue, saturation, lightness, surfaces, minimum, lighter) {
  let value = lightness;
  for (let step = 0; step < 100; step += 1) {
    const color = hslToHex(hue, saturation, value);
    if (surfaces.every((surface) => contrastRatio(color, surface) >= minimum)) return color;
    value = lighter ? Math.min(1, value + 0.01) : Math.max(0, value - 0.01);
  }
  return lighter ? '#ffffff' : '#000000';
}

// Summarizes an image as its largest color region (base), its most vivid
// well-represented color (accent), and its average lightness.
function extractImageColors(pixels) {
  const groups = new Map();
  let visible = 0;
  let lightness = 0;
  for (let i = 0; i + 3 < pixels.length; i += 4) {
    if (pixels[i + 3] < 128) continue;
    const r = pixels[i];
    const g = pixels[i + 1];
    const b = pixels[i + 2];
    const key = ((r >> 5) << 6) | ((g >> 5) << 3) | (b >> 5);
    const group = groups.get(key) ?? { r: 0, g: 0, b: 0, count: 0 };
    group.r += r;
    group.g += g;
    group.b += b;
    group.count += 1;
    groups.set(key, group);
    visible += 1;
    lightness += relativeLuminance(rgbToHex([r, g, b]));
  }
  if (!visible) return null;
  const average = (group) => rgbToHex([group.r / group.count, group.g / group.count, group.b / group.count]);
  const ranked = [...groups.values()].sort((a, b) => b.count - a.count);
  const base = average(ranked[0]);
  let accent = null;
  let best = -1;
  for (const group of ranked) {
    // Ignore specks: an accent must cover at least 2% of the visible image.
    if (group.count / visible < 0.02) continue;
    const [, saturation, light] = rgbToHsl(hexToRgb(average(group)));
    const vividness = saturation * (1 - Math.abs(2 * light - 1)) * Math.sqrt(group.count / visible);
    if (vividness > best) {
      best = vividness;
      accent = average(group);
    }
  }
  return { base, accent: accent || base, lightness: lightness / visible };
}

// Builds a full theme from extracted colors. Every text color is checked
// against the surfaces it appears on so the result meets WCAG AA (4.5:1).
function buildImagePalette(colors, mode = 'auto') {
  const scheme = mode === 'light' || mode === 'dark' ? mode : colors.lightness > 0.45 ? 'light' : 'dark';
  const [baseHue, baseSaturation] = rgbToHsl(hexToRgb(colors.base));
  let [accentHue, accentSaturation] = rgbToHsl(hexToRgb(colors.accent));
  // Near-gray images get a calm accent from the base hue rather than gray.
  if (accentSaturation < 0.18) [accentHue, accentSaturation] = [baseHue, Math.max(baseSaturation, 0.35)];
  const tint = Math.min(baseSaturation, scheme === 'dark' ? 0.3 : 0.35);
  const vivid = Math.min(0.85, Math.max(0.45, accentSaturation));
  const surface = (light, extra = 0) => hslToHex(baseHue, Math.min(1, tint + extra), light);
  const dark = scheme === 'dark';
  const palette = dark ? {
    bg: surface(0.08), panel: surface(0.11), raised: surface(0.15),
    line: surface(0.22), 'line-strong': surface(0.33), 'code-bg': surface(0.06),
    'user-bg': hslToHex(accentHue, Math.min(vivid, 0.3), 0.19),
    'accent-soft': hslToHex(accentHue, Math.min(vivid, 0.35), 0.2),
  } : {
    bg: surface(0.97), panel: surface(0.94), raised: surface(0.99),
    line: surface(0.86), 'line-strong': surface(0.73), 'code-bg': surface(0.93),
    'user-bg': hslToHex(accentHue, Math.min(vivid, 0.5), 0.91),
    'accent-soft': hslToHex(accentHue, Math.min(vivid, 0.5), 0.9),
  };
  const surfaces = [palette.bg, palette.panel, palette.raised, palette['user-bg'], palette['accent-soft']];
  palette.fg = readableColor(baseHue, Math.min(tint, 0.15), dark ? 0.92 : 0.15, surfaces, 7, dark);
  palette.muted = readableColor(baseHue, Math.min(tint, 0.18), dark ? 0.68 : 0.42, [palette.bg, palette.panel, palette.raised], 4.5, dark);
  palette.accent = readableColor(accentHue, vivid, dark ? 0.7 : 0.4, [palette.bg, palette.panel, palette['accent-soft']], 4.5, dark);
  palette['accent-ink'] = readableColor(accentHue, Math.min(vivid, 0.6), dark ? 0.12 : 0.98, [palette.accent], 4.5, !dark);
  palette.danger = readableColor(4, 0.7, dark ? 0.75 : 0.4, [palette.bg, palette.panel], 4.5, dark);
  palette.warning = readableColor(40, 0.75, dark ? 0.72 : 0.3, [palette.bg, palette.panel], 4.5, dark);
  palette['danger-soft'] = hslToHex(4, 0.45, dark ? 0.16 : 0.94);
  palette['warning-soft'] = hslToHex(40, 0.5, dark ? 0.15 : 0.92);
  return { scheme, palette };
}

const IMAGE_PALETTE_VARIABLES = ['bg', 'panel', 'raised', 'fg', 'muted', 'line', 'line-strong', 'accent',
  'accent-ink', 'accent-soft', 'user-bg', 'code-bg', 'danger', 'danger-soft', 'warning', 'warning-soft'];

async function sampleBackgroundPixels(blob) {
  const bitmap = await createImageBitmap(blob);
  try {
    const { width, height } = fitWithin(bitmap.width, bitmap.height, 48);
    const canvas = document.createElement('canvas');
    canvas.width = width;
    canvas.height = height;
    const context = canvas.getContext('2d');
    context.drawImage(bitmap, 0, 0, width, height);
    return context.getImageData(0, 0, width, height).data;
  } finally {
    bitmap.close();
  }
}

function clearImagePalette() {
  delete dom.root.dataset.backgroundPalette;
  dom.root.style.removeProperty('--background-image-color');
  dom.root.style.removeProperty('color-scheme');
  for (const name of IMAGE_PALETTE_VARIABLES) dom.root.style.removeProperty(`--${name}`);
}

// Inline custom properties override the selected theme until cleared, so
// turning the option off restores the theme without reloading.
function applyImagePalette(colors) {
  const { scheme, palette } = buildImagePalette(colors, backgroundPaletteMode);
  dom.root.style.setProperty('--background-image-color', colors.base);
  dom.root.style.setProperty('color-scheme', scheme);
  for (const name of IMAGE_PALETTE_VARIABLES) dom.root.style.setProperty(`--${name}`, palette[name]);
  dom.root.dataset.backgroundPalette = 'image';
  return { scheme, palette };
}

function renderImagePaletteSwatches(result) {
  if (!dom.backgroundPaletteSwatches) return;
  dom.backgroundPaletteSwatches.replaceChildren();
  dom.backgroundPaletteSwatches.hidden = !result;
  if (!result) return;
  for (const [name, label] of [['bg', 'Background'], ['panel', 'Panels'], ['accent', 'Accent'], ['fg', 'Text']]) {
    const swatch = document.createElement('span');
    swatch.className = 'palette-swatch';
    swatch.style.background = result.palette[name];
    swatch.title = `${label} ${result.palette[name]}`;
    dom.backgroundPaletteSwatches.append(swatch);
  }
  const detail = document.createElement('span');
  detail.className = 'palette-swatch-label';
  detail.textContent = `${result.scheme === 'dark' ? 'Dark' : 'Light'} theme from image`;
  dom.backgroundPaletteSwatches.append(detail);
}

async function refreshBackgroundPalette() {
  const revision = ++backgroundPaletteRevision;
  clearImagePalette();
  renderImagePaletteSwatches(null);
  setFormStatus(dom.backgroundPaletteStatus, '');
  if (dom.backgroundPaletteModes) dom.backgroundPaletteModes.hidden = !dom.backgroundPalette.checked;
  if (!backgroundBlob || !dom.backgroundPalette.checked) return;
  try {
    const colors = extractImageColors(await sampleBackgroundPixels(backgroundBlob));
    if (revision !== backgroundPaletteRevision) return;
    if (!colors) throw new Error('No visible colors');
    renderImagePaletteSwatches(applyImagePalette(colors));
  } catch {
    if (revision !== backgroundPaletteRevision) return;
    setFormStatus(dom.backgroundPaletteStatus, 'Could not extract image colors. The selected theme is still in use.', 'error');
  }
}

function setBackgroundPalette(enabled) {
  dom.backgroundPalette.checked = enabled;
  try {
    if (enabled) localStorage.setItem(BACKGROUND_PALETTE_KEY, 'image');
    else localStorage.removeItem(BACKGROUND_PALETTE_KEY);
  } catch {
    // The selection still applies to this page.
  }
  void refreshBackgroundPalette();
}

function setBackgroundPaletteMode(mode) {
  backgroundPaletteMode = mode === 'light' || mode === 'dark' ? mode : 'auto';
  for (const input of dom.backgroundPaletteModes?.querySelectorAll('input') ?? []) {
    input.checked = input.value === backgroundPaletteMode;
  }
  try {
    localStorage.setItem(BACKGROUND_PALETTE_MODE_KEY, backgroundPaletteMode);
  } catch {
    // The selection still applies to this page.
  }
}

function openBackgroundStore() {
  return new Promise((resolve, reject) => {
    if (!window.indexedDB) {
      reject(new Error('IndexedDB is unavailable'));
      return;
    }
    const request = indexedDB.open(BACKGROUND_DB, 1);
    request.onupgradeneeded = () => request.result.createObjectStore(BACKGROUND_STORE);
    request.onsuccess = () => resolve(request.result);
    request.onerror = () => reject(request.error || new Error('IndexedDB could not be opened'));
  });
}

async function backgroundTransaction(mode, action) {
  const db = await openBackgroundStore();
  try {
    return await new Promise((resolve, reject) => {
      const transaction = db.transaction(BACKGROUND_STORE, mode);
      const request = action(transaction.objectStore(BACKGROUND_STORE));
      transaction.oncomplete = () => resolve(request?.result);
      transaction.onerror = () => reject(transaction.error || new Error('Background storage failed'));
      transaction.onabort = () => reject(transaction.error || new Error('Background storage was aborted'));
    });
  } finally {
    db.close();
  }
}

async function encodeBackground(file) {
  if (!BACKGROUND_TYPES.has(file.type)) throw new Error('Choose a PNG, JPEG, WebP, GIF, or AVIF image.');
  if (file.size > BACKGROUND_MAX_INPUT_BYTES) throw new Error('Choose an image smaller than 40 MB.');
  let bitmap;
  try {
    bitmap = await createImageBitmap(file);
  } catch {
    throw new Error('This image could not be decoded.');
  }
  const canvas = document.createElement('canvas');
  try {
    const size = fitWithin(bitmap.width, bitmap.height, BACKGROUND_MAX_EDGE);
    canvas.width = size.width;
    canvas.height = size.height;
    canvas.getContext('2d').drawImage(bitmap, 0, 0, size.width, size.height);
  } finally {
    bitmap.close();
  }
  try {
    const blob = await new Promise((resolve) => canvas.toBlob(resolve, 'image/jpeg', 0.86));
    if (!blob) throw new Error('Canvas did not return an image');
    return await readBackgroundImage(blob);
  } catch {
    throw new Error('This image could not be converted.');
  }
}

function backgroundImageBlob({ bytes, type }) {
  return new Blob([bytes], { type });
}

async function readBackgroundImage(value) {
  if (value === undefined) return null;
  // Copy legacy and canvas blobs into owned bytes instead of persisting
  // browser-managed Blob handles that may become unreadable.
  const image = value instanceof Blob ? { bytes: await value.arrayBuffer(), type: value.type } : value;
  if (!(image?.bytes instanceof ArrayBuffer) || !image.bytes.byteLength
    || image.bytes.byteLength > BACKGROUND_MAX_INPUT_BYTES || !BACKGROUND_TYPES.has(image.type)) {
    throw new Error('Invalid background image');
  }
  const bitmap = await createImageBitmap(backgroundImageBlob(image));
  try {
    if (!bitmap.width || !bitmap.height || Math.max(bitmap.width, bitmap.height) > BACKGROUND_MAX_EDGE) {
      throw new Error('Invalid background image dimensions');
    }
    return image;
  } finally {
    bitmap.close();
  }
}

async function readStoredBackgroundImage(value) {
  try {
    return await readBackgroundImage(value);
  } catch {
    return null;
  }
}

function applyBackgroundSettings(settings) {
  dom.root.style.setProperty('--backdrop-dim', String(settings.dim / 100));
  dom.root.style.setProperty('--backdrop-blur', `${settings.blur}px`);
  dom.backgroundDim.value = String(settings.dim);
  dom.backgroundBlur.value = String(settings.blur);
  dom.backgroundDimValue.textContent = `${settings.dim}%`;
  dom.backgroundBlurValue.textContent = settings.blur ? `${settings.blur} px` : 'Off';
}

function showBackground(blob) {
  if (backgroundUrl) URL.revokeObjectURL(backgroundUrl);
  backgroundUrl = blob ? URL.createObjectURL(blob) : '';
  const image = backgroundUrl ? `url("${backgroundUrl}")` : '';
  dom.appBackdrop.style.backgroundImage = image;
  dom.backgroundPreview.style.backgroundImage = image;
  dom.appBackdrop.hidden = !backgroundUrl;
  dom.backgroundPreview.dataset.empty = String(!backgroundUrl);
  dom.backgroundRemove.disabled = backgroundBusy || !blob;
  backgroundBlob = blob;
  dom.backgroundPalette.disabled = !blob;
  if (blob) void refreshBackgroundPalette();
  else setBackgroundPalette(false);
  if (backgroundUrl) document.body.dataset.backdrop = 'image';
  else delete document.body.dataset.backdrop;
}

function saveBackgroundSettings() {
  const settings = parseBackgroundSettings(JSON.stringify({
    dim: dom.backgroundDim.value, blur: dom.backgroundBlur.value,
  }));
  applyBackgroundSettings(settings);
  try {
    localStorage.setItem(BACKGROUND_SETTINGS_KEY, JSON.stringify(settings));
  } catch {
    // The values still apply to this page.
  }
}

function rememberBackground(entries, entry) {
  return [entry, ...entries.filter(({ id }) => id !== entry.id)].slice(0, BACKGROUND_HISTORY_LIMIT);
}

function updateBackgroundControls() {
  dom.backgroundChoose.disabled = backgroundBusy;
  dom.backgroundRemove.disabled = backgroundBusy || !backgroundBlob;
  for (const button of dom.backgroundHistoryList.querySelectorAll('button')) {
    button.disabled = backgroundBusy;
  }
}

function renderBackgroundHistory() {
  dom.backgroundHistoryList.replaceChildren();
  for (const url of recentBackgroundUrls) URL.revokeObjectURL(url);
  recentBackgroundUrls = [];
  recentBackgrounds.forEach((entry, index) => {
    const active = entry.id === currentBackgroundId && Boolean(backgroundBlob);
    const item = document.createElement('li');
    item.className = 'background-tile';
    if (active) item.dataset.active = 'true';
    const apply = document.createElement('button');
    apply.type = 'button';
    apply.className = 'background-tile-apply';
    apply.setAttribute('aria-pressed', String(active));
    apply.setAttribute('aria-label', `${active ? 'Current background' : 'Use background'} ${index + 1}: ${entry.name}`);
    apply.title = entry.name;
    const thumbnail = document.createElement('img');
    thumbnail.alt = '';
    const url = URL.createObjectURL(backgroundImageBlob(entry.image));
    recentBackgroundUrls.push(url);
    thumbnail.src = url;
    const name = document.createElement('span');
    name.className = 'background-tile-name';
    name.textContent = entry.name;
    apply.append(thumbnail, name);
    apply.addEventListener('click', () => {
      if (!active) void runBackgroundChange(() => useRecentBackground(entry));
    });
    const remove = document.createElement('button');
    remove.type = 'button';
    remove.className = 'background-tile-delete';
    remove.textContent = '×';
    remove.title = 'Delete from history';
    remove.setAttribute('aria-label', `Delete background ${index + 1} from history: ${entry.name}`);
    remove.addEventListener('click', () => void runBackgroundChange(() => deleteRecentBackground(entry.id)));
    item.append(apply, remove);
    dom.backgroundHistoryList.append(item);
  });
  if (recentBackgrounds.length < BACKGROUND_HISTORY_LIMIT) {
    const item = document.createElement('li');
    item.className = 'background-tile background-tile-add';
    const add = document.createElement('button');
    add.type = 'button';
    add.className = 'background-tile-apply';
    add.setAttribute('aria-label', 'Add a background image');
    add.textContent = '+';
    add.addEventListener('click', () => dom.backgroundFile.click());
    item.append(add);
    dom.backgroundHistoryList.append(item);
  }
  dom.backgroundHistoryCount.textContent = `${recentBackgrounds.length} / ${BACKGROUND_HISTORY_LIMIT}`;
  dom.backgroundHistory.hidden = recentBackgrounds.length === 0;
  updateBackgroundControls();
}

async function runBackgroundChange(action) {
  if (backgroundBusy) return;
  backgroundBusy = true;
  updateBackgroundControls();
  try {
    await action();
  } catch {
    setFormStatus(dom.backgroundStatus, 'Could not update background history in this browser.', 'error');
  } finally {
    backgroundBusy = false;
    updateBackgroundControls();
  }
}

async function useRecentBackground(entry) {
  showBackground(backgroundImageBlob(entry.image));
  currentBackgroundId = entry.id;
  recentBackgrounds = rememberBackground(recentBackgrounds, entry);
  renderBackgroundHistory();
  try {
    await backgroundTransaction('readwrite', (store) => {
      store.put(entry.image, 'current');
      store.put(entry.id, 'current-id');
      return store.put(recentBackgrounds, 'recent');
    });
    setFormStatus(dom.backgroundStatus, 'Background saved in this browser.', 'ok');
  } catch {
    setFormStatus(dom.backgroundStatus, 'Background applied, but this browser could not store it; it resets on reload.', 'error');
  }
}

async function deleteRecentBackground(id) {
  const next = recentBackgrounds.filter((entry) => entry.id !== id);
  await backgroundTransaction('readwrite', (store) => store.put(next, 'recent'));
  recentBackgrounds = next;
  renderBackgroundHistory();
  setFormStatus(dom.backgroundStatus, 'Background removed from history.', 'ok');
}

async function chooseBackground(file) {
  if (!file) return;
  setFormStatus(dom.backgroundStatus, 'Preparing image…', 'busy');
  try {
    const image = await encodeBackground(file);
    await useRecentBackground({ id: crypto.randomUUID(), name: file.name.slice(0, 120), image });
  } catch (error) {
    setFormStatus(dom.backgroundStatus, error.message, 'error');
  } finally {
    dom.backgroundFile.value = '';
  }
}

async function removeBackground() {
  showBackground(null);
  currentBackgroundId = null;
  renderBackgroundHistory();
  try {
    await backgroundTransaction('readwrite', (store) => {
      store.delete('current-id');
      return store.delete('current');
    });
    setFormStatus(dom.backgroundStatus, 'Background removed.', 'ok');
  } catch {
    setFormStatus(dom.backgroundStatus, 'Background removed for this page; stored data could not be cleared.', 'error');
  }
}

async function restoreBackground() {
  updateBackgroundControls();
  try {
    applyBackgroundSettings(parseBackgroundSettings(localStorage.getItem(BACKGROUND_SETTINGS_KEY)));
  } catch {
    applyBackgroundSettings({ ...BACKGROUND_DEFAULTS });
  }
  try {
    const current = await readStoredBackgroundImage(
      await backgroundTransaction('readonly', (store) => store.get('current')));
    if (current) {
      try {
        dom.backgroundPalette.checked = localStorage.getItem(BACKGROUND_PALETTE_KEY) === 'image';
      } catch {
        // Keep the image without applying a saved palette preference.
      }
      showBackground(backgroundImageBlob(current));
    }
    const storedId = await backgroundTransaction('readonly', (store) => store.get('current-id'));
    const recent = await backgroundTransaction('readonly', (store) => store.get('recent'));
    if (Array.isArray(recent)) {
      for (const entry of recent.slice(0, BACKGROUND_HISTORY_LIMIT)) {
        if (!entry || typeof entry.id !== 'string' || typeof entry.name !== 'string') continue;
        const image = await readStoredBackgroundImage(entry.image ?? entry.blob);
        if (image) recentBackgrounds.push({ id: entry.id, name: entry.name, image });
      }
      // Older stores have no current-id; the front entry was the last one applied.
      if (current) currentBackgroundId = typeof storedId === 'string' ? storedId : recent[0]?.id ?? null;
    } else if (recent === undefined && current) {
      recentBackgrounds = [{ id: 'previous-background', name: 'Previous background', image: current }];
      currentBackgroundId = 'previous-background';
    }
  } catch {
    // No stored background, or storage is blocked: keep the theme background.
  } finally {
    backgroundBusy = false;
    renderBackgroundHistory();
  }
}

dom.backgroundChoose.addEventListener('click', () => dom.backgroundFile.click());
dom.backgroundFile.addEventListener('change', () => void runBackgroundChange(() => chooseBackground(dom.backgroundFile.files?.[0])));
dom.backgroundRemove.addEventListener('click', () => void runBackgroundChange(removeBackground));
dom.backgroundDim.addEventListener('input', saveBackgroundSettings);
dom.backgroundBlur.addEventListener('input', saveBackgroundSettings);
dom.backgroundPalette.addEventListener('change', () => setBackgroundPalette(dom.backgroundPalette.checked));
dom.backgroundPaletteModes.addEventListener('change', ({ target }) => {
  if (target.name !== 'background-palette-mode') return;
  setBackgroundPaletteMode(target.value);
  void refreshBackgroundPalette();
});
try {
  setBackgroundPaletteMode(localStorage.getItem(BACKGROUND_PALETTE_MODE_KEY));
} catch {
  setBackgroundPaletteMode('auto');
}
dom.theme.addEventListener('change', ({ target }) => {
  if (target.name === 'theme' && target.checked && themes.has(target.value)) {
    setBackgroundPalette(false);
  }
});
void restoreBackground();

/* Composer status, menus, and reply usage */

const TEAMWORK_KEY = 'nxa.teamwork';
const EFFORT_LABELS = { inherit: 'Default', low: 'Low', none: 'Off' };
const SVG_NS = 'http://www.w3.org/2000/svg';

// Compact token counts for chips: 57285 -> "57.3K", 1000000 -> "1M".
function formatCompactTokens(value) {
  if (!Number.isFinite(value)) return '—';
  if (value < 1000) return String(Math.round(value));
  if (value < 1_000_000) return `${Math.round(value / 100) / 10}K`;
  return `${Math.round(value / 100_000) / 10}M`;
}

function icon(paths, size = 15) {
  const svg = document.createElementNS(SVG_NS, 'svg');
  svg.setAttribute('width', String(size));
  svg.setAttribute('height', String(size));
  svg.setAttribute('viewBox', '0 0 24 24');
  svg.setAttribute('fill', 'none');
  svg.setAttribute('stroke', 'currentColor');
  svg.setAttribute('stroke-width', '1.8');
  svg.setAttribute('stroke-linecap', 'round');
  svg.setAttribute('stroke-linejoin', 'round');
  svg.setAttribute('aria-hidden', 'true');
  for (const d of paths) {
    const path = document.createElementNS(SVG_NS, 'path');
    path.setAttribute('d', d);
    svg.append(path);
  }
  return svg;
}

const ICONS = {
  copy: ['M9 9h10v10H9z', 'M5 15V5h10'],
  check: ['M5 12.5 10 17l9-10'],
  usage: ['M4 7c0-1.7 3.6-3 8-3s8 1.3 8 3-3.6 3-8 3-8-1.3-8-3Z', 'M4 7v5c0 1.7 3.6 3 8 3s8-1.3 8-3V7', 'M4 12v5c0 1.7 3.6 3 8 3s8-1.3 8-3v-5'],
  shield: ['M12 3 5 6v5c0 4.5 3 8.3 7 10 4-1.7 7-5.5 7-10V6Z'],
};

function readTeamworkPreference() {
  try {
    return localStorage.getItem(TEAMWORK_KEY) !== 'off';
  } catch {
    return true;
  }
}

function selectedModelEntry() {
  const id = state.session ? state.sessionModel : state.selection?.model;
  return state.config?.models?.find((entry) => entry.id === id) || null;
}

function sessionProviderEntry() {
  const id = state.session ? state.sessionProvider : state.selection?.provider;
  return state.config?.providers?.find((entry) => entry.id === id) || null;
}

// Effective task effort for the selected model: model, provider, then global.
function effectiveEffort() {
  if (!state.selection || state.selection.demo) return 'inherit';
  const model = state.config?.models?.find((entry) => entry.id === state.selection.model);
  const provider = state.config?.providers?.find((entry) => entry.id === state.selection.provider);
  return model?.task_reasoning_effort || provider?.task_reasoning_effort
    || state.config?.task_reasoning_effort || 'inherit';
}

// Teamwork needs a configured model and a bound local project. The server
// makes the final decision and reports it when the session is created.
function teamworkEligibility() {
  if (!state.connected) return 'Connect to use agent teamwork.';
  if (!state.selection || state.selection.demo) return 'Needs a configured model; the demo script cannot start helpers.';
  if (!state.projects?.enabled) return 'Needs local project tools (start the server with --tools real).';
  const project = state.session ? state.sessionProjectId : state.projectSelection?.id;
  if (!project) return 'Needs a project for this session.';
  return '';
}

function teamworkHelpText() {
  const base = 'Lets the agent explore or propose changes in the background. In eligible projects you can also allow file edits for one task. Helpers cannot run commands.';
  const blocked = teamworkEligibility();
  if (blocked) return `${base} ${blocked}`;
  if (state.session && state.sessionDelegation === true && state.sessionDelegationActive === false) {
    return `${base} The server did not enable helpers for this session's model.`;
  }
  if (state.session && (state.sessionDelegation ?? true) !== state.teamwork) {
    return state.savedPersistence
      ? `${base} The change applies when you send the next message.`
      : `${base} Start a new session to apply the change (switching needs --session-store).`;
  }
  return base;
}

function updateModelTrigger() {
  const label = state.selection ? state.selection.label : 'No model';
  dom.modelTriggerName.textContent = label;
  const effort = EFFORT_LABELS[effectiveEffort()] || 'Default';
  dom.modelTriggerEffort.textContent = state.selection && !state.selection.demo ? effort : '';
  dom.modelTrigger.title = state.selection ? `${state.selection.label} — ${state.selection.detail}` : 'No model';
  dom.menuModelValue.textContent = label;
  dom.menuEffortValue.textContent = effort;
  const blocked = teamworkEligibility();
  dom.teamworkSwitch.setAttribute('aria-checked', String(!blocked && state.teamwork !== false));
  dom.teamworkSwitch.disabled = Boolean(blocked);
  dom.teamworkHelp.textContent = teamworkHelpText();
  dom.menuEffort.disabled = !state.selection || state.selection.demo;
  updateToolsModeChip();
  renderContextMeter();
  renderHelperStatus();
}

function canChooseToolsMode() {
  const mode = state.projects?.mode;
  return state.connected && (mode === 'development' || mode === 'windows-beta');
}

function updateToolsModeChip() {
  const mode = state.connected ? state.projects?.mode : '';
  const labels = {
    development: ['Auto in project', 'Project and temporary file changes and sandboxed commands run automatically. External paths ask first.'],
    strict: ['Ask first', 'Edits and commands wait for your approval. Reads stay inside the project.'],
    'windows-read-only': ['Windows read/list only', 'Project reads and listings are available. Edits and command execution are unavailable.'],
    'windows-beta': state.projects?.automatic_creation === true
      ? ['Auto in project · Windows Beta', `Project reads and new files run automatically. ${state.projects?.automatic_commands === true ? 'PowerShell commands run automatically through MXC.' : 'PowerShell commands require approval.'} Direct overwrites and patches are unavailable. MXC does not isolate NTFS hard links by object.`]
      : ['Ask first · Windows Beta', 'New files and PowerShell commands require approval. Direct overwrites and patches are unavailable. MXC does not isolate NTFS hard links by object.'],
    fakes: ['Demo tools', 'Scripted test tools; nothing touches your files.'],
    container: ['Container', 'Tools run in the configured container.'],
  };
  const entry = labels[mode];
  dom.toolsMode.hidden = !entry;
  const canChoose = canChooseToolsMode();
  if (!canChoose) state.readOnlyNextTask = false;
  const readOnly = canChoose && Boolean(state.readOnlyNextTask);
  const canEdit = canChoose && !readOnly && canAllowHelperEdits();
  const helperHidden = !canEdit;
  const helperVisibilityChanged = dom.toolsModeHelper.hidden !== helperHidden;
  const helperDisabled = helperHidden || Boolean(state.submitting);
  const moveHelperFocus = helperDisabled && document.activeElement === dom.allowHelperEdits;
  if (!canEdit) state.allowHelperEditsNextTask = false;
  dom.toolsModeHelper.hidden = helperHidden;
  dom.allowHelperEdits.disabled = helperDisabled;
  dom.allowHelperEdits.checked = state.allowHelperEditsNextTask === true;
  dom.composerModeHint.hidden = !canChoose;
  if (canChoose) dom.message.setAttribute('aria-describedby', dom.composerModeHint.id);
  else dom.message.removeAttribute('aria-describedby');
  dom.toolsMode.disabled = !canChoose;
  if (!canChoose) {
    dom.toolsModeAnnouncement.textContent = '';
    hidePopoverIfOpen(dom.toolsModeMenu);
  }
  if (!entry) return;
  const label = readOnly ? dom.toolsModeReadOnly.textContent : entry[0];
  dom.toolsMode.replaceChildren(icon(ICONS.shield, 13), document.createTextNode(label));
  if (canChoose) dom.toolsMode.append(node('span', 'chevron'));
  dom.toolsMode.title = readOnly
    ? 'Read and search only. Edits and commands are blocked for the next task.'
    : entry[1];
  dom.toolsModeAuto.textContent = entry[0];
  dom.toolsModeAuto.title = entry[1];
  dom.toolsModeAuto.setAttribute('aria-pressed', String(!readOnly));
  dom.toolsModeReadOnly.setAttribute('aria-pressed', String(readOnly));
  if (canChoose && (helperVisibilityChanged || moveHelperFocus) && popoverIsOpen(dom.toolsModeMenu)) {
    if (helperVisibilityChanged) positionPopover(dom.toolsModeMenu, dom.toolsMode, 'start');
    if (moveHelperFocus) (readOnly ? dom.toolsModeReadOnly : dom.toolsModeAuto).focus();
  }
}

function canAllowHelperEdits() {
  if (state.projects?.mode !== 'development'
    || state.teamwork === false || teamworkEligibility() || state.readOnlyNextTask) return false;
  if (!state.session) return state.projects?.writable_helpers === true;
  return state.sessionWritableHelpers === true && state.sessionDelegation !== false
    && state.selection.provider === state.sessionProvider && state.selection.model === state.sessionModel;
}

function chooseToolsMode(readOnly) {
  if (!canChooseToolsMode() || Boolean(state.readOnlyNextTask) === readOnly) return;
  state.readOnlyNextTask = readOnly;
  updateToolsModeChip();
  const selected = readOnly ? dom.toolsModeReadOnly : dom.toolsModeAuto;
  dom.toolsModeAnnouncement.textContent = `${selected.textContent} for the next task.`;
}

function renderHelperStatus() {
  if (state.historyRender) return;
  let running = 0;
  const tasks = [];
  if (state.active) {
    for (const job of state.delegateJobs.values()) {
      if (job.state !== 'running' || job.run !== state.run) continue;
      running += 1;
      if (job.task) tasks.push(`${delegateRoleLabel(job.role)} · ${job.task}`);
    }
  } else {
    running = Number(state.inbox?.pending_child_results) || 0;
  }
  dom.helperStatus.hidden = running === 0;
  dom.helperStatus.textContent = `${running} helper${running === 1 ? '' : 's'} running`;
  dom.helperStatus.title = tasks.length ? tasks.join('\n') : 'Background helper results arrive when they finish.';
}

function updateContextEstimate(detail) {
  const estimated = Number(detail.estimated_input_tokens);
  const window = Number(detail.context_window_tokens);
  if (!Number.isFinite(estimated) || !Number.isFinite(window) || window <= 0) return;
  state.context = {
    estimated,
    window,
    trigger: Number.isFinite(detail.context_trigger_percent) ? detail.context_trigger_percent : null,
    target: Number.isFinite(detail.context_target_percent) ? detail.context_target_percent : null,
    maxOutput: Number.isFinite(detail.max_output_tokens) ? detail.max_output_tokens : null,
    strategy: typeof detail.compaction_strategy === 'string' ? detail.compaction_strategy : '',
  };
  renderContextMeter();
}

const popoverSupported = (() => {
  if (typeof HTMLElement.prototype.showPopover !== 'function'
    || typeof HTMLElement.prototype.hidePopover !== 'function') return false;
  try {
    document.querySelector(':popover-open');
    return true;
  } catch {
    return false;
  }
})();
if (!popoverSupported) document.documentElement.classList.add('no-popover');

function popoverIsOpen(element) {
  if (element.classList.contains('popover-fallback-open')) return true;
  if (!popoverSupported) return false;
  try {
    return element.matches(':popover-open');
  } catch {
    return false;
  }
}

function dispatchPopoverToggle(panel, newState) {
  const event = new Event('toggle');
  event.oldState = newState === 'open' ? 'closed' : 'open';
  event.newState = newState;
  panel.dispatchEvent(event);
}

function openFallbackPopover(panel) {
  for (const other of document.querySelectorAll('.popover-fallback-open')) {
    if (other !== panel) closeFallbackPopover(other);
  }
  panel.classList.add('popover-fallback-open');
  dispatchPopoverToggle(panel, 'open');
}

function closeFallbackPopover(panel) {
  if (!panel.classList.contains('popover-fallback-open')) return;
  panel.classList.remove('popover-fallback-open');
  dispatchPopoverToggle(panel, 'closed');
}

function hidePopoverIfOpen(element) {
  if (!popoverIsOpen(element)) return;
  if (popoverSupported) element.hidePopover();
  else closeFallbackPopover(element);
}

// WebKit can omit the Popover API. Keep the same toggles and placement with
// a class-based fallback; CSS keeps closed panels hidden either way.
if (!popoverSupported) {
  document.addEventListener('click', (event) => {
    const trigger = event.target.closest?.('[popovertarget]');
    if (trigger) {
      const panel = document.getElementById(trigger.getAttribute('popovertarget'));
      if (!panel) return;
      event.preventDefault();
      if (popoverIsOpen(panel)) closeFallbackPopover(panel);
      else openFallbackPopover(panel);
      return;
    }
    if (event.target.closest?.('.popover-fallback-open')) return;
    for (const panel of document.querySelectorAll('.popover-fallback-open')) closeFallbackPopover(panel);
  });
  document.addEventListener('keydown', (event) => {
    if (event.key !== 'Escape') return;
    const open = document.querySelector('.popover-fallback-open');
    if (!open) return;
    event.preventDefault();
    closeFallbackPopover(open);
  });
}

function renderContextMeter() {
  const context = state.context;
  dom.contextMeter.hidden = !context;
  if (!context) {
    hidePopoverIfOpen(dom.contextPanel);
    return;
  }
  const ratio = Math.min(1, context.estimated / context.window);
  const percent = Math.round(ratio * 100);
  const label = context.estimated > 0 && percent === 0 ? '<1%' : `${percent}%`;
  dom.contextPercent.textContent = label;
  dom.contextPanelPercent.textContent = label;
  dom.contextRing.setAttribute('stroke-dasharray', `${Math.max(ratio * 100, 0.5)} 100`);
  const warnAt = context.trigger ?? 80;
  dom.contextMeter.dataset.level = percent >= warnAt ? 'high' : percent >= warnAt - 15 ? 'medium' : 'low';
  dom.contextMeter.setAttribute('aria-label', `Context usage: ${label} of ${formatCompactTokens(context.window)} tokens`);
  dom.contextPanelTotal.textContent = `~${formatCompactTokens(context.estimated)} / ${formatCompactTokens(context.window)}`;
  dom.contextBarFill.style.width = `${ratio * 100}%`;
  dom.contextBarTrigger.hidden = context.trigger === null;
  if (context.trigger !== null) dom.contextBarTrigger.style.left = `${Math.min(100, context.trigger)}%`;
  const rows = [['Input estimate', `~${formatCompactTokens(context.estimated)}`]];
  if (context.maxOutput !== null) rows.push(['Output reserve', `~${formatCompactTokens(context.maxOutput)}`]);
  if (context.trigger !== null) {
    const method = context.strategy === 'truncate' ? 'truncate' : 'summarize';
    rows.push(['Compacts at', `${context.trigger}%${context.target !== null ? ` → ${context.target}%` : ''} · ${method}`]);
  }
  fillRows(dom.contextRows, rows);
}

function fillRows(list, rows) {
  list.replaceChildren();
  for (const [name, value, tone] of rows) {
    const row = node('div', 'popover-row');
    if (tone) row.dataset.tone = tone;
    row.append(node('dt', '', name), node('dd', '', value));
    list.append(row);
  }
}

function copyButton(text, label = 'Copy reply') {
  const button = node('button', 'reply-action');
  button.type = 'button';
  const show = (paths, description) => {
    button.replaceChildren(icon(paths));
    button.title = description;
    button.setAttribute('aria-label', description);
  };
  let reset;
  show(ICONS.copy, label);
  button.addEventListener('click', async () => {
    try {
      await navigator.clipboard.writeText(text);
      clearTimeout(reset);
      show(ICONS.check, 'Copied');
      reset = setTimeout(() => show(ICONS.copy, label), 1500);
    } catch {
      clearTimeout(reset);
      show(ICONS.copy, 'Copy failed: clipboard access was refused');
    }
  });
  return button;
}

let popoverSequence = 0;

// Provider counters differ by protocol: Chat Completions and Responses
// include cached tokens in input; Anthropic Messages reports them separately.
function usageBreakdown(usage, protocol) {
  if (!usage) return null;
  const known = (value) => Number.isFinite(value);
  const inclusive = protocol !== 'anthropic_messages';
  const cacheRead = known(usage.cacheRead) ? usage.cacheRead : null;
  const cacheWrite = known(usage.cacheWrite) ? usage.cacheWrite : null;
  const input = known(usage.input) ? usage.input : null;
  const output = known(usage.output) ? usage.output : null;
  if (input === null && output === null) return null;
  const promptTotal = input === null ? null
    : inclusive ? input : input + (cacheRead || 0) + (cacheWrite || 0);
  const uncached = input === null ? null : inclusive ? Math.max(0, input - (cacheRead || 0)) : input;
  return {
    total: (promptTotal || 0) + (output || 0),
    promptTotal, uncached, cacheRead, cacheWrite, output,
    hitRate: promptTotal && cacheRead !== null ? cacheRead / promptTotal : null,
  };
}

function usageChip(detail) {
  const provider = sessionProviderEntry();
  const breakdown = usageBreakdown(state.lastUsage, provider?.protocol);
  const button = node('button', 'reply-action usage-chip');
  button.type = 'button';
  button.append(icon(ICONS.usage));
  button.append(node('span', '', breakdown ? `Usage ${formatCompactTokens(breakdown.total)} tok` : 'Usage not reported'));
  const panel = node('div', 'popover-panel usage-panel');
  panel.id = `usage-panel-${++popoverSequence}`;
  panel.setAttribute('popover', '');
  panel.setAttribute('role', 'dialog');
  panel.setAttribute('aria-label', 'Run usage');
  button.setAttribute('popovertarget', panel.id);
  button.setAttribute('aria-label', 'Show run usage');
  const head = node('div', 'popover-head');
  const title = node('span', 'popover-title');
  title.append(icon(ICONS.usage), document.createTextNode('Run usage'));
  head.append(title, node('span', '', breakdown ? `${breakdown.total.toLocaleString()} tok` : 'Not reported'));
  panel.append(head);
  const rows = [];
  const model = selectedModelEntry();
  if (state.sessionProvider) rows.push(['Provider / model', `${state.sessionProvider}/${model?.name || state.sessionModel || 'default'}`]);
  else rows.push(['Model', 'Demo script']);
  const tokens = (value) => value === null ? 'Not reported' : `${value.toLocaleString()} tok`;
  if (breakdown) {
    if (breakdown.hitRate !== null) rows.push(['Cache hit', `${Math.round(breakdown.hitRate * 1000) / 10}%`]);
    rows.push(['Uncached input', tokens(breakdown.uncached)]);
    if (breakdown.cacheRead !== null) rows.push(['Cached input', tokens(breakdown.cacheRead)]);
    if (breakdown.cacheWrite !== null) rows.push(['Cache write', tokens(breakdown.cacheWrite)]);
    rows.push(['Output', tokens(breakdown.output)]);
  }
  let helperInput = 0;
  let helperOutput = 0;
  let helperKnown = false;
  for (const record of state.tools.values()) {
    if (!record.helperUsage) continue;
    helperKnown = true;
    helperInput += record.helperUsage.input || 0;
    helperOutput += record.helperUsage.output || 0;
  }
  if (helperKnown) rows.push(['Helpers (separate)', `${formatCompactTokens(helperInput)} in · ${formatCompactTokens(helperOutput)} out`]);
  if (detail.persistence) {
    rows.push(['History', persistenceLabel(detail.persistence), detail.persistence === 'SaveFailed' ? 'error' : '']);
  }
  const list = node('dl', 'popover-rows');
  fillRows(list, rows);
  panel.append(list);
  if (!breakdown) panel.append(node('p', 'popover-note', 'The provider did not report token counts for this run.'));
  const wrap = node('span', 'usage-wrap');
  wrap.append(button, panel);
  panel.addEventListener('toggle', (event) => {
    if (event.newState === 'open') positionPopover(panel, button, 'start');
  });
  return wrap;
}

// Popovers sit in the top layer; place them above their trigger and keep
// them on screen. Positions use CSSOM, which the style CSP allows.
function positionPopover(panel, anchor, align = 'end', below = false) {
  // Rectangles are in viewport pixels; inline offsets are scaled by the page
  // zoom, so convert back before assigning them.
  const zoom = interfaceZoom();
  const rect = anchor.getBoundingClientRect();
  const box = panel.getBoundingClientRect();
  const margin = 8;
  const topMargin = margin + (Number.parseFloat(dom.root.style.getPropertyValue('--macos-titlebar-height')) || 0);
  let left = align === 'start' ? rect.left : rect.right - box.width;
  left = Math.max(margin, Math.min(left, window.innerWidth - box.width - margin));
  const bottom = rect.bottom + margin;
  let top = below && bottom + box.height <= window.innerHeight - margin ? bottom : rect.top - box.height - margin;
  if (top < topMargin) top = Math.min(rect.bottom + margin, window.innerHeight - box.height - margin);
  panel.style.left = `${left / zoom}px`;
  panel.style.top = `${Math.max(topMargin, top) / zoom}px`;
}

function showMenuView(view) {
  for (const element of [dom.menuMain, dom.menuModels, dom.menuEfforts]) element.hidden = element !== view;
  if (view === dom.menuModels) renderModelOptions();
  if (view === dom.menuEfforts) renderEffortOptions();
  positionPopover(dom.modelMenu, dom.modelTrigger);
  (view.querySelector('[aria-checked="true"]') || view.querySelector('button:not(:disabled)'))?.focus();
}

function menuOption(label, detail, checked, disabled, onSelect) {
  const button = node('button', 'menu-option');
  button.type = 'button';
  button.setAttribute('role', 'menuitemradio');
  button.setAttribute('aria-checked', String(checked));
  button.disabled = disabled;
  const text = node('span', 'menu-option-text');
  text.append(node('span', '', label));
  if (detail) text.append(node('span', 'menu-option-detail', detail));
  button.append(text);
  button.addEventListener('click', onSelect);
  return button;
}

function renderModelOptions() {
  dom.menuModelOptions.replaceChildren();
  const selected = state.selection ? choiceKey(state.selection) : '';
  state.choices.forEach((choice, index) => {
    dom.menuModelOptions.append(menuOption(choice.label, choice.detail, choiceKey(choice) === selected, dom.model.disabled, () => {
      dom.model.value = String(index);
      dom.model.dispatchEvent(new Event('change'));
      showMenuView(dom.menuMain);
    }));
  });
}

function renderEffortOptions() {
  dom.menuEffortOptions.replaceChildren();
  const current = state.config?.task_reasoning_effort || 'inherit';
  const busy = !state.connected || state.thinkingSaving || Boolean(state.configSaving);
  for (const [value, detail] of [['inherit', 'Use each adapter\'s normal behavior'], ['low', 'Request low-effort thinking'], ['none', 'Turn thinking off']]) {
    dom.menuEffortOptions.append(menuOption(EFFORT_LABELS[value], detail, value === current, busy, () => {
      // Reuse the Settings form so validation, status, and refresh stay in one place.
      dom.taskThinking.value = value;
      dom.thinkingForm.requestSubmit();
      showMenuView(dom.menuMain);
    }));
  }
  const effective = effectiveEffort();
  const override = effective !== current ? ` This model resolves to ${EFFORT_LABELS[effective] || effective} through its own or its provider's override.` : '';
  dom.menuEffortHelp.textContent = `Global default for new sessions. Only detected Ollama Direct / Chat Completions endpoints accept Low or Off; other adapters refuse an override.${override}`;
}

/* Sidebar visibility */

const SIDEBAR_KEY = 'nxa.sidebar';
const narrowSidebar = window.matchMedia('(max-width: 720px)');

// Wide layouts remember the collapsed state; narrow layouts use a drawer that
// starts closed and is never persisted.
function readSidebarPreference() {
  try {
    return localStorage.getItem(SIDEBAR_KEY) !== 'closed';
  } catch {
    return true;
  }
}

function setSidebarOpen(open, { persist = false } = {}) {
  if (!open && openFallbackProjectMenu) hidePopoverIfOpen(openFallbackProjectMenu);
  document.body.dataset.sidebar = open ? 'open' : 'closed';
  const label = open ? 'Hide sidebar' : 'Show sidebar';
  dom.toggleSidebar.setAttribute('aria-expanded', String(open));
  dom.toggleSidebar.setAttribute('aria-label', label);
  dom.toggleSidebar.title = label;
  dom.sidebarBackdrop.hidden = !(open && narrowSidebar.matches);
  dom.sidebar.inert = !open;
  if (!persist || narrowSidebar.matches) return;
  try {
    localStorage.setItem(SIDEBAR_KEY, open ? 'open' : 'closed');
  } catch {
    // The preference is a convenience; the toggle still works for this page.
  }
}

function applySidebarLayout() {
  setSidebarOpen(narrowSidebar.matches ? false : readSidebarPreference());
}

function closeNarrowSidebar() {
  if (narrowSidebar.matches && document.body.dataset.sidebar === 'open') {
    setSidebarOpen(false);
    dom.toggleSidebar.focus();
  }
}

/* Sidebar width */

const SIDEBAR_WIDTH_KEY = 'nxa.sidebar-width';
const SIDEBAR_WIDTH = { min: 200, max: 480, step: 16 };

// Keeps the sidebar within its limits and leaves room for the conversation.
function clampSidebarWidth(width, viewport) {
  const room = Number.isFinite(viewport) ? Math.max(SIDEBAR_WIDTH.min, Math.floor(viewport * 0.5)) : SIDEBAR_WIDTH.max;
  const number = Number(width);
  if (!Number.isFinite(number)) return null;
  return Math.round(Math.min(SIDEBAR_WIDTH.max, room, Math.max(SIDEBAR_WIDTH.min, number)));
}

function viewportCssWidth() {
  return window.innerWidth / interfaceZoom();
}

function setSidebarWidth(width, { persist = false } = {}) {
  const value = width === null ? null : clampSidebarWidth(width, viewportCssWidth());
  if (value === null) document.body.style.removeProperty('--sidebar-custom-width');
  else document.body.style.setProperty('--sidebar-custom-width', `${value}px`);
  dom.sidebarResizer.setAttribute('aria-valuenow', String(Math.round(currentSidebarWidth())));
  if (!persist) return;
  try {
    if (value === null) localStorage.removeItem(SIDEBAR_WIDTH_KEY);
    else localStorage.setItem(SIDEBAR_WIDTH_KEY, String(value));
  } catch {
    // The width still applies to this page.
  }
}

function restoreSidebarWidth() {
  let saved = null;
  try {
    saved = localStorage.getItem(SIDEBAR_WIDTH_KEY);
  } catch {
    saved = null;
  }
  setSidebarWidth(saved === null ? null : Number(saved));
}

// The logical width, not the measured one: the column animates between values.
function currentSidebarWidth() {
  const style = getComputedStyle(document.body);
  return parseFloat(style.getPropertyValue('--sidebar-custom-width'))
    || parseFloat(style.getPropertyValue('--sidebar-width'))
    || 260;
}

dom.sidebarResizer.addEventListener('pointerdown', (event) => {
  if (event.button !== 0 || narrowSidebar.matches) return;
  event.preventDefault();
  dom.sidebarResizer.setPointerCapture(event.pointerId);
  document.body.dataset.resizing = 'sidebar';
  const left = dom.sidebar.getBoundingClientRect().left;
  const move = (moveEvent) => setSidebarWidth((moveEvent.clientX - left) / interfaceZoom());
  const end = () => {
    delete document.body.dataset.resizing;
    dom.sidebarResizer.removeEventListener('pointermove', move);
    setSidebarWidth(currentSidebarWidth(), { persist: true });
  };
  dom.sidebarResizer.addEventListener('pointermove', move);
  dom.sidebarResizer.addEventListener('pointerup', end, { once: true });
  dom.sidebarResizer.addEventListener('pointercancel', end, { once: true });
});
dom.sidebarResizer.addEventListener('dblclick', () => setSidebarWidth(null, { persist: true }));
dom.sidebarResizer.addEventListener('keydown', (event) => {
  const delta = { ArrowLeft: -SIDEBAR_WIDTH.step, ArrowRight: SIDEBAR_WIDTH.step }[event.key];
  if (delta) {
    event.preventDefault();
    setSidebarWidth(currentSidebarWidth() + delta, { persist: true });
  } else if (event.key === 'Home' || event.key === 'End') {
    event.preventDefault();
    setSidebarWidth(event.key === 'Home' ? SIDEBAR_WIDTH.min : SIDEBAR_WIDTH.max, { persist: true });
  } else if (event.key === 'Enter') {
    event.preventDefault();
    setSidebarWidth(null, { persist: true });
  }
});
window.addEventListener('resize', () => {
  if (document.body.style.getPropertyValue('--sidebar-custom-width')) setSidebarWidth(currentSidebarWidth());
});
restoreSidebarWidth();

/* Settings navigation */

function selectSettingsSection(id) {
  if (!dom.settingsPanels.some((panel) => panel.id === id)) return;
  for (const panel of dom.settingsPanels) panel.hidden = panel.id !== id;
  for (const button of dom.settingsButtons) {
    if (button.dataset.settingsSection === id) button.setAttribute('aria-current', 'page');
    else button.removeAttribute('aria-current');
  }
  dom.settingsContent.scrollTop = 0;
}

/* Wiring */

for (const button of dom.settingsButtons) {
  button.addEventListener('click', () => {
    const id = button.dataset.settingsSection;
    selectSettingsSection(id);
    if (id === 'plugins-block' && pluginFile) void loadPlugins();
  });
}

const pluginFile = document.querySelector('#plugin-file');
const pluginStatus = document.querySelector('#plugin-status');
const pluginItems = document.querySelector('#plugin-items');
let pluginBusy = false;

async function loadPlugins(action) {
  if (!pluginFile || !pluginStatus || !pluginItems || pluginBusy) return;
  pluginBusy = true;
  pluginFile.disabled = true;
  pluginItems.inert = true;
  pluginStatus.textContent = 'Loading…';
  try {
    const body = typeof action === 'function' ? await action() : action;
    const reply = await api('/plugins', body ? { method: 'POST', body } : {});
    pluginItems.replaceChildren();
    for (const { manifest, enabled, read_directory: readDirectory } of reply.items) {
      const item = node('details', 'info-box');
      item.open = !enabled;
      item.append(node('summary', '', `${manifest.id} · ${enabled ? 'Enabled' : 'Disabled'}`));
      if (manifest.session_argv) {
        item.append(node('p', '', 'Session process (starts after approval; reused within this session):'));
        item.append(node('pre', '', JSON.stringify(manifest.session_argv)));
        item.append(node('p', '', 'The tool entries below show fixed request arguments, not separate commands.'));
      }
      for (const tool of manifest.tools) {
        item.append(node('p', '', `${tool.name}: ${tool.description}`));
        item.append(node('pre', '', JSON.stringify(tool.exec ?? tool.argv)));
        if (tool.input_schema) item.append(node('pre', '', JSON.stringify(tool.input_schema, null, 2)));
        const canApproveForTask = tool.run_approval ?? Boolean(manifest.session_argv);
        if (canApproveForTask) item.append(node('p', '', 'Can be approved for one task at a time.'));
      }
      if (readDirectory) {
        item.append(node('p', '', 'External read-only access (applies to every tool in this plugin):'));
        item.append(node('pre', '', readDirectory));
      }
      if (reply.read_directory_supported && manifest.version === 2 && !enabled) {
        const directory = node('input');
        directory.setAttribute('aria-label', 'External read-only directory');
        directory.placeholder = '/absolute/path/to/runtime';
        directory.value = readDirectory ?? '';
        const save = node('button', '', 'Save read-only directory');
        save.type = 'button';
        save.addEventListener('click', () => void loadPlugins({
          action: 'set-read-directory', id: manifest.id, directory: directory.value.trim() || null,
        }));
        item.append(node('p', '', 'Optional: allow this plugin to read one trusted runtime folder. Clear and save to remove access.'));
        item.append(directory, save);
      }
      for (const action of enabled ? ['disable'] : ['enable', 'remove']) {
        const button = node('button', '', action[0].toUpperCase() + action.slice(1));
        button.type = 'button';
        button.addEventListener('click', () => void loadPlugins({ action, id: manifest.id }));
        item.append(button);
      }
      pluginItems.append(item);
    }
    pluginStatus.textContent = reply.warning ?? (reply.items.length ? '' : 'No plugins imported.');
  } catch (error) {
    pluginStatus.textContent = error.message;
  } finally {
    pluginBusy = false;
    pluginFile.disabled = false;
    pluginItems.inert = false;
  }
}

pluginFile?.addEventListener('change', () => {
  const file = pluginFile.files[0];
  pluginFile.value = '';
  if (!file) return;
  void loadPlugins(async () => {
    if (file.size > 16 * 1024) throw new Error('Plugin manifest exceeds 16 KiB.');
    return { action: 'import', manifest: await file.text() };
  });
});

dom.openSettings.addEventListener('click', () => {
  if (!state.connected) selectSettingsSection('connection-form');
  dom.settings.showModal();
  requestAnimationFrame(() => {
    if (!state.connected) dom.token.focus();
    else dom.settings.querySelector('[aria-current="page"]')?.focus();
  });
});
dom.closeSettings.addEventListener('click', () => dom.settings.close());
dom.welcomeConnect.addEventListener('click', () => dom.openSettings.click());
dom.sideQuestionClose.addEventListener('click', () => dom.sideQuestion.close());
// Clicking the dimmed backdrop (the dialog element itself) dismisses it.
dom.sideQuestion.addEventListener('click', (event) => {
  if (event.target === dom.sideQuestion) dom.sideQuestion.close();
});
dom.sideQuestionCopy.addEventListener('click', async () => {
  try {
    await navigator.clipboard.writeText(state.sideAnswer || '');
    dom.sideQuestionCopy.textContent = 'Copied';
  } catch {
    dom.sideQuestionCopy.textContent = 'Copy failed';
  }
  setTimeout(() => { dom.sideQuestionCopy.textContent = 'Copy answer'; }, 1500);
});
dom.modelMenu.addEventListener('toggle', (event) => {
  dom.modelTrigger.setAttribute('aria-expanded', String(event.newState === 'open'));
  if (event.newState === 'open') {
    dom.teamworkHelp.hidden = true;
    dom.teamworkInfo.setAttribute('aria-expanded', 'false');
    showMenuView(dom.menuMain);
  }
});
dom.contextPanel.addEventListener('toggle', (event) => {
  dom.contextMeter.setAttribute('aria-expanded', String(event.newState === 'open'));
  if (event.newState === 'open') positionPopover(dom.contextPanel, dom.contextMeter);
});
dom.toolsModeAuto.addEventListener('click', () => chooseToolsMode(false));
dom.toolsModeReadOnly.addEventListener('click', () => chooseToolsMode(true));
dom.allowHelperEdits.addEventListener('change', () => {
  if (!dom.allowHelperEdits.disabled && canChooseToolsMode() && canAllowHelperEdits()) {
    state.allowHelperEditsNextTask = dom.allowHelperEdits.checked;
  }
  updateToolsModeChip();
});
dom.toolsModeMenu.addEventListener('keydown', (event) => {
  if (event.key !== 'Escape') return;
  event.preventDefault();
  hidePopoverIfOpen(dom.toolsModeMenu);
  dom.toolsMode.focus();
});
dom.toolsModeMenu.addEventListener('toggle', (event) => {
  const open = event.newState === 'open';
  dom.toolsMode.setAttribute('aria-expanded', String(open));
  if (!open) return;
  positionPopover(dom.toolsModeMenu, dom.toolsMode, 'start');
  (state.readOnlyNextTask ? dom.toolsModeReadOnly : dom.toolsModeAuto).focus();
});
dom.menuModel.addEventListener('click', () => showMenuView(dom.menuModels));
dom.menuEffort.addEventListener('click', () => showMenuView(dom.menuEfforts));
for (const back of dom.modelMenu.querySelectorAll('[data-menu-back]')) {
  back.addEventListener('click', () => showMenuView(dom.menuMain));
}
dom.teamworkInfo.addEventListener('click', () => {
  const open = dom.teamworkHelp.hidden;
  dom.teamworkHelp.hidden = !open;
  dom.teamworkInfo.setAttribute('aria-expanded', String(open));
  positionPopover(dom.modelMenu, dom.modelTrigger);
});
dom.teamworkSwitch.addEventListener('click', () => {
  if (dom.teamworkSwitch.disabled) return;
  state.teamwork = state.teamwork === false;
  try {
    localStorage.setItem(TEAMWORK_KEY, state.teamwork ? 'on' : 'off');
  } catch {
    // The choice still applies to this page.
  }
  updateModelTrigger();
  dom.teamworkHelp.hidden = false;
  dom.teamworkInfo.setAttribute('aria-expanded', 'true');
  positionPopover(dom.modelMenu, dom.modelTrigger);
});
state.teamwork = readTeamworkPreference();
dom.toggleSidebar.addEventListener('click', () => {
  const open = document.body.dataset.sidebar !== 'open';
  setSidebarOpen(open, { persist: true });
  if (open && narrowSidebar.matches) dom.newSession.focus();
});
dom.sidebarBackdrop.addEventListener('click', closeNarrowSidebar);
narrowSidebar.addEventListener('change', applySidebarLayout);
dom.sidebar.addEventListener('keydown', (event) => {
  if (event.key === 'Escape') closeNarrowSidebar();
});
// Choosing something in the drawer returns to the conversation.
dom.sidebar.addEventListener('click', (event) => {
  if (event.target.closest('.tree-session-open, .tree-project-add, #new-session, #add-project-sidebar, #open-settings')) {
    closeNarrowSidebar();
  }
});
applySidebarLayout();
dom.addProjectSidebar.addEventListener('click', () => {
  if (!dom.settings.open) dom.settings.showModal();
  selectSettingsSection('projects-block');
  requestAnimationFrame(() => {
    dom.chooseProjectFolder.focus();
  });
});
dom.settings.addEventListener('close', () => {
  dom.token.value = '';
});

dom.imageLightbox?.addEventListener('click', closeImageLightbox);
window.addEventListener('resize', () => hideAttachmentTooltip());
document.addEventListener('keydown', (event) => {
  if (event.key !== 'Escape') return;
  if (dom.imageLightbox && !dom.imageLightbox.hidden) {
    event.preventDefault();
    closeImageLightbox();
  } else {
    hideAttachmentTooltip();
  }
});
dom.conversation.addEventListener('click', (event) => {
  const image = imageFromEvent(event);
  if (!image) return;
  event.preventDefault();
  event.stopPropagation();
  enlargeImage(image);
}, true);
dom.conversation.addEventListener('keydown', (event) => {
  if (event.key !== 'Enter' && event.key !== ' ') return;
  const image = imageFromEvent(event);
  if (!image || event.target !== image) return;
  event.preventDefault();
  enlargeImage(image);
});

dom.connectionForm.addEventListener('submit', (event) => {
  event.preventDefault();
  void connect(dom.token.value.trim() || state.credential);
});
dom.disconnect.addEventListener('click', disconnect);

dom.model.addEventListener('change', () => {
  const index = Number(dom.model.value);
  state.selection = state.choices[index] || null;
  const view = state.savedView;
  if (view && state.projects?.mode === 'windows-beta'
      && (view.needsModel || view.restoreState === 'failed')
      && currentSavedView(view) && state.selection) {
    view.needsModel = false;
    if (state.selection.demo) {
      delete view.body.provider;
      delete view.body.model;
    } else {
      view.body.provider = state.selection.provider;
      view.body.model = state.selection.model;
    }
    state.sessionProvider = view.body.provider || null;
    state.sessionModel = view.body.model || null;
    scheduleSavedRestore(view);
  }
  updateModelDisplay();
  updateControls();
});

dom.project.addEventListener('change', () => {
  const index = Number(dom.project.value);
  state.projectSelection = state.projectChoices[index] || null;
  renderSidebarTree();
  updateProjectDisplay();
  updateControls();
});

function projectImportCandidates(savedSessions, choices, index) {
  const projects = new Map(choices.map((project) => [project.id, project]));
  return savedSessions.flatMap((saved) => {
    const project = projects.get(index[saved.session]?.project);
    return !Object.hasOwn(saved, 'project') && project
      ? [{ session: saved.session, title: saved.title || 'Saved session', project }]
      : [];
  });
}

const projectImportPreview = document.querySelector('#project-import-preview');
const projectImportStatus = document.querySelector('#project-import-status');
const applyProjectImport = document.querySelector('#apply-project-import');
let projectImportRows = [];
dom.previewProjectImport.addEventListener('click', async () => {
  projectImportPreview.hidden = true;
  dom.previewProjectImport.disabled = true;
  try {
    await refreshSavedSessions();
    projectImportRows = projectImportCandidates(state.savedSessions, state.projectChoices, readSessionIndex());
    document.querySelector('#project-import-list').replaceChildren(...projectImportRows.map(({ title, project }) =>
      node('li', '', `${title} → ${project.label}`)));
    projectImportStatus.textContent = !state.savedPersistence
      ? 'Could not load saved sessions.'
      : projectImportRows.length ? '' : 'No matching unassigned sessions found in this browser.';
    projectImportPreview.hidden = !projectImportRows.length;
  } finally {
    dom.previewProjectImport.disabled = false;
  }
});
applyProjectImport.addEventListener('click', async () => {
  if (!projectImportRows.length || applyProjectImport.disabled) return;
  applyProjectImport.disabled = true;
  dom.previewProjectImport.disabled = true;
  try {
    const projects = Object.fromEntries(projectImportRows.map(({ session, project }) => [session, project.id]));
    const result = await api('/sessions/project-import', { method: 'POST', body: { projects } });
    projectImportRows = [];
    projectImportPreview.hidden = true;
    projectImportStatus.textContent = `Imported ${result.imported} assignments. Reopen the desktop app to refresh its sidebar.`;
    await refreshSavedSessions();
  } catch (error) {
    projectImportStatus.textContent = `Could not import assignments: ${error.message}`;
  } finally {
    applyProjectImport.disabled = false;
    dom.previewProjectImport.disabled = false;
  }
});

dom.chooseProjectFolder.addEventListener('click', () => void chooseProjectFolder());
dom.projectForm.addEventListener('submit', async (event) => {
  event.preventDefault();
  if (!state.connected || !state.projects?.enabled || state.projectPicking || state.projectSaving) return;
  const name = dom.projectName.value.trim();
  const path = dom.projectPath.value;
  if (!path) {
    setFormStatus(dom.projectStatus, 'Choose a project folder first.', 'error');
    return;
  }
  state.projectSaving = true;
  updateControls();
  setFormStatus(dom.projectStatus, 'Adding project…', 'busy');
  try {
    const body = { path };
    if (name) body.name = name;
    const payload = await api('/projects', { method: 'POST', body });
    state.projects = payload;
    populateProjects();
    const added = payload.project?.id;
    if (added && !state.session) {
      const choice = state.projectChoices.find((entry) => entry.id === added);
      if (choice) {
        state.projectSelection = choice;
        dom.project.value = String(state.projectChoices.indexOf(choice));
      }
    }
    renderProjectsList();
    renderSidebarTree();
    dom.projectName.value = '';
    dom.projectPath.value = '';
    dom.projectName.placeholder = 'Uses the folder name';
    setFormStatus(dom.projectStatus, `Added ${payload.project?.name || name}.`, 'ok');
    updateProjectDisplay();
    updateSessionDisplay();
    updateControls();
  } catch (error) {
    setFormStatus(dom.projectStatus, error.message, 'error');
    if (error instanceof ApiError && error.status === 401) markUnauthorized();
  } finally {
    state.projectSaving = false;
    updateControls();
  }
});

dom.newProvider.addEventListener('click', () => resetProviderForm({ open: true }));
dom.providerPresets.addEventListener('click', (event) => {
  const button = event.target.closest('[data-provider-preset]');
  if (button) applyProviderPreset(button.dataset.providerPreset);
});
dom.providerAddModel.addEventListener('click', () => {
  const provider = state.config?.providers?.find(({ id, enabled }) =>
    id === dom.providerForm.dataset.original && enabled !== false);
  if (!provider || !canLeaveEditor(dom.providerForm)) return;
  const model = state.config.models?.find(({ provider: id, name }) =>
    id === provider.id && name === provider.default_model);
  if (model) {
    if (!canLeaveEditor(dom.modelForm)) return;
    selectSettingsSection('models-block');
    editModel(model.id, { force: true });
    return;
  }
  if (!resetModelForm({ open: true })) return;
  dom.modelProvider.value = provider.id;
  dom.modelName.value = provider.default_model;
  const base = provider.default_model.replace(/[^a-zA-Z0-9_-]+/g, '-')
    .slice(0, 56).replace(/^-+|-+$/g, '') || 'model';
  const used = new Set((state.config.models || []).map(({ id }) => id));
  let id = base;
  for (let suffix = 2; used.has(id); suffix += 1) id = `${base}-${suffix}`;
  dom.modelId.value = id;
  dom.modelForm.dataset.dirty = 'true';
  selectSettingsSection('models-block');
  dom.modelId.focus();
});
dom.newModel.addEventListener('click', () => {
  if (!state.config?.providers?.length) return;
  resetModelForm({ open: true });
});
dom.cancelProvider.addEventListener('click', () => resetProviderForm());
dom.cancelModel.addEventListener('click', () => resetModelForm());
dom.modelAddProvider.addEventListener('click', () => selectSettingsSection('providers-block'));
for (const form of [dom.providerForm, dom.modelForm]) {
  const markDirty = () => {
    form.dataset.dirty = 'true';
    const provider = form === dom.providerForm;
    setFormStatus(provider ? dom.providerStatus : dom.modelStatus, 'Unsaved changes', 'busy');
  };
  form.addEventListener('input', markDirty);
  form.addEventListener('change', markDirty);
}
dom.providerCredentialKind.addEventListener('change', updateProviderCredentialFields);
dom.providerId.addEventListener('input', () => {
  if (dom.providerForm.dataset.preset && dom.providerCredentialKind.value === 'stored') {
    dom.providerCredentialName.value = dom.providerId.value.trim();
  }
});
dom.deleteProvider.addEventListener('click', () => deleteProvider(dom.providerForm.dataset.original));
dom.deleteModel.addEventListener('click', async () => {
  const id = dom.modelForm.dataset.original;
  if (!id || !state.connected || state.configSaving || state.thinkingSaving) return;
  if (!globalThis.confirm(`Delete model ${id}? It will be removed from favourites and recent models. Existing conversations are kept.`)) return;
  state.configSaving = 'model';
  updateControls();
  setFormStatus(dom.modelStatus, `Deleting ${id}…`, 'busy');
  try {
    state.config = await api(`/config/models/${encodeURIComponent(id)}`, { method: 'DELETE' });
    populateModels();
    renderConfigEditors();
    resetModelForm({ force: true });
    setFormStatus(dom.modelStatus, `Deleted ${id}.`, 'ok');
    updateSessionDisplay();
  } catch (error) {
    setFormStatus(dom.modelStatus, error.message, 'error');
    if (error instanceof ApiError && error.status === 401) markUnauthorized();
  } finally {
    state.configSaving = false;
    updateControls();
  }
});

dom.thinkingForm.addEventListener('submit', async (event) => {
  event.preventDefault();
  if (!state.connected || state.thinkingSaving || state.configSaving) return;
  const effort = dom.taskThinking.value;
  state.thinkingSaving = true;
  updateControls();
  setFormStatus(dom.thinkingStatus, 'Saving thinking…', 'busy');
  try {
    const summary = await api('/config/thinking', {
      method: 'POST',
      body: { task_reasoning_effort: effort },
    });
    state.config = summary;
    updateConnectionDetail();
    populateModels();
    renderConfigEditors({ hydrateThinking: true });
    setFormStatus(dom.thinkingStatus, 'Saved task thinking. Changes apply to new Web sessions.', 'ok');
    updateSessionDisplay();
  } catch (error) {
    setFormStatus(dom.thinkingStatus, error.message, 'error');
    if (error instanceof ApiError && error.status === 401) markUnauthorized();
  } finally {
    state.thinkingSaving = false;
    updateControls();
  }
});

dom.providerForm.addEventListener('submit', async (event) => {
  event.preventDefault();
  if (!state.connected || state.configSaving || state.thinkingSaving) return;
  const id = dom.providerId.value.trim();
  if (!dom.providerForm.dataset.original && state.config?.providers?.some((provider) => provider.id === id)) {
    setFormStatus(dom.providerStatus, 'This provider ID already exists. Choose another ID or edit the existing provider.', 'error');
    dom.providerId.focus();
    return;
  }
  const displayName = dom.providerDisplay.value.trim();
  const defaultModel = dom.providerDefaultModel.value.trim();
  const credentialName = dom.providerCredentialName.value.trim();
  if (!id || !displayName || !defaultModel || !credentialName) {
    setFormStatus(dom.providerStatus, 'Provider ID, display name, default model, and credential name are required.', 'error');
    return;
  }
  let contextWindow;
  try {
    contextWindow = optionalCount(dom.providerContextWindow, 'Context window');
  } catch (error) {
    setFormStatus(dom.providerStatus, error.message, 'error');
    return;
  }
  const endpoint = dom.providerEndpoint.value.trim() || null;
  const credentialKind = dom.providerCredentialKind.value;
  const credential = { [credentialKind]: credentialName };
  const body = {
    id,
    display_name: displayName,
    adapter: dom.providerAdapter.value,
    protocol: dom.providerProtocol.value,
    endpoint,
    enabled: dom.providerEnabled.value === 'true',
    credential,
    default_model: defaultModel,
    context_window_tokens: contextWindow,
    task_reasoning_effort: dom.providerTaskThinking.value,
  };
  if (credentialKind === 'stored') {
    const preset = dom.providerForm.dataset.preset;
    const token = dom.providerApiToken.value || (preset === 'ollama'
      && endpoint === PROVIDER_PRESETS.get('ollama').endpoint && body.adapter === 'direct'
      && body.protocol === 'chat_completions' && credentialName === id
      && !state.config?.providers?.some((provider) => provider.credential?.stored === id) ? 'ollama' : '');
    if (preset && !token) {
      setFormStatus(dom.providerStatus, 'Enter an API key, or choose a server environment variable.', 'error');
      dom.providerApiToken.focus();
      return;
    }
    if (token) body.api_token = token;
  }
  dom.saveProvider.disabled = true;
  state.configSaving = 'provider';
  updateControls();
  setFormStatus(dom.providerStatus, 'Saving provider…', 'busy');
  try {
    const summary = await api('/config/providers', { method: 'POST', body });
    state.config = summary;
    updateConnectionDetail();
    populateModels();
    renderConfigEditors();
    editProvider(id, { force: true });
    setFormStatus(dom.providerStatus, `Saved ${displayName}. Changes apply to new sessions.`, 'ok');
    updateSessionDisplay();
    updateControls();
  } catch (error) {
    setFormStatus(dom.providerStatus, error.message, 'error');
    if (error instanceof ApiError && error.status === 401) markUnauthorized();
  } finally {
    state.configSaving = false;
    updateControls();
    dom.saveProvider.disabled = false;
  }
});

dom.modelForm.addEventListener('submit', async (event) => {
  event.preventDefault();
  if (!state.connected || state.configSaving || state.thinkingSaving) return;
  const id = dom.modelId.value.trim();
  const original = dom.modelForm.dataset.original;
  if (id !== original && state.config?.models?.some((model) => model.id === id)) {
    setFormStatus(dom.modelStatus, 'This model ID already exists. Choose another ID or edit the existing model.', 'error');
    dom.modelId.focus();
    return;
  }
  const provider = dom.modelProvider.value;
  const name = dom.modelName.value.trim();
  if (!id || !provider) {
    setFormStatus(dom.modelStatus, 'Model ID and provider are required.', 'error');
    return;
  }
  let contextWindow;
  let maxOutput;
  try {
    contextWindow = optionalCount(dom.modelContextWindow, 'Context window');
    maxOutput = optionalCount(dom.modelMaxOutput, 'Max output tokens');
  } catch (error) {
    setFormStatus(dom.modelStatus, error.message, 'error');
    return;
  }
  dom.saveModel.disabled = true;
  state.configSaving = 'model';
  updateControls();
  setFormStatus(dom.modelStatus, 'Saving model…', 'busy');
  try {
    const summary = await api(original ? `/config/models/${encodeURIComponent(original)}` : '/config/models', {
      method: 'POST',
      body: {
        id,
        provider,
        name,
        context_window_tokens: contextWindow,
        max_output_tokens: maxOutput,
        task_reasoning_effort: dom.modelTaskThinking.value,
      },
    });
    state.config = summary;
    updateConnectionDetail();
    populateModels();
    renderConfigEditors();
    editModel(id, { force: true });
    setFormStatus(dom.modelStatus, `Saved ${name || id}. Changes apply to new sessions.`, 'ok');
    updateSessionDisplay();
    updateControls();
  } catch (error) {
    setFormStatus(dom.modelStatus, error.message, 'error');
    if (error instanceof ApiError && error.status === 401) markUnauthorized();
  } finally {
    state.configSaving = false;
    updateControls();
    dom.saveModel.disabled = !state.config?.providers?.length;
  }
});

/* Composer palette */
const composerPalette = document.querySelector('#composer-palette');
const composerMenu = { generation: 0, timer: 0, token: null, directory: '', project: '', rows: [], selected: 0 };

const MAX_ATTACHMENT_BYTES = 24 * 1024;
const MAX_DRAFT_ATTACHMENTS = 4;
const MAX_DRAFT_IMAGE_BYTES = 10 * 1024 * 1024;
const MAX_DRAFT_IMAGES = 4;
const MAX_DRAFT_IMAGE_BATCH_BYTES = 20 * 1024 * 1024;
const COMPRESSED_IMAGE_EDGE = 2048;
let draftImageURLs = [];

function imageMime(file) {
  if (file.type === 'image/png' || file.type === 'image/jpeg') return file.type;
  if (/\.png$/i.test(file.name)) return 'image/png';
  if (/\.jpe?g$/i.test(file.name)) return 'image/jpeg';
  return '';
}

function setAttachmentStatus(message) {
  dom.attachmentStatus.textContent = message;
  dom.attachmentStatus.hidden = !message;
}

let attachmentTooltipOwner = null;

function hideAttachmentTooltip(owner = attachmentTooltipOwner) {
  if (attachmentTooltipOwner !== owner) return;
  attachmentTooltipOwner = null;
  dom.attachmentTooltip.hidden = true;
}

function attachmentFileSize(bytes) {
  if (bytes >= 1024 * 1024) return `${(bytes / (1024 * 1024)).toFixed(1)} MiB`;
  if (bytes >= 1024) return `${(bytes / 1024).toFixed(1)} KiB`;
  return `${bytes} B`;
}

function showAttachmentTooltip(owner, file, thumbnail, compress) {
  if (!dom.imageLightbox.hidden) return;
  const tooltip = dom.attachmentTooltip;
  const dimensions = thumbnail?.naturalWidth ? `${thumbnail.naturalWidth} × ${thumbnail.naturalHeight} px` : '';
  const metadata = [dimensions, attachmentFileSize(file.size), compress && 'JPEG on send'].filter(Boolean);
  tooltip.replaceChildren(node('strong', '', file.name), node('span', '', metadata.join(' · ')));
  tooltip.hidden = false;
  attachmentTooltipOwner = owner;
  const anchor = owner.getBoundingClientRect();
  const margin = 8;
  const left = Math.max(margin, Math.min(anchor.left, window.innerWidth - tooltip.offsetWidth - margin));
  const above = anchor.top - tooltip.offsetHeight - margin;
  tooltip.style.left = `${left}px`;
  tooltip.style.top = `${above >= margin ? above : Math.min(anchor.bottom + margin, window.innerHeight - tooltip.offsetHeight - margin)}px`;
}

function attachmentRemoveIcon() {
  const namespace = 'http://www.w3.org/2000/svg';
  const icon = document.createElementNS(namespace, 'svg');
  icon.setAttribute('viewBox', '0 0 20 20');
  const cross = document.createElementNS(namespace, 'path');
  cross.setAttribute('d', 'M7 7l6 6m0-6-6 6');
  cross.setAttribute('fill', 'none');
  cross.setAttribute('stroke', 'currentColor');
  cross.setAttribute('stroke-width', '1.5');
  cross.setAttribute('stroke-linecap', 'round');
  icon.append(cross);
  return icon;
}

function renderDraftAttachments() {
  const files = state.attachmentDraft || [];
  hideAttachmentTooltip();
  dom.attachmentDraft.replaceChildren();
  for (const url of draftImageURLs) URL.revokeObjectURL(url);
  draftImageURLs = [];
  dom.attachmentDraft.hidden = !files.length;
  for (const [index, file] of files.entries()) {
    const isImage = Boolean(imageMime(file));
    const chip = node('span', isImage ? 'attachment-tile' : 'attachment-chip');
    const compress = isImage && file.size > MAX_DRAFT_IMAGE_BYTES;
    let thumbnail;
    if (isImage) {
      const preview = node('button', 'attachment-preview');
      preview.type = 'button';
      preview.setAttribute('aria-label', `Enlarge ${file.name}`);
      preview.setAttribute('aria-describedby', 'attachment-tooltip');
      thumbnail = node('img', 'attachment-thumbnail');
      thumbnail.alt = file.name;
      thumbnail.src = URL.createObjectURL(file);
      draftImageURLs.push(thumbnail.src);
      thumbnail.addEventListener('load', () => {
        if (attachmentTooltipOwner === chip) showAttachmentTooltip(chip, file, thumbnail, compress);
      });
      preview.append(thumbnail);
      preview.addEventListener('click', () => {
        hideAttachmentTooltip(chip);
        enlargeImage(thumbnail, preview);
      });
      chip.append(preview);
      if (compress) {
        const badge = node('small', 'attachment-image-badge', 'JPEG');
        badge.setAttribute('aria-label', 'JPEG on send');
        chip.append(badge);
      }
    } else {
      chip.append(node('span', '', file.name), node('small', '', attachmentFileSize(file.size)));
    }
    const showTooltip = () => showAttachmentTooltip(chip, file, thumbnail, compress);
    chip.addEventListener('pointerenter', event => { if (event.pointerType !== 'touch') showTooltip(); });
    chip.addEventListener('pointerleave', () => hideAttachmentTooltip(chip));
    chip.addEventListener('focusin', showTooltip);
    chip.addEventListener('focusout', event => {
      if (!chip.contains(event.relatedTarget)) hideAttachmentTooltip(chip);
    });
    const remove = node('button', 'attachment-remove');
    const icon = isImage ? attachmentRemoveIcon() : node('span', '', '×');
    icon.setAttribute('aria-hidden', 'true');
    remove.append(icon);
    remove.type = 'button';
    remove.setAttribute('aria-label', `Remove ${file.name}`);
    remove.addEventListener('click', () => {
      if (state.submitting || state.inFlightUnknown) return;
      state.attachmentDraft = files.filter((_, i) => i !== index);
      state.attachmentDraftId = null;
      setAttachmentStatus('');
      renderDraftAttachments();
      updateControls();
      dom.message.focus();
    });
    chip.append(remove);
    dom.attachmentDraft.append(chip);
  }
}

function clearDraftAttachments() {
  state.attachmentDraft = [];
  state.attachmentDraftId = null;
  setAttachmentStatus('');
  renderDraftAttachments();
}

function addDraftAttachments(files) {
  if (dom.attachFile.disabled) {
    setAttachmentStatus('Select a configured model before attaching files.');
    return;
  }
  const next = [...(state.attachmentDraft || [])];
  const textFiles = next.filter((file) => !imageMime(file));
  let bytes = textFiles.reduce((size, file) => size + file.size, 0);
  let textCount = textFiles.length;
  let imageCount = next.length - textCount;
  let message = '';
  for (const file of files) {
    if (imageMime(file)) {
      if (imageCount >= MAX_DRAFT_IMAGES || !file.size) message = 'Attach up to four non-empty PNG or JPEG images.';
      else { imageCount += 1; next.push(file); }
      continue;
    }
    if (file.type.startsWith('image/') || /\.(png|jpe?g|gif|webp|avif|svg|heic)$/i.test(file.name)) {
      message = 'Only PNG and JPEG images are supported.';
      continue;
    }
    if (!file.size || textCount >= MAX_DRAFT_ATTACHMENTS || bytes + file.size > MAX_ATTACHMENT_BYTES) {
      message = 'Attach up to four non-empty text files, 24 KiB total.';
      continue;
    }
    bytes += file.size;
    textCount += 1;
    next.push(file);
  }
  if (next.length !== (state.attachmentDraft?.length || 0)) {
    state.attachmentDraft = next;
    state.attachmentDraftId = null;
  }
  setAttachmentStatus(message);
  renderDraftAttachments();
  updateControls();
}

function pastedFiles(clipboard) {
  const files = [...(clipboard?.files || [])];
  if (files.length) return files;
  return [...(clipboard?.items || [])].filter((item) => item.kind === 'file')
    .map((item) => item.getAsFile()).filter(Boolean);
}

async function readDraftAttachments(files) {
  const decoder = new TextDecoder('utf-8', { fatal: true });
  const attached = [];
  for (const file of files) {
    let text;
    try {
      text = decoder.decode(await file.arrayBuffer());
    } catch {
      throw new ApiError(400, `${file.name} could not be read as UTF-8 text.`);
    }
    if (!text || /[\x00-\x08\x0b\x0c\x0e-\x1f\x7f-\x9f]/.test(text)) {
      throw new ApiError(400, `${file.name} is not a supported plain-text file.`);
    }
    attached.push({ name: file.name, text });
  }
  return attached;
}

function fitImage(width, height, edge) {
  const scale = Math.min(1, edge / Math.max(width, height));
  return [Math.max(1, Math.round(width * scale)), Math.max(1, Math.round(height * scale))];
}

async function compressDraftImage(file) {
  const image = new Image();
  const url = URL.createObjectURL(file);
  const canvas = document.createElement('canvas');
  try {
    image.src = url;
    await image.decode();
    if (!image.naturalWidth || !image.naturalHeight) throw new Error('Empty image');
    const context = canvas.getContext('2d', { alpha: false });
    for (const [edge, quality] of [[COMPRESSED_IMAGE_EDGE, 0.85], [1536, 0.75], [1024, 0.65]]) {
      const [width, height] = fitImage(image.naturalWidth, image.naturalHeight, edge);
      canvas.width = width;
      canvas.height = height;
      context.fillStyle = '#fff';
      context.fillRect(0, 0, width, height);
      context.drawImage(image, 0, 0, width, height);
      const blob = await new Promise(resolve => canvas.toBlob(resolve, 'image/jpeg', quality));
      if (blob?.type === 'image/jpeg' && blob.size && blob.size <= MAX_DRAFT_IMAGE_BYTES) return blob;
    }
  } catch {
    // Leave the original file in the draft if the browser cannot decode it.
  } finally {
    canvas.width = canvas.height = 0;
    URL.revokeObjectURL(url);
  }
  throw new ApiError(400, 'Could not compress this image to JPEG. Try a different image.');
}

async function readDraftImage(file) {
  const compressed = file.size > MAX_DRAFT_IMAGE_BYTES;
  const data = compressed ? await compressDraftImage(file) : file;
  return new Promise((resolve, reject) => {
    const reader = new FileReader();
    reader.onload = () => {
      const base64 = typeof reader.result === 'string' && reader.result.split(',')[1];
      if (!base64) { reject(new ApiError(400, 'The image could not be read.')); return; }
      resolve({ mime: compressed ? 'image/jpeg' : imageMime(file), base64 });
    };
    reader.onerror = () => reject(new ApiError(400, 'The image could not be read.'));
    reader.readAsDataURL(data);
  });
}

async function readDraftImages(files) {
  const images = [];
  let bytes = 0;
  try {
    for (const file of files) {
      if (file.size > MAX_DRAFT_IMAGE_BYTES) setAttachmentStatus(`Compressing ${file.name} to JPEG…`);
      const image = await readDraftImage(file);
      const padding = image.base64.endsWith('==') ? 2 : image.base64.endsWith('=') ? 1 : 0;
      bytes += image.base64.length / 4 * 3 - padding;
      if (bytes > MAX_DRAFT_IMAGE_BATCH_BYTES) {
        throw new ApiError(400, 'Images must total no more than 20 MiB after compression. Remove an image and try again.');
      }
      images.push(image);
    }
    return images;
  } finally {
    setAttachmentStatus('');
  }
}

function composerToken(text, start, end) {
  if (start !== end) return null;
  const prefix = text.slice(0, start);
  const command = /^\s*\/([\w-]*)$/.exec(prefix);
  if (command && !text.slice(end).trim()) {
    return { kind: '/', start: prefix.lastIndexOf('/'), end, query: command[1] };
  }
  const reference = /(?:^|\s)@([^\s@]*)$/.exec(prefix);
  if (!reference || (text[end] && !/\s/.test(text[end]))) return null;
  const path = reference[1];
  const slash = path.lastIndexOf('/');
  return { kind: '@', start: start - path.length - 1, end,
    directory: slash < 0 ? '' : path.slice(0, slash), query: path.slice(slash + 1) };
}

function closeComposerMenu() {
  composerMenu.generation += 1;
  clearTimeout(composerMenu.timer);
  Object.assign(composerMenu, { token: null, directory: '', project: '', rows: [], selected: 0 });
  composerPalette.hidden = true;
  dom.message.removeAttribute('aria-activedescendant');
}

function selectComposerOption(index) {
  const count = composerMenu.rows.length;
  if (!count) return;
  composerMenu.selected = (index + count) % count;
  for (const [i, option] of [...composerPalette.querySelectorAll('[role="option"]')].entries()) {
    option.setAttribute('aria-selected', String(i === composerMenu.selected));
    if (i === composerMenu.selected) {
      dom.message.setAttribute('aria-activedescendant', option.id);
      option.scrollIntoView({ block: 'nearest' });
    }
  }
}

function showComposerOptions(label, rows, empty) {
  composerMenu.rows = rows;
  composerPalette.replaceChildren();
  let group = rows[0]?.group ? '' : label;
  if (group) composerPalette.append(node('div', 'composer-palette-heading', group));
  for (const [i, row] of rows.entries()) {
    if (row.group && group !== row.group) {
      group = row.group;
      composerPalette.append(node('div', 'composer-palette-heading', group));
    }
    const option = node('div', 'composer-palette-option');
    option.id = `composer-option-${i}`;
    option.setAttribute('role', 'option');
    option.append(node('span', '', row.label));
    if (row.hint) option.append(node('span', 'composer-palette-hint', row.hint));
    option.addEventListener('click', () => acceptComposerOption(i));
    composerPalette.append(option);
  }
  composerPalette.hidden = false;
  dom.message.removeAttribute('aria-activedescendant');
  if (rows.length) selectComposerOption(0);
  else composerPalette.append(node('div', 'composer-palette-heading', empty));
}

let skillRequest = null;
let previewedSkill = null;

function selectDraftSkill(skill) {
  state.skillDraft = skill;
  dom.skillDraft.hidden = !skill;
  dom.skillDraftName.textContent = skill ? `Skill: ${skill.name}` : '';
  setAttachmentStatus('');
  updateControls();
}

dom.removeSkill.addEventListener('click', () => {
  if (!state.submitting && !state.inFlightUnknown) selectDraftSkill(null);
});

dom.useSkill.addEventListener('click', () => {
  if (!previewedSkill || state.submitting || state.inFlightUnknown) return;
  selectDraftSkill(previewedSkill);
  dom.skillsDialog.close();
});

function cancelSkillRequest() {
  skillRequest?.abort();
  skillRequest = null;
}

async function openSkills() {
  cancelSkillRequest();
  const request = new AbortController();
  skillRequest = request;
  dom.skillsList.replaceChildren();
  dom.skillPreview.hidden = true;
  dom.skillsStatus.textContent = 'Looking up local skills…';
  if (!dom.skillsDialog.open) dom.skillsDialog.showModal();
  try {
    const result = await api('/skills', { signal: request.signal });
    if (skillRequest !== request || !dom.skillsDialog.open) return;
    const { items } = result;
    dom.skillsStatus.textContent = items.length ? '' : 'No local user skills found.';
    for (const item of items) {
      const row = node('li', '');
      const button = node('button', '', item.name);
      button.type = 'button';
      button.addEventListener('click', () => void previewSkill(item));
      row.append(button, node('span', 'muted', item.description));
      dom.skillsList.append(row);
    }
  } catch (error) {
    if (skillRequest === request) dom.skillsStatus.textContent = `Could not list skills: ${error.message}`;
  }
}

async function previewSkill(item) {
  cancelSkillRequest();
  const request = new AbortController();
  skillRequest = request;
  dom.skillPreview.hidden = true;
  dom.skillsStatus.textContent = 'Reading skill…';
  try {
    const result = await api('/skills/preview', { method: 'POST', body: { id: item.id }, signal: request.signal });
    if (skillRequest !== request || !dom.skillsDialog.open) return;
    dom.skillPreviewTitle.textContent = item.name;
    dom.skillPreviewText.textContent = result.text;
    previewedSkill = item;
    dom.skillPreview.hidden = false;
    dom.skillsStatus.textContent = 'Skill preview loaded.';
    dom.skillPreview.scrollIntoView({ block: 'nearest' });
  } catch (error) {
    if (skillRequest === request) dom.skillsStatus.textContent = `Could not preview skill: ${error.message}`;
  }
}

dom.skillsDialog.addEventListener('close', () => {
  cancelSkillRequest();
  previewedSkill = null;
  dom.skillPreviewText.textContent = '';
});

function refreshComposerMenu({ immediate = false } = {}) {
  const field = dom.message;
  const token = composerToken(field.value, field.selectionStart, field.selectionEnd);
  if (!token || field.disabled) {
    closeComposerMenu();
    return;
  }
  clearTimeout(composerMenu.timer);
  const generation = ++composerMenu.generation;
  const previous = composerMenu.token;
  composerMenu.token = token;
  if (token.kind === '/') {
    composerMenu.directory = '';
    const commands = [
      ['attach', 'File', 'Attach a text file or supported image', () => dom.attachFile.click(), !dom.attachFile.disabled],
      ['new', 'New session', 'Start a new conversation', () => dom.newSession.click(), !dom.newSession.disabled],
      ['model', 'Model', 'Choose a model for the next task', () => dom.modelTrigger.click(), !dom.modelTrigger.disabled],
      ['settings', 'Settings', 'Open nxa settings', () => dom.openSettings.click(), true],
      ['skills', 'Skills', 'Browse and preview local skills', openSkills, true],
      ['btw', 'Side question', 'Ask separately without changing this conversation', null, true],
    ];
    const rows = commands.filter(([name, label, , , enabled]) => enabled &&
      `${name} ${label}`.toLowerCase().includes(token.query.toLowerCase()))
      .map(([name, label, hint, action]) => ({
        label: `/${name} · ${label}`, hint, action, name, group: name === 'attach' ? 'Add' : 'Commands',
      }));
    showComposerOptions('Commands', rows, 'No matching commands');
    return;
  }
  const project = state.session ? state.sessionProjectId : state.projectSelection?.id;
  if (composerMenu.project !== project || previous?.start !== token.start || previous?.kind !== '@') {
    composerMenu.directory = '';
  }
  composerMenu.project = project;
  const directory = token.directory || composerMenu.directory;
  const label = directory ? `Files & folders · ${directory}/` : 'Files & folders';
  if (!state.projects?.enabled || !project) {
    showComposerOptions(label, [], 'Choose a local project to browse its files.');
    return;
  }
  const up = directory ? [{ label: '../', hint: 'Parent folder', directory: true,
    path: directory.split('/').slice(0, -1).join('/') }] : [];
  const load = async () => {
    try {
      const result = await api(`/projects/${encodeURIComponent(project)}/files`, {
        method: 'POST', body: { directory, query: token.query },
      });
      if (generation !== composerMenu.generation) return;
      const currentProject = state.session ? state.sessionProjectId : state.projectSelection?.id;
      if (currentProject !== project) { closeComposerMenu(); return; }
      const entries = result.items.map(({ name, directory: folder }) => ({
        label: folder ? `${name}/` : name,
        hint: folder ? 'Browse folder · Tab ›' : '',
        directory: folder,
        path: directory ? `${directory}/${name}` : name,
      }));
      showComposerOptions(label, [...entries, ...up], 'No matching files or folders');
    } catch {
      if (generation === composerMenu.generation) showComposerOptions(label, up, 'Could not browse this directory.');
    }
  };
  showComposerOptions(label, up, 'Looking up files…');
  if (immediate) void load();
  else composerMenu.timer = setTimeout(load, 100);
}

function acceptComposerOption(index) {
  const token = composerMenu.token;
  const row = composerMenu.rows[index];
  if (!token || !row) return;
  const field = dom.message;
  if (field.selectionStart !== token.end || field.selectionEnd !== token.end) {
    closeComposerMenu();
    return;
  }
  if (token.kind === '@' && row.directory) {
    composerMenu.directory = row.path;
    field.setRangeText('@', token.start, token.end, 'end');
    refreshComposerMenu({ immediate: true });
    return;
  }
  const reference = token.kind === '@'
    ? `@${/[\s"\\@]/.test(row.path) ? JSON.stringify(row.path) : row.path} `
    : row.action ? '' : `/${row.name} `;
  field.setRangeText(reference, token.start, token.end, 'end');
  closeComposerMenu();
  updateControls();
  row.action?.();
}

composerPalette.addEventListener('mousedown', (event) => {
  if (event.target.closest('[role="option"]')) event.preventDefault();
});
dom.attachFile.addEventListener('click', () => dom.attachmentPicker.click());
dom.attachmentPicker.addEventListener('change', () => {
  addDraftAttachments(dom.attachmentPicker.files);
  dom.attachmentPicker.value = '';
});
dom.message.addEventListener('paste', (event) => {
  const files = pastedFiles(event.clipboardData);
  if (!files.length) return;
  event.preventDefault();
  addDraftAttachments(files);
});
let leaveComposerOnTab = false;
dom.message.addEventListener('blur', () => {
  leaveComposerOnTab = false;
  closeComposerMenu();
});
dom.message.addEventListener('click', () => {
  leaveComposerOnTab = false;
  refreshComposerMenu();
});
dom.message.addEventListener('compositionstart', () => {
  leaveComposerOnTab = false;
  closeComposerMenu();
});
dom.message.addEventListener('compositionend', () => refreshComposerMenu());
dom.message.addEventListener('input', (event) => {
  updateControls();
  if (!event.isComposing) refreshComposerMenu();
});
function handleComposerKeydown(event) {
  const leaveOnTab = leaveComposerOnTab;
  leaveComposerOnTab = false;
  if (event.defaultPrevented || event.isComposing || event.keyCode === 229) return;
  const plainKey = !event.shiftKey && !event.altKey && !event.ctrlKey && !event.metaKey;
  // Escape keeps normal forward navigation accessible when Tab is a shortcut.
  if (plainKey && event.key === 'Escape' && canChooseToolsMode()) leaveComposerOnTab = true;
  if (plainKey && event.key === 'Tab' && leaveOnTab) return;

  if (!composerPalette.hidden) {
    const row = composerMenu.rows[composerMenu.selected];
    if (['ArrowLeft', 'ArrowRight', 'Home', 'End'].includes(event.key)) closeComposerMenu();
    if (event.key === 'ArrowDown' || event.key === 'ArrowUp') {
      event.preventDefault();
      selectComposerOption(composerMenu.selected + (event.key === 'ArrowDown' ? 1 : -1));
      return;
    }
    if (event.key === 'Escape' || (event.key === 'Enter' && !event.shiftKey)
      || (event.key === 'Tab' && plainKey && row?.directory)) {
      event.preventDefault();
      if (event.key === 'Escape') closeComposerMenu();
      else if (event.key !== 'Tab' || !event.repeat) acceptComposerOption(composerMenu.selected);
      return;
    }
    if (event.key === 'Backspace' && composerMenu.directory && !composerMenu.token.query) {
      event.preventDefault();
      composerMenu.directory = composerMenu.directory.split('/').slice(0, -1).join('/');
      refreshComposerMenu({ immediate: true });
      return;
    }
  }
  if (event.key === 'Tab' && plainKey && canChooseToolsMode()) {
    event.preventDefault();
    if (!event.repeat) chooseToolsMode(!state.readOnlyNextTask);
    return;
  }
  if (event.key !== 'Enter' || event.shiftKey) return;
  event.preventDefault();
  dom.composer.requestSubmit();
}
dom.message.addEventListener('keydown', handleComposerKeydown);
dom.composer.addEventListener('submit', (event) => {
  event.preventDefault();
  void sendMessage();
});
dom.steerRun.addEventListener('click', () => void sendMessage({ steer: true }));

dom.cancel.addEventListener('click', () => void cancelRun());
dom.newSession.addEventListener('click', () => startNewSession());
dom.newSessionMobile.addEventListener('click', () => startNewSession());

dom.main.addEventListener('scroll', () => {
  state.pinned = nearBottom();
  updateJumpLatest();
  maybeLoadEarlierSavedHistory(dom.main.scrollTop);
});
dom.main.addEventListener('wheel', (event) => {
  if (event.deltaY < 0 && dom.main.scrollTop <= 0) maybeLoadEarlierSavedHistory(0, true);
}, { passive: true });

dom.jumpLatest.addEventListener('click', () => {
  state.pinned = true;
  scrollToBottomSoon();
  updateJumpLatest();
  dom.message.focus();
});

window.addEventListener('beforeunload', (event) => {
  if (dom.providerForm.dataset.dirty !== 'true' && dom.modelForm.dataset.dirty !== 'true' && !state.configSaving) return;
  event.preventDefault();
  event.returnValue = '';
});

window.addEventListener('pagehide', () => {
  flushText();
  stopConnectionWatch();
  stopAllSessionStreams();
});

window.addEventListener('pageshow', (event) => {
  if (!event.persisted) return;
  if (state.connected) {
    startConnectionWatch();
    void checkServerHealth();
    if (state.active) void resumeIfNeeded();
  }
  resumeInboxFollowers();
});

document.addEventListener('visibilitychange', () => {
  resumeInboxFollowers();
  if (document.hidden) {
    if (state.healthTimer) {
      clearTimeout(state.healthTimer);
      state.healthTimer = 0;
    }
    return;
  }
  if (state.healthWatching) void checkServerHealth();
});

window.addEventListener('focus', () => {
  if (state.healthWatching && !document.hidden && !state.healthChecking) void checkServerHealth();
});

window.addEventListener('beforeunload', (event) => {
  if (!anyRunningSession() && !state.inFlightUnknown) return;
  event.preventDefault();
  event.returnValue = '';
});

async function cancelRun() {
  if (!state.session || !state.run || !state.active || state.cancelInFlight || state.cancelRequested) return;
  const session = state.session;
  const run = state.run;
  state.cancelling = true;
  state.cancelInFlight = true;
  setRunStatus('Cancelling…', 'busy');
  updateSessionDisplay();
  updateControls();
  try {
    const reply = await api(
      `/sessions/${encodeURIComponent(session)}/runs/${encodeURIComponent(run)}/cancel`,
      { method: 'POST', body: {} },
    );
    if (state.session === session && state.run === run && !state.runTerminal) {
      state.cancelRequested = true;
      setRunStatus(reply?.reply === 'accepted' ? 'Cancellation requested' : 'Run is no longer active', 'busy');
    }
  } catch (error) {
    if (state.session !== session || state.run !== run || state.runTerminal) return;
    if (error instanceof ApiError) {
      setRunStatus(error.status === 409 ? 'Run already finished' : 'Cancel was not accepted', 'error');
      addNotice('warning', `Cancel request was not accepted: ${error.message}`, null);
      if (error.status === 401) markUnauthorized();
      if (error.status === 404 || error.status === 409) await reconcileAfterLoss(error);
    } else {
      state.cancelRequested = true;
      setRunStatus('Cancel outcome unknown', 'error');
      addNotice(
        'error',
        'The cancellation outcome is unknown. The run may still be active; reconnect to observe it. Do not assume cancellation succeeded.',
        'cancel-unknown',
      );
    }
  } finally {
    state.cancelInFlight = false;
    state.cancelling = false;
    updateSessionDisplay();
    updateControls();
  }
}

/* Initial state */

installWindowsWindowControls(new URLSearchParams(location.search), globalThis.chrome?.webview,
  document.querySelector('#windows-window-controls'), document.documentElement);
state.embedded = desktopMode === 'app';
state.desktopLogin = state.embedded || desktopMode === '1';
document.querySelector('#desktop-sign-in').hidden = !state.embedded;
state.collapsedProjects = readCollapsedProjects();
updateSessionDisplay();
updateControls();
updateJumpLatest();
setConnectionStatus('Connecting…', 'busy');
setRunStatus('Connecting…', 'busy');
async function redeemDesktopLoginCode() {
  const fragment = new URLSearchParams(location.hash.slice(1));
  const code = fragment.get('nxa-login');
  if (code === null) return '';
  const query = new URLSearchParams(location.search);
  query.delete('launch');
  const search = query.toString();
  history.replaceState(null, '', `${location.pathname}${search ? `?${search}` : ''}`);
  if (!TOKEN_PATTERN.test(code)) return '';
  const controller = new AbortController();
  const timeout = setTimeout(() => controller.abort(), 10_000);
  try {
    const reply = await api('/desktop-login', {
      method: 'POST',
      credential: '',
      body: { code },
      signal: controller.signal,
    });
    return typeof reply?.token === 'string' && TOKEN_PATTERN.test(reply.token)
      ? reply.token
      : '';
  } catch {
    return '';
  } finally {
    clearTimeout(timeout);
  }
}

async function signInFromLocation(exchange) {
  if (!exchange) {
    await connect(readSavedCredential());
    return;
  }
  const credential = await exchange;
  if (credential) {
    await connect(credential);
  } else if (!state.connected) {
    setConnectionStatus('Sign-in failed', 'error');
    setRunStatus('Sign-in failed', 'error');
    dom.connectionDetail.textContent = state.embedded
      ? 'The sign-in link expired or could not be used. Sign in with nxa to try again.'
      : 'The sign-in link expired or could not be used. Try Open in Default Browser from the nxa menu.';
    updateControls();
  }
}

const desktopLoginExchange = new URLSearchParams(location.hash.slice(1)).has('nxa-login')
  ? redeemDesktopLoginCode()
  : null;
void signInFromLocation(desktopLoginExchange);
