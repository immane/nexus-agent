import { constants } from 'node:fs';
import { open, stat } from 'node:fs/promises';
import { isAbsolute } from 'node:path';
import { insist, text } from '../lib/common.mjs';

export const READABLE_FLAG = '--require-readable';

export function requiredFiles(files = []) {
  insist(Array.isArray(files) && files.length <= 4, 'Specify at most four required readable files.');
  return files.map(file => {
    text(file, 256);
    insist(isAbsolute(file) && Buffer.byteLength(file) <= 256 &&
      !/[\p{Cc}\p{Cf}\p{Zl}\p{Zp}]/u.test(file), 'Required files must be absolute paths up to 256 bytes.');
    return file;
  });
}

export async function checkRequiredFiles(files) {
  for (const file of files) {
    try {
      // Do not merely check existence: sandbox metadata and reads can have
      // different permissions. Never block opening a FIFO in a replaced path.
      insist((await stat(file)).isFile(), 'Expected a regular file.');
      const handle = await open(file, constants.O_RDONLY | constants.O_NONBLOCK);
      try {
        insist((await handle.stat()).isFile(), 'Expected a regular file.');
        await handle.read(Buffer.alloc(1), 0, 1, 0);
      } finally {
        await handle.close();
      }
    } catch {
      throw new Error(`MCP service not started: required file is unreadable: ${file}`);
    }
  }
}

export function launchArguments(argv) {
  const files = [];
  let offset = 0;
  while (argv[offset] === READABLE_FLAG) {
    files.push(argv[offset + 1]);
    offset += 2;
  }
  return { files: requiredFiles(files), command: argv.slice(offset) };
}
