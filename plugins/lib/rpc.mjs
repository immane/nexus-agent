import { insist, object, start } from './common.mjs';

const MAX_FRAME = 1024 * 1024;

export class RpcRefused extends Error {}

export async function* messages(stream, framing) {
  let pending = Buffer.alloc(0);
  let length;
  for await (const chunk of stream) {
    pending = Buffer.concat([pending, chunk]);
    for (;;) {
      if (framing === 'lines') {
        const end = pending.indexOf(10);
        if (end < 0) break;
        insist(end <= MAX_FRAME, 'Protocol frame too large.');
        const line = pending.subarray(0, end);
        pending = pending.subarray(end + 1);
        if (line.length) yield decode(line);
      } else {
        if (length === undefined) {
          const end = pending.indexOf('\r\n\r\n');
          insist((end < 0 ? pending.length : end) <= 4096, 'Invalid LSP frame header.');
          if (end < 0) break;
          const headers = pending.subarray(0, end).toString('ascii').split('\r\n');
          const sizes = headers.filter(header => /^Content-Length:/i.test(header));
          const match = sizes.length === 1 && /^Content-Length: *([0-9]+)$/i.exec(sizes[0]);
          insist(match && Number(match[1]) <= MAX_FRAME, 'Invalid LSP content length.');
          length = Number(match[1]);
          pending = pending.subarray(end + 4);
        }
        if (pending.length < length) break;
        const payload = pending.subarray(0, length);
        pending = pending.subarray(length);
        length = undefined;
        yield decode(payload);
      }
    }
    insist(pending.length <= MAX_FRAME, 'Protocol frame too large.');
  }
  insist(!pending.length && length === undefined, 'Incomplete protocol frame.');
}

function decode(buffer) {
  let value;
  try { value = JSON.parse(new TextDecoder('utf-8', { fatal: true }).decode(buffer)); }
  catch { throw new Error('Invalid protocol JSON.'); }
  insist(object(value) && value.jsonrpc === '2.0', 'Invalid JSON-RPC message.');
  return value;
}

export function openRpc(argv, framing, signal, handleRequest = () => undefined) {
  const { child, done, stop } = start(argv, signal);
  child.stderr.resume();
  const send = async value => {
    signal.throwIfAborted();
    const payload = JSON.stringify({ jsonrpc: '2.0', ...value });
    const header = framing === 'lines' ? '' : `Content-Length: ${Buffer.byteLength(payload)}\r\n\r\n`;
    return new Promise((resolve, reject) => {
      child.stdin.write(header + payload + (framing === 'lines' ? '\n' : ''), error =>
        error ? reject(new Error('Protocol write failed.')) : resolve());
    });
  };
  let sequence = 0;
  let pending;
  let failure;
  // A session peer may send notifications while the host is idle. Keep draining
  // stdout so a full pipe does not stall its background indexing.
  const receiving = (async () => {
    try {
      for await (const value of messages(child.stdout, framing)) {
        if (typeof value.method === 'string') {
          if (Object.hasOwn(value, 'id')) {
            const result = handleRequest(value.method, value.params);
            await send(result === undefined
              ? { id: value.id, error: { code: -32601, message: 'Unsupported client method' } }
              : { id: value.id, result });
          }
          continue;
        }
        if (!pending || value.id !== pending.id) continue;
        const hasResult = Object.hasOwn(value, 'result');
        const hasError = Object.hasOwn(value, 'error');
        insist(hasResult !== hasError && (hasResult || object(value.error)), 'Invalid protocol reply.');
        const { method, resolve, reject } = pending;
        pending = undefined;
        if (hasResult && !hasError) resolve(value.result);
        else reject(new RpcRefused(`Protocol peer refused ${method}.`));
      }
      throw new Error('Protocol peer closed without a result.');
    } catch (error) {
      failure = error;
      pending?.reject(error);
      pending = undefined;
    }
  })();
  return {
    notify: (method, params) => send({ method, params }),
    waitForExit: () => done,
    request: async (method, params) => {
      signal.throwIfAborted();
      if (failure) throw failure;
      insist(!pending, 'Protocol already has a pending request.');
      const id = ++sequence;
      const result = new Promise((resolve, reject) => { pending = { id, method, resolve, reject }; });
      send({ id, method, params }).catch(error => {
        if (pending?.id !== id) return;
        pending.reject(error);
        pending = undefined;
      });
      return result;
    },
    close: async () => {
      stop();
      await receiving;
      await done.catch(() => {});
    },
  };
}

export async function withRpc(argv, framing, signal, use) {
  const rpc = openRpc(argv, framing, signal);
  try {
    return await use(rpc);
  } finally {
    await rpc.close();
  }
}
