import { fields, insist, object, text } from '../lib/common.mjs';
import { listTools, withMcp } from './client.mjs';
import { prepareSchema } from './schema.mjs';
import { checkRequiredFiles, READABLE_FLAG, requiredFiles } from './dependencies.mjs';

const name = value => typeof value === 'string' && /^[a-z0-9-]{1,24}$/.test(value);

async function inventory(config, aliases) {
  insist(object(config.servers) && Object.keys(config.servers).length <= 8, 'Configure at most eight MCP services.');
  const results = new Map();
  for (const alias of aliases) {
    insist(name(alias) && Object.hasOwn(config.servers, alias), 'Unknown or invalid MCP service alias.');
    const tools = await withMcp(config.servers[alias], AbortSignal.timeout(12_000), listTools);
    results.set(alias, tools);
  }
  return results;
}

export async function discover(config) {
  insist(object(config.servers), 'Configure MCP services first.');
  const entries = await inventory(config, Object.keys(config.servers));
  return Object.fromEntries(Array.from(entries, ([alias, tools]) => [alias, Array.from(tools.values(), tool => ({
    name: tool.name, description: tool.description, inputSchema: tool.inputSchema,
  }))]));
}

export async function selectedTools(config) {
  insist(Array.isArray(config.tools) && config.tools.length >= 1 && config.tools.length <= 8,
    'Explicitly select one to eight MCP tools.');
  const names = new Set();
  for (const selection of config.tools) {
    fields(selection, ['name', 'server', 'tool', 'description', 'fixed', 'map', 'inputSchema', 'example', 'requiredFiles', 'runApproval']);
    insist(selection.runApproval === undefined || typeof selection.runApproval === 'boolean',
      'runApproval must be a boolean.');
    insist(name(selection.name) && !names.has(selection.name), 'Invalid or duplicate Nexus tool name.');
    names.add(selection.name);
    text(selection.tool, 128);
    if (selection.description !== undefined) text(selection.description, 240);
    await checkRequiredFiles(requiredFiles(selection.requiredFiles));
  }
  const entries = await inventory(config, new Set(config.tools.map(tool => tool.server)));
  return config.tools.map(selection => {
    const remote = entries.get(selection.server).get(selection.tool);
    insist(remote, `Selected MCP tool "${selection.tool}" is not advertised by "${selection.server}".`);
    const { input, fixed, rename, schemaDigest } = prepareSchema(remote.inputSchema, selection);
    return {
      name: selection.name, input, runApproval: selection.runApproval,
      description: selection.description ?? `Call the selected MCP tool ${selection.tool} on ${selection.server}.`,
      fixed: [selection.server, selection.tool, schemaDigest, JSON.stringify(fixed),
        JSON.stringify(rename), ...requiredFiles(selection.requiredFiles).flatMap(file => [READABLE_FLAG, file])],
      command: config.servers[selection.server],
    };
  });
}
