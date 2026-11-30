import { basename, extname, isAbsolute } from 'node:path';
import { insist, object, text } from '../lib/common.mjs';

// A profile names a server family. Its document language IDs need not match the
// profile (e.g. one TypeScript server handles both JavaScript and TypeScript).
const definitions = {
  rust: { rust: '.rs' },
  typescript: { typescript: '.ts .mts .cts', typescriptreact: '.tsx', javascript: '.js .mjs .cjs', javascriptreact: '.jsx' },
  python: { python: '.py .pyi .pyw' },
  go: { go: '.go' },
  clang: { c: '.c .h', cpp: '.C .cc .cpp .cxx .c++ .hh .hpp .hxx .h++', 'objective-c': '.m', 'objective-cpp': '.mm' },
  java: { java: '.java' },
  csharp: { csharp: '.cs .csx' },
  kotlin: { kotlin: '.kt .kts' },
  ruby: { ruby: '.rb .rake .gemspec .ru Gemfile Rakefile' },
  php: { php: '.php .phtml' },
  swift: { swift: '.swift' },
  lua: { lua: '.lua' },
  bash: { shellscript: '.sh .bash .zsh .ksh .bashrc .zshrc' },
  dart: { dart: '.dart' },
  zig: { zig: '.zig .zon' },
  elixir: { elixir: '.ex .exs', heex: '.heex' },
  haskell: { haskell: '.hs .lhs' },
  ocaml: { ocaml: '.ml .mli' },
  vue: { vue: '.vue' },
  svelte: { svelte: '.svelte' },
  astro: { astro: '.astro' },
  html: { html: '.html .htm' },
  css: { css: '.css', scss: '.scss', less: '.less' },
  json: { json: '.json', jsonc: '.jsonc' },
  yaml: { yaml: '.yaml .yml' },
  terraform: { terraform: '.tf', 'terraform-vars': '.tfvars' },
  docker: { dockerfile: 'Dockerfile Containerfile .dockerfile' },
};

const profiles = new Map(Object.entries(definitions).map(([id, languages]) =>
  [id, new Map(Object.entries(languages).flatMap(([language, names]) =>
    names.split(' ').map(name => [name, language])))]));

export function configuredProfiles(servers) {
  insist(object(servers) && Object.keys(servers).length > 0, 'Configure at least one LSP server.');
  const configured = new Map();
  for (const [id, command] of Object.entries(servers)) {
    insist(profiles.has(id), `Unknown LSP profile: ${id}.`);
    insist(Array.isArray(command) && command.length > 0 && typeof command[0] === 'string' && isAbsolute(command[0]) &&
      command.every(arg => typeof arg === 'string' && arg.length > 0 && !/[\p{Cc}\p{Cf}\p{Zl}\p{Zp}]/u.test(arg)),
    `Use a fixed argv starting with an absolute executable for ${id}.`);
    configured.set(id, { id, command });
  }
  return configured;
}

export function decodeProfiles(args) {
  // The original Rust manifest used just the executable path.
  if (args.length === 1 && isAbsolute(args[0])) return configuredProfiles({ rust: args });
  const servers = Object.create(null);
  for (const arg of args) {
    const entries = JSON.parse(arg);
    insist(Array.isArray(entries) && entries.length > 0, 'Expected fixed LSP profiles.');
    for (const entry of entries) {
      insist(Array.isArray(entry) && typeof entry[0] === 'string' && !Object.hasOwn(servers, entry[0]),
        'Invalid or duplicate fixed LSP profile.');
      const [id, ...command] = entry;
      servers[id] = command;
    }
  }
  return configuredProfiles(servers);
}

export function encodeProfiles(configured) {
  const args = [];
  let group = [];
  for (const { id, command } of configured.values()) {
    const entry = [id, ...command];
    insist(Buffer.byteLength(JSON.stringify([entry])) <= 256,
      `The LSP command for ${id} exceeds the 256-byte launcher argument limit; use a trusted wrapper.`);
    if (Buffer.byteLength(JSON.stringify([...group, entry])) > 256) {
      args.push(JSON.stringify(group));
      group = [];
    }
    group.push(entry);
  }
  if (group.length) args.push(JSON.stringify(group));
  return args;
}

function language(profile, path) {
  const extensions = profiles.get(profile.id);
  const name = basename(path);
  const suffix = extname(name);
  return extensions.get(name) ?? extensions.get(suffix) ??
    (suffix && extensions.get(suffix.toLowerCase()));
}

export function profileForDocument(configured, path) {
  text(path, 2048);
  for (const profile of configured.values()) {
    const languageId = language(profile, path);
    if (languageId) return { profile, languageId };
  }
  throw new Error('No configured language server handles this file type.');
}

export function profileForWorkspace(configured, id) {
  if (id === undefined && configured.size === 1) return configured.values().next().value;
  const profile = configured.get(id);
  insist(profile, `Set language to a configured profile: ${[...configured.keys()].join(', ')}.`);
  return profile;
}
