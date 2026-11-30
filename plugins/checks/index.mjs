import { command, fields, insist } from '../lib/common.mjs';

export async function run([cargo], input, signal) {
  fields(input, ['check']);
  const args = input.check === 'format' ? ['fmt', '--all', '--', '--check']
    : input.check === 'validation' ? ['test', '--locked', '--offline', '-p', 'nexus-validation', '--test', 'validation']
    : null;
  insist(args, 'Unknown project check: use format or validation.');
  try {
    const result = await command([cargo, ...args], signal);
    return { status: result.code === 0 ? 'passed' : 'failed', check: input.check, ...result,
      failed: result.code !== 0 };
  } catch {
    return { status: signal.aborted ? 'timed-out' : 'not-run', check: input.check, failed: true };
  }
}
