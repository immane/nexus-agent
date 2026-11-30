import { createHash } from 'node:crypto';
import Ajv from 'ajv';
import Ajv2020 from 'ajv/dist/2020.js';
import addFormats from 'ajv-formats';
import { fields, insist, object } from '../lib/common.mjs';

const annotations = new Set(['$schema', 'title', 'description', 'default', 'examples', '$comment',
  'deprecated', 'readOnly', 'writeOnly']);
const keywords = {
  object: ['properties', 'required', 'additionalProperties', 'minProperties', 'maxProperties'],
  array: ['items', 'minItems', 'maxItems'],
  string: ['minLength', 'maxLength'],
  number: ['minimum', 'maximum'],
  integer: ['minimum', 'maximum'],
  boolean: [], null: [],
};

function ordered(value) {
  if (Array.isArray(value)) return value.map(ordered);
  return object(value) ? Object.fromEntries(Object.keys(value).sort().map(key => [key, ordered(value[key])])) : value;
}

export function digest(schema) {
  return createHash('sha256').update(JSON.stringify(ordered(schema))).digest('hex');
}

export function validator(schema) {
  insist(object(schema) && Buffer.byteLength(JSON.stringify(schema)) <= 32 * 1024,
    'The MCP input schema exceeds its supported size or is not an object.');
  const dialect = schema.$schema;
  insist(dialect === undefined || ['https://json-schema.org/draft/2020-12/schema',
    'http://json-schema.org/draft-07/schema#'].includes(dialect), 'Unsupported MCP input schema dialect.');
  const Engine = dialect === 'http://json-schema.org/draft-07/schema#' ? Ajv : Ajv2020;
  const ajv = addFormats(new Engine({ strict: false, strictSchema: true, ownProperties: true }));
  try { return ajv.compile(schema); }
  catch { throw new Error('Cannot validate the MCP input schema locally (invalid schema or unsupported reference/format).'); }
}

function property(key) {
  insist(typeof key === 'string' && key.length > 0 && Buffer.byteLength(key) <= 128 &&
    !['__proto__', 'prototype', 'constructor'].includes(key), 'Invalid parameter name.');
  return key;
}

// The host uses a closed keyword subset. Never discard an unsupported assertion.
function nexusSchema(input, depth = 0) {
  insist(depth <= 6 && object(input) && typeof input.type === 'string' &&
    Object.hasOwn(keywords, input.type), 'Schema needs an explicit Nexus-compatible inputSchema.');
  const projected = { type: input.type };
  for (const [key, value] of Object.entries(input)) {
    if (key === 'type' || annotations.has(key)) continue;
    insist(keywords[input.type].includes(key), `Unsupported schema keyword "${key}"; supply inputSchema and example.`);
    if (key === 'properties') {
      insist(object(value), 'Schema properties must be an object.');
      projected.properties = Object.fromEntries(Object.entries(value)
        .map(([name, schema]) => [property(name), nexusSchema(schema, depth + 1)]));
    } else if (key === 'items') {
      projected.items = nexusSchema(value, depth + 1);
    } else if (key === 'required') {
      insist(Array.isArray(value), 'Schema required must be a list.');
      projected.required = value.map(property);
    } else if (key === 'additionalProperties') {
      insist(typeof value === 'boolean', 'Schema-valued additionalProperties needs an explicit inputSchema.');
      projected.additionalProperties = value;
    } else {
      insist(typeof value === 'number' && Number.isFinite(value), 'Invalid schema bound.');
      projected[key] = value;
    }
  }
  if (input.type === 'array') insist(projected.items, 'Nexus requires typed array items.');
  return projected;
}

export function makeArguments(input, fixed, rename) {
  insist(object(input) && object(fixed) && object(rename), 'Expected argument and mapping objects.');
  const entries = new Map(Object.entries(fixed).map(([key, value]) => [property(key), value]));
  for (const [key, value] of Object.entries(input)) {
    const target = property(Object.hasOwn(rename, key) ? rename[key] : key);
    insist(!entries.has(target), 'A tool argument conflicts with a fixed parameter or another input.');
    entries.set(target, value);
  }
  return Object.fromEntries(entries);
}

export function prepareSchema(remote, selection) {
  const checkRemote = validator(remote);
  const fixed = selection.fixed ?? {};
  const rename = selection.map ?? {};
  insist(object(fixed) && object(rename), 'fixed and map must be objects.');
  for (const key of Object.keys(fixed)) property(key);
  const manual = selection.inputSchema !== undefined;
  insist(manual || Object.keys(rename).length === 0, 'Parameter renames require an explicit inputSchema.');
  let input;
  if (manual) {
    insist(object(selection.example), 'A manual inputSchema requires an example for preflight.');
    input = nexusSchema(selection.inputSchema);
  } else {
    const { properties = {}, required = [], ...root } = remote;
    // Validate fixed fields, then project only the fields that callers supply.
    for (const [key, value] of Object.entries(fixed)) {
      insist(Object.hasOwn(properties, key) && validator(nexusSchema(properties[key]))(value),
        `Fixed parameter "${key}" does not match the server schema.`);
    }
    const available = Object.fromEntries(Object.entries(properties).filter(([key]) => !Object.hasOwn(fixed, key)));
    input = nexusSchema({ ...root, properties: available, required: required.filter(key => !Object.hasOwn(fixed, key)) });
    for (const bound of ['minProperties', 'maxProperties']) {
      if (input[bound] === undefined) continue;
      insist(bound !== 'maxProperties' || input[bound] >= Object.keys(fixed).length, 'Too many fixed parameters.');
      input[bound] = Math.max(0, input[bound] - Object.keys(fixed).length);
    }
  }
  insist(input.type === 'object', 'Nexus requires an object input schema.');
  input.additionalProperties = false;
  const props = Object.keys(input.properties ?? {});
  fields(rename, props);
  const dest = props.map(key => property(Object.hasOwn(rename, key) ? rename[key] : key));
  insist(new Set(dest).size === dest.length && dest.every(key => !Object.hasOwn(fixed, key)),
    'Input parameters must map to distinct, non-fixed parameters.');
  // Compile the exact local contract, including required names and bounds.
  for (const key of input.required ?? []) insist(props.includes(key), 'Required input is not declared.');
  const checkInput = validator(input);
  if (selection.example !== undefined) {
    insist(checkInput(selection.example) && checkRemote(makeArguments(selection.example, fixed, rename)),
      'The supplied example (including fixed parameters) does not satisfy both input schemas.');
  }
  return { input, fixed, rename, schemaDigest: digest(remote) };
}
