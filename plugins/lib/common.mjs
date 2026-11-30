import { spawn } from 'node:child_process';
import { constants } from 'node:fs';
import { isAbsolute, relative, resolve, sep } from 'node:path';
import { open, realpath } from 'node:fs/promises';

export const INPUT_LIMIT = 16 * 1024;
export const OUTPUT_LIMIT = 16 * 1024;
export const object = value => value !== null && typeof value === 'object' && !Array.isArray(value);

export function insist(condition, message) {
  if (!condition) throw new Error(message);
}

export function text(value, max = 256) {
  insist(typeof value === 'string' && value.length > 0 && value.length <= max &&
    !/[\x00-\x1f\x7f]/u.test(value), 'Invalid text parameter.');
  return value;
}

export function integer(value, min, max) {
  insist(Number.isSafeInteger(value) && value >= min && value <= max, 'Integer out of range.');
  return value;
}

export function fields(value, keys) {
  insist(object(value) && Object.keys(value).every(key => keys.includes(key)), 'Unexpected input fields.');
  return value;
}

export async function collect(stream, limit) {
  let size = 0;
  const chunks = [];
  for await (const chunk of stream) {
    size += chunk.length;
    insist(size <= limit, 'Input or response exceeds its size limit.');
    chunks.push(chunk);
  }
  return Buffer.concat(chunks);
}

export function clip(value, bytes) {
  const buffer = Buffer.from(value);
  if (buffer.length <= bytes) return value;
  let end = bytes;
  while ((buffer[end] & 0xc0) === 0x80) end--;
  return buffer.subarray(0, end).toString();
}

export function boundedText(value, bytes) {
  const content = clip(value, bytes);
  return { text: content, truncated: content !== value };
}

export function workspacePath(value) {
  const root = process.cwd();
  text(value, 2048);
  insist(!isAbsolute(value), 'Use a workspace-relative path.');
  const path = resolve(root, value);
  const rel = relative(root, path);
  insist(rel && rel !== '..' && !rel.startsWith(`..${sep}`), 'Path must be inside the workspace.');
  return path;
}

export async function sourceFile(value) {
  const path = await realpath(workspacePath(value));
  workspacePath(relative(await realpath(process.cwd()), path));
  const file = await open(path, constants.O_RDONLY | constants.O_NONBLOCK | constants.O_NOFOLLOW);
  try {
    const info = await file.stat();
    insist(info.isFile() && info.size <= 512 * 1024, 'Expected a small source file.');
    return { path, content: new TextDecoder('utf-8', { fatal: true })
      .decode(await collect(file.createReadStream({ autoClose: false }), 512 * 1024)) };
  } finally {
    await file.close();
  }
}

export function start(argv, signal, options = {}) {
  insist(Array.isArray(argv) && argv.length && isAbsolute(argv[0]) &&
    argv.every(part => typeof part === 'string' && !part.includes('\0')), 'Expected an absolute executable and fixed arguments.');
  signal.throwIfAborted();
  const child = spawn(argv[0], argv.slice(1), {
    shell: false, stdio: ['pipe', 'pipe', 'pipe'], ...options,
  });
  const done = new Promise((resolve, reject) => {
    child.once('error', reject);
    child.once('close', (code, killedBy) => resolve({ code, killedBy }));
  });
  // Consumers may encounter a pipe/protocol error before awaiting process exit.
  done.catch(() => {});
  child.stdin.on('error', () => {});
  const stop = () => {
    child.kill('SIGKILL');
    child.stdin.destroy();
    child.stdout.destroy();
    child.stderr.destroy();
  };
  signal.addEventListener('abort', stop, { once: true });
  const cleanup = () => signal.removeEventListener('abort', stop);
  done.then(cleanup, cleanup);
  return { child, done, stop };
}

export async function command(argv, signal, options) {
  const { child, done, stop } = start(argv, signal, options);
  child.stdin.end();
  const drain = async stream => {
    let size = 0;
    const chunks = [];
    for await (const chunk of stream) {
      if (size < 6144) chunks.push(chunk.subarray(0, 6144 - size));
      size += chunk.length;
    }
    const raw = Buffer.concat(chunks);
    // Ignore a partial UTF-8 character at the capture boundary.
    const output = new TextDecoder().decode(raw, { stream: size > raw.length });
    return { text: output, truncated: size > raw.length };
  };
  try {
    const [exit, stdout, stderr] = await Promise.all([done, drain(child.stdout), drain(child.stderr)]);
    signal.throwIfAborted();
    return { ...exit, stdout, stderr };
  } finally {
    if (child.exitCode === null && child.signalCode === null) stop();
  }
}
