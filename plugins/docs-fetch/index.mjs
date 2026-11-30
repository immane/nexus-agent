import { boundedText, collect, fields, insist, text } from '../lib/common.mjs';

export function target(value, origins) {
  const url = new URL(text(value, 2048));
  insist(url.protocol === 'https:' && !url.username && !url.password &&
    origins.includes(url.origin), 'Only configured HTTPS documentation origins are allowed.');
  url.hash = '';
  return url;
}

function plain(html) {
  return html.replace(/<!--[\s\S]*?-->/g, ' ')
    .replace(/<(script|style|template|noscript)\b[^>]*>[\s\S]*?<\/\1\s*>/gi, ' ')
    .replace(/<\/(?:p|div|li|pre|h[1-6]|section)\s*>|<br\s*\/?>/gi, '\n')
    .replace(/<[^>]*>/g, ' ')
    .replace(/&(amp|lt|gt|quot|apos|nbsp|#39);/g, (_, entity) =>
      ({ amp: '&', lt: '<', gt: '>', quot: '"', apos: "'", nbsp: ' ', '#39': "'" })[entity])
    .replace(/[ \t]+/g, ' ').replace(/\n\s*\n/g, '\n\n').trim();
}

export async function fetchDoc(url, origins, signal, request = fetch) {
  for (let hop = 0; hop <= 4; hop++) {
    const response = await request(url, { signal, redirect: 'manual',
      headers: { accept: 'text/html,text/plain,text/markdown' } });
    if ([301, 302, 303, 307, 308].includes(response.status)) {
      await response.body?.cancel();
      const location = response.headers.get('location');
      insist(location && hop < 4, 'Documentation redirect limit reached.');
      url = target(new URL(location, url).href, origins);
      continue;
    }
    const type = response.headers.get('content-type')?.split(';')[0].trim().toLowerCase();
    if (!response.ok || !['text/plain', 'text/html', 'text/markdown'].includes(type)) {
      await response.body?.cancel();
      throw new Error('Documentation server did not return a supported text response.');
    }
    const raw = (await collect(response.body ?? [], 512 * 1024)).toString();
    return { source: url.href, ...boundedText(type === 'text/html' ? plain(raw) : raw, 9600) };
  }
}

export async function run(origins, input, signal) {
  fields(input, ['url']);
  const url = target(input.url, origins);
  try {
    return await fetchDoc(url, origins, signal);
  } catch (error) {
    if (error instanceof TypeError && !signal.aborted) {
      throw new Error('Documentation request failed; check tool networking and the configured site.');
    }
    throw error;
  }
}
