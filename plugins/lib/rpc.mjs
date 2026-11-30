import { insist, object, start } from './common.mjs';

const MAX_FRAME = 1024 * 1024;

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

export async function withRpc(argv, framing, signal, use) {
  const { child, done, stop } = start(argv, signal);
  child.stderr.resume();
  const send = value => {
    signal.throwIfAborted();
    const payload = JSON.stringify({ jsonrpc: '2.0', ...value });
    const header = framing === 'lines' ? '' : `Content-Length: ${Buffer.byteLength(payload)}\r\n\r\n`;
    return new Promise((resolve, reject) => {
      child.stdin.write(header + payload + (framing === 'lines' ? '\n' : ''), error =>
        error ? reject(new Error('Protocol write failed.')) : resolve());
    });
  };
  const reader = messages(child.stdout, framing);
  let sequence = 0;
  try {
    return await use({
      notify: (method, params) => send({ method, params }),
      request: async (method, params) => {
        const id = ++sequence;
        await send({ id, method, params });
        for (;;) {
          const { value, done: ended } = await reader.next();
          signal.throwIfAborted();
          insist(!ended, 'Protocol peer closed without a result.');
          if (typeof value.method === 'string') {
            if (Object.hasOwn(value, 'id')) {
              await send({ id: value.id, error: { code: -32601, message: 'Unsupported client method' } });
            }
          } else if (value.id === id) {
            insist(!Object.hasOwn(value, 'error') && Object.hasOwn(value, 'result'),
              `Protocol peer refused ${method}.`);
            return value.result;
          }
        }
      },
    });
  } finally {
    stop();
    await reader.return();
    await done.catch(() => {});
  }
}
