import { insist, object, OUTPUT_LIMIT } from '../lib/common.mjs';
import { RpcRefused } from '../lib/rpc.mjs';
import { connect, invoke, prepare, shutdown, UnsupportedOperation } from './index.mjs';
import { decodeProfiles } from './profiles.mjs';

const MAX_LIVE_SERVERS = 4;

// Host frames: [sequence, [fixed arguments, model input]].
async function* requests(stream) {
  const decoder = new TextDecoder('utf-8', { fatal: true });
  let pending = Buffer.alloc(0);
  for await (const chunk of stream) {
    let offset = 0;
    while (offset < chunk.length) {
      const newline = chunk.indexOf(10, offset);
      const part = chunk.subarray(offset, newline < 0 ? chunk.length : newline);
      insist(pending.length + part.length < 32 * 1024, 'LSP session request is too large.');
      pending = Buffer.concat([pending, part]);
      if (newline < 0) break;
      const frame = JSON.parse(decoder.decode(pending));
      pending = Buffer.alloc(0);
      insist(Array.isArray(frame) && frame.length === 2 && Number.isSafeInteger(frame[0]) && frame[0] > 0 &&
        Array.isArray(frame[1]) && frame[1].length === 2 && Array.isArray(frame[1][0]) &&
        frame[1][0].length === 1 && typeof frame[1][0][0] === 'string' && object(frame[1][1]),
      'Invalid LSP session request.');
      yield frame;
      offset = newline + 1;
    }
  }
  insist(!pending.length, 'Incomplete LSP session request.');
}

function reply(id, status, text) {
  insist(Buffer.byteLength(text) <= OUTPUT_LIMIT, 'Rendered result exceeds its output limit.');
  return new Promise((resolve, reject) => {
    process.stdout.write(`${JSON.stringify([id, status, text])}\n`, error => error ? reject(error) : resolve());
  });
}

function reason(error) {
  return error.name === 'TimeoutError' ? 'Language server deadline exceeded.'
    : error.code ? 'LSP could not access a required file or executable.' : String(error.message).slice(0, 300);
}

const stopping = new AbortController();
process.once('SIGTERM', () => {
  stopping.abort();
  process.stdin.destroy();
});

async function withinDeadline(controller, use, ms = 25_000) {
  const timer = setTimeout(() => controller.abort(new DOMException('Deadline exceeded.', 'TimeoutError')), ms);
  try {
    const result = await use();
    controller.signal.throwIfAborted();
    return result;
  } catch (error) {
    controller.signal.throwIfAborted();
    throw error;
  } finally {
    clearTimeout(timer);
  }
}

const pool = new Map();
let active;

async function close(entry, graceful) {
  if (!entry?.state) return;
  try {
    if (graceful) await withinDeadline(entry.controller, () => shutdown(entry.state.rpc), 500);
  } catch {
    // A dead or unresponsive server still needs process and pipe cleanup.
  } finally {
    await entry.state.rpc.close();
  }
}

try {
  const configured = decodeProfiles(process.argv.slice(2));
  for await (const [id, [[tool], input]] of requests(process.stdin)) {
    active = id;
    let request;
    try {
      request = await prepare(configured, tool, input);
    } catch (error) {
      await reply(id, 'error', reason(error));
      active = undefined;
      continue;
    }

    const profile = request.profile;
    let entry = pool.get(profile.id);
    if (!entry && pool.size === MAX_LIVE_SERVERS) {
      const [oldest, unused] = pool.entries().next().value;
      pool.delete(oldest);
      await close(unused, true);
    }
    entry ??= { controller: new AbortController() };
    pool.delete(profile.id);
    pool.set(profile.id, entry);
    let output;
    try {
      output = await withinDeadline(entry.controller, async () => {
        entry.state ??= await connect(profile, AbortSignal.any([stopping.signal, entry.controller.signal]));
        return invoke(entry.state.rpc, entry.state, request);
      });
    } catch (error) {
      if (!entry.state || !(error instanceof UnsupportedOperation || error instanceof RpcRefused)) {
        if (configured.size === 1 || stopping.signal.aborted) throw error;
        pool.delete(profile.id);
        await close(entry, false);
      }
      await reply(id, 'error', `${profile.id}: ${reason(error)}`);
    }
    if (output !== undefined) await reply(id, 'ok', JSON.stringify(output));
    active = undefined;
  }
} catch (error) {
  process.stdin.destroy();
  if (active !== undefined) await reply(active, 'closed', `LSP session closed. ${reason(error)}`);
  process.exitCode = 1;
} finally {
  await Promise.all([...pool.values()].map(entry => close(entry, !stopping.signal.aborted)));
}
