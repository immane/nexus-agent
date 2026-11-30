import { spawn } from 'node:child_process';
import { constants } from 'node:fs';
import { access, mkdir, realpath, stat, writeFile } from 'node:fs/promises';
import { delimiter, isAbsolute, join } from 'node:path';
import { createInterface } from 'node:readline/promises';
import { parseArgs } from 'node:util';
import { insist } from '../lib/common.mjs';
import { configuredProfiles, encodeProfiles } from './profiles.mjs';

const commands = new Map(Object.entries({
  rust: [['rust-analyzer']],
  typescript: [['typescript-language-server', '--stdio']],
  python: [['pyright-langserver', '--stdio'], ['basedpyright-langserver', '--stdio']],
  go: [['gopls']],
  clang: [['clangd']],
  java: [['jdtls']],
  csharp: [['csharp-ls']],
  kotlin: [['kotlin-language-server']],
  ruby: [['ruby-lsp']],
  php: [['intelephense', '--stdio']],
  swift: [['sourcekit-lsp']],
  lua: [['lua-language-server']],
  bash: [['bash-language-server', 'start']],
  dart: [['dart', 'language-server', '--protocol=lsp']],
  zig: [['zls']],
  elixir: [['elixir-ls']],
  haskell: [['haskell-language-server-wrapper', '--lsp']],
  ocaml: [['ocamllsp']],
  vue: [['vue-language-server', '--stdio']],
  svelte: [['svelteserver', '--stdio']],
  astro: [['astro-ls', '--stdio']],
  html: [['vscode-html-language-server', '--stdio']],
  css: [['vscode-css-language-server', '--stdio']],
  json: [['vscode-json-language-server', '--stdio']],
  yaml: [['yaml-language-server', '--stdio']],
  terraform: [['terraform-ls', 'serve']],
  docker: [['docker-langserver', '--stdio']],
}));

// Opt-in, reviewed package names and exact direct versions. No project config
// or model input can supply npm packages or installation commands.
const recipes = new Map([
  ['typescript', ['typescript-language-server@6.1.0', 'typescript@5.9.3']],
  ['python', ['pyright@1.1.414']],
  ['bash', ['bash-language-server@5.8.1']],
  ['yaml', ['yaml-language-server@2.0.0']],
]);
const marker = '.nexus-lsp-installed';
const usage = `Usage: node plugins/lsp/setup.mjs [--profile ID ...] [--prefix ABSOLUTE_DIR] [--install [--yes]]
Detect installed servers and write a setup JSON to stdout without starting them.
Without --profile, detect all profiles. Installation requires explicit profiles and a prefix.
Profiles: ${[...commands.keys()].join(', ')}
Install recipes: ${[...recipes.keys()].join(', ')}`;

async function isExecutable(path) {
  try {
    await access(path, constants.X_OK);
    return (await stat(path)).isFile();
  } catch {
    return false;
  }
}

async function findOnPath(bin) {
  for (const dir of (process.env.PATH ?? '').split(delimiter).filter(isAbsolute)) {
    const path = join(dir, bin);
    if (await isExecutable(path)) return path;
  }
}

async function managedCommand(id, prefix) {
  if (!prefix || !recipes.has(id)) return;
  const dir = join(prefix, id);
  const [bin, ...args] = commands.get(id)[0];
  const link = join(dir, 'node_modules', '.bin', bin);
  try {
    if (!(await stat(join(dir, marker))).isFile() || !await isExecutable(link)) return;
    // Use our explicit Node instead of relying on the package's env shebang
    // finding a Node executable inside the Nexus sandbox.
    return [await realpath(process.execPath), await realpath(link), ...args];
  } catch (error) {
    if (error.code !== 'ENOENT') throw error;
  }
}

async function detect(id, prefix) {
  for (const [bin, ...args] of commands.get(id)) {
    const path = await findOnPath(bin);
    if (path) return [path, ...args];
  }
  return managedCommand(id, prefix);
}

