import { command, fields, insist, workspacePath } from '../lib/common.mjs';

export async function run([git], input, signal) {
  fields(input, ['view', 'path']);
  const path = input.path;
  if (path !== undefined) workspacePath(path);
  const tail = path === undefined ? ['--'] : ['--', path];
  const invoke = async args => {
    const result = await command([git, '--no-optional-locks', '--literal-pathspecs',
      '-c', 'core.fsmonitor=false', '-c', 'core.quotePath=true', ...args, ...tail], signal);
    if (result.code !== 0 && result.stderr.text.includes("could not open '/dev/null'")) {
      throw new Error('This Git executable cannot open /dev/null under the Nexus sandbox.');
    }
    insist(result.code === 0, 'Git could not inspect this workspace; verify the workspace and Git installation.');
    return result.stdout;
  };
  if (input.view === 'status') {
    return {
      staged: await invoke(['diff', '--cached', '--name-status', '--no-ext-diff', '--no-textconv']),
      unstaged: await invoke(['diff', '--name-status', '--no-ext-diff', '--no-textconv']),
      untracked: await invoke(['ls-files', '--others', '--exclude-standard']),
    };
  }
  insist(['staged', 'unstaged'].includes(input.view) && path !== undefined,
    'Diff requires staged or unstaged and a workspace-relative path.');
  return { diff: await invoke(['diff', '--no-ext-diff', '--no-textconv', '--no-color',
    ...(input.view === 'staged' ? ['--cached'] : [])]) };
}
