import { CallToolResultSchema } from '@modelcontextprotocol/sdk/types.js';
import { clip, insist, object, text } from '../lib/common.mjs';
import { listTools, withMcp } from './client.mjs';
import { digest, makeArguments, validator } from './schema.mjs';
import { checkRequiredFiles, launchArguments } from './dependencies.mjs';

function render(alias, tool, result) {
  const lines = [];
  let omittedBlocks = 0;
  for (const block of result.content) {
    if (block.type === 'text') lines.push(block.text);
    else if (block.type === 'resource_link') lines.push(`${block.title ?? block.name}: ${block.uri}`);
    else if (block.type === 'resource' && typeof block.resource?.text === 'string') {
      lines.push(`${block.resource.uri}\n${block.resource.text}`);
    } else omittedBlocks++;
  }
  if (result.structuredContent !== undefined) lines.push(JSON.stringify(result.structuredContent));
  const source = lines.join('\n');
  const output = { server: alias, tool, text: '', omittedBlocks, truncated: true, failed: result.isError === true };
  // Bound the serialized result, not just the unescaped text.
  let low = 0;
  let high = Math.min(12_000, Buffer.byteLength(source));
  while (low < high) {
    const middle = Math.ceil((low + high) / 2);
    output.text = clip(source, middle);
    if (Buffer.byteLength(JSON.stringify(output)) <= 15_000) low = middle;
    else high = middle - 1;
  }
  output.text = clip(source, low);
  output.truncated = output.text !== source;
  if (!output.text && omittedBlocks > 0) output.text = 'MCP returned only unsupported non-text content.';
  return output;
}

export async function prepare([alias, tool, expectedSchema, fixedJson, renameJson, ...launch], input) {
  text(alias, 24);
  text(tool, 128);
  insist(/^[a-f0-9]{64}$/.test(expectedSchema), 'Missing MCP schema fingerprint; regenerate the manifest.');
  const args = makeArguments(input, JSON.parse(fixedJson), JSON.parse(renameJson));
  // JSON.parse cannot round-trip arbitrary 64-bit integers.
  const checkNumbers = value => {
    if (typeof value === 'number') {
      insist(Number.isFinite(value) && (!Number.isInteger(value) || Number.isSafeInteger(value)),
        'An MCP argument contains an integer outside the safe JavaScript range.');
    } else if (Array.isArray(value) || object(value)) Object.values(value).forEach(checkNumbers);
  };
  checkNumbers(args);
  const { files, command } = launchArguments(launch);
  await checkRequiredFiles(files);
  const invoke = async (client, options) => {
    const remote = (await listTools(client, options)).get(tool);
    insist(remote && digest(remote.inputSchema) === expectedSchema,
      'The selected MCP tool is missing or its input schema changed. Run preflight and regenerate the manifest.');
    insist(validator(remote.inputSchema)(args), 'The mapped arguments do not match the selected MCP tool schema.');
    const result = await client.callTool({ name: tool, arguments: args }, CallToolResultSchema, options);
    return render(alias, tool, result);
  };
  return { command, invoke };
}

export async function run(fixed, input, signal) {
  const { command, invoke } = await prepare(fixed, input);
  return withMcp(command, signal, invoke);
}