function installPackages(npm, dest, packages) {
  return new Promise((resolve, reject) => {
    const child = spawn(npm, ['install', '--global=false', '--prefix', dest, '--ignore-scripts', '--no-audit',
      '--no-fund', '--save-exact', '--bin-links', '--', ...packages],
    { cwd: dest, stdio: ['ignore', process.stderr, process.stderr] });
    child.once('error', reject);
    child.once('close', (code, signal) => {
      if (code === 0) resolve();
      else reject(new Error(`npm install failed (${signal ?? code}). Inspect ${JSON.stringify(dest)} before retrying.`));
    });
  });
}

async function confirm(yes) {
  if (yes) return true;
  insist(process.stdin.isTTY && process.stderr.isTTY, 'No interactive terminal. Use --yes to confirm the install.');
  const terminal = createInterface({ input: process.stdin, output: process.stderr });
  try {
    return /^y(?:es)?$/i.test((await terminal.question('Install these packages with npm? [y/N] ')).trim());
  } finally {
    terminal.close();
  }
}

async function main() {
  const { values } = parseArgs({ options: {
    profile: { type: 'string', multiple: true },
    prefix: { type: 'string' },
    install: { type: 'boolean' },
    yes: { type: 'boolean' },
    help: { type: 'boolean', short: 'h' },
  } });
  if (values.help) {
    console.log(usage);
    return;
  }
  const { prefix, install, yes } = values;
  insist(!prefix || isAbsolute(prefix), '--prefix must be an absolute path.');
  insist(!install || (values.profile?.length && prefix), '--install requires --prefix and at least one --profile.');
  insist(!yes || install, '--yes only applies with --install.');
  const ids = [...new Set(values.profile ?? commands.keys())];
  insist(ids.every(id => commands.has(id)), 'Unknown profile; run with --help to list profiles.');

  const servers = Object.create(null);
  const missing = [];
  for (const id of ids) {
    const command = await detect(id, prefix);
    if (command) {
      servers[id] = command;
      console.error(`${id}: found ${JSON.stringify(command)}`);
    } else {
      missing.push(id);
      console.error(`${id}: not found${recipes.has(id) ? ' (npm recipe available)' : '; install separately and rerun'}.`);
    }
  }
  const planned = install ? missing.filter(id => recipes.has(id)) : [];
  if (planned.length) {
    console.error(`Install under ${JSON.stringify(prefix)}:`);
    for (const id of planned) console.error(`  ${id}: ${recipes.get(id).join(', ')}`);
    if (await confirm(yes)) {
      const npm = await findOnPath('npm');
      insist(npm, 'npm was not found on PATH.');
      await mkdir(prefix, { recursive: true });
      for (const id of planned) {
        const dest = join(prefix, id);
        try {
          await mkdir(dest);
        } catch (error) {
          if (error.code !== 'EEXIST') throw error;
          throw new Error(`Refusing to overwrite ${JSON.stringify(dest)}. Inspect it or choose another prefix.`);
        }
        await installPackages(npm, dest, recipes.get(id));
        const link = join(dest, 'node_modules', '.bin', commands.get(id)[0][0]);
        insist(await isExecutable(link), `npm did not create the expected executable for ${id}.`);
        await writeFile(join(dest, marker), '', { flag: 'wx' });
        servers[id] = await managedCommand(id, prefix);
        insist(servers[id], `Could not resolve the installed command for ${id}.`);
      }
    } else {
      console.error('Install declined.');
    }
  }
  const profiles = configuredProfiles(servers);
  insist(encodeProfiles(profiles).length <= 14, 'Too many launcher arguments; select fewer profiles with --profile.');
  console.log(JSON.stringify({ servers }, null, 2));
}

try {
  await main();
} catch (error) {
  console.error(`LSP setup: ${error.message}`);
  process.exitCode = 1;
}
