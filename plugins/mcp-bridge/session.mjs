import { withMcp } from './client.mjs';
import { prepare } from './index.mjs';
import { insist, object, OUTPUT_LIMIT } from '../lib/common.mjs';

// Host frames: [sequence, [fixed arguments, model input]].
async function* requests(stream) {
  const limit = 32 * 1024;
  const decoder = new TextDecoder('utf-8', { fatal: true });
  let pending = Buffer.alloc(0);
  for await (const chunk of stream) {
    let offset = 0;
    while (offset < chunk.length) {
      const newline = chunk.indexOf(0x0a, offset);
      const part = chunk.subarray(offset, newline < 0 ? chunk.length : newline);
      insist(pending.length + part.length < limit, 'MCP session request is too large.');
      pending = Buffer.concat([pending, part]);
      if (newline < 0) break;
      const value = JSON.parse(decoder.decode(pending));
      pending = Buffer.alloc(0);
      insist(Array.isArray(value) && value.length === 2 && Number.isSafeInteger(value[0]) &&
        value[0] > 0 && Array.isArray(value[1]) && value[1].length === 2 &&
        Array.isArray(value[1][0]) && value[1][0].length <= 16 &&
        value[1][0].every(arg => typeof arg === 'string') && object(value[1][1]),
      'Invalid MCP session request.');
      yield value;
      offset = newline + 1;
    }
  }
  insist(pending.length === 0, 'Incomplete MCP session request.');
}

function reply(id, status, output) {
  insist(Buffer.byteLength(output) <= OUTPUT_LIMIT, 'Rendered result exceeds its output limit.');
  return new Promise((resolve, reject) => {
    process.stdout.write(`${JSON.stringify([id, status, output])}\n`, error => error ? reject(error) : resolve());
  });
}

const command = process.argv.slice(2);
const input = requests(process.stdin);
const stopping = new AbortController();
process.once('SIGTERM', () => stopping.abort());
const callSignal = () => AbortSignal.any([stopping.signal, AbortSignal.timeout(25_000)]);
let active;
async function next() {
  const frame = await input.next();
  active = frame.done ? undefined : frame.value[0];
  return frame;
}

async function invocation([, [fixed, value]], signal) {
  const { command, invoke } = await prepare(fixed, value);
  insist(command.length === 0, 'MCP launch command must be fixed for the session.');
  signal.throwIfAborted();
  return invoke;
}

try {
  let frame = await next();
  if (!frame.done) {
    let signal = callSignal();
    let invoke = await invocation(frame.value, signal);
    await withMcp(command, signal, async client => {
      while (!frame.done) {
        const { failed, ...output } = await invoke(client, { signal });
        await reply(active, failed ? 'error' : 'ok', JSON.stringify(output));
        frame = await next();
        if (frame.done) break;
        signal = callSignal();
        invoke = await invocation(frame.value, signal);
      }
    });
  }
} catch (error) {
  if (active !== undefined) {
    const reason = error.name === 'TimeoutError' ? 'Plugin deadline exceeded.'
      : error.code ? 'Plugin could not access a required file, executable, or service.'
      : String(error.message).slice(0, 300);
    await reply(active, 'closed', `MCP session closed; state was lost and effects may have occurred. ${reason}`);
  }
  process.exitCode = 1;
}
