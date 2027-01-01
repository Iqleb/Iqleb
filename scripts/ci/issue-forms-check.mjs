#!/usr/bin/env node
import fs from "node:fs";
import path from "node:path";
import { parseArgs } from "node:util";

const FORMS = ["00-bug-report.yml", "01-idea.yml", "02-question.yml"];
const MOST_FIELDS = 7;
const LONGEST_DESCRIPTION = 200;
const OPENING = ["any language", "Do not attach private files", "/SECURITY.md#reporting-a-vulnerability)"];
const MAINTAINER_WORK = /priorit|severity|\bpaths?\b|criteria|\blabels?\b|\bsplit|introduced by/i;
const SCHEMA = JSON.parse(fs.readFileSync(path.join(import.meta.dirname, "labels-schema.json"), "utf8"));
const LABELS = SCHEMA.labels.map((label) => label.name);
const FORM_KEYS = new Set(["name", "description", "title", "labels", "body"]);
const FIELD_TYPES = new Set(["dropdown", "input", "textarea"]);
const KEYS = [
  "about",
  "attributes",
  "blank_issues_enabled",
  "body",
  "contact_links",
  "description",
  "id",
  "label",
  "labels",
  "name",
  "options",
  "placeholder",
  "required",
  "title",
  "type",
  "url",
  "validations",
  "value",
];
const LETTER = String.raw`(?![\x00-\x7f\ufffd])[\p{L}\p{M}\p{N}\p{P}\p{S}]`;
const OUTSIDE = new RegExp(`(?!${LETTER})[^ -~]`, "u");
const STRING = String.raw`"(?:[ !#-\[\]-~]|${LETTER}|\\["\\n])*"`;
const KEY = KEYS.join("|");
const LINE = new RegExp(`^( {0,8})(?:(- )?(${KEY}): (${STRING}|true|false)|(${KEY}):|- (${STRING}))$`, "u");
const NOT_QUOTED = "write the value as a double-quoted string";

const USAGE = `usage: node scripts/ci/issue-forms-check.mjs [--dir <directory>] [--json]

Reads four files in --dir (default .github/ISSUE_TEMPLATE): config.yml,
${FORMS.join(", ")}. Prints one line per
file with its field count and labels, or one line per problem. Any other entry
in the directory is a problem, because GitHub would offer it and this check
does not read it. --json prints
the parsed files instead, for a comparison with another YAML reader.
The files are read as a strict subset of YAML. A line is one of these shapes
after 0, 2, 4, 6 or 8 spaces, with nothing before or after it:
  key: "string"      key: true      key: false      key:
  - "string"         - key: "string"      - key: true      - key: false
or it has no character, or spaces only. A key is one of
${KEYS.slice(0, 9).join(", ")},
${KEYS.slice(9).join(", ")}.
A string holds printable ASCII, letters, marks, digits, punctuation and symbols
of any language, and the escapes \\", \\\\ and \\n. It holds no control, format or
other space character. A block sits
exactly two spaces deeper than the "key:" line that opens it, the first line
is a key with no indentation, no key is repeated in its block, and the line
ends are all LF or all CRLF. Every other line is a problem, so every YAML
reader gives these files the same meaning.
A form is for people who use Iqleb. It starts with a "markdown" text that
welcomes any language, warns against private files and links to private security
reports. It has 1 to 7 fields after it, requires the first one alone, and asks
for no maintainer work: no priority, path, acceptance criteria or label.
Its description, which the list of choices shows, has at most 200 characters.
config.yml may have one contact link, which leads to SECURITY.md.
A label a form names must be one of the labels of labels-schema.json beside
this script; an earlier name such as bug or needs-owner is a problem.
Makes no network call, so it does not know which labels GitHub has. Exit 0 when clean, 1 on a problem, 2 on a usage error.`;

function refusal(raw) {
  const body = raw.replace(/^ */, "");
  const indent = raw.length - body.length;
  if (/^\s/.test(body)) return "the indentation holds a character that is not a space";
  if (OUTSIDE.test(body)) return "holds a tab, a control character or a character outside the subset";
  if (indent > 8) return "unexpected indentation";
  const item = body.startsWith("- ");
  const match = body.slice(item ? 2 : 0).match(/^([a-z_]+):(?: (.+))?$/);
  if (!match) return item ? NOT_QUOTED : 'not a "key: value" line';
  if (!KEYS.includes(match[1])) return `key ${match[1]} is not one the forms use`;
  return match[2] === undefined ? `key ${match[1]} has no value` : NOT_QUOTED;
}

function read(raw, where) {
  const match = raw.match(LINE);
  if (!match) throw new Error(`${where}: ${refusal(raw)}`);
  const text = match[4] ?? match[6];
  const value = text === undefined ? undefined : JSON.parse(text);
  return { where, indent: match[1].length, item: raw[match[1].length] === "-", key: match[3] ?? match[5], value };
}

export function parseForm(text, file) {
  const lines = text
    .split(/^[^\n]*\r\n/.test(text) ? "\r\n" : "\n")
    .map((raw, index) => ({ raw, where: `${file}:${index + 1}` }))
    .filter((line) => !/^ *$/.test(line.raw))
    .map((line) => read(line.raw, line.where));
  let at = 0;

  function mapping(indent) {
    const map = {};
    while (at < lines.length && lines[at].indent === indent && !lines[at].item) {
      const line = lines[at++];
      if (Object.hasOwn(map, line.key)) throw new Error(`${line.where}: key ${line.key} is repeated`);
      if (line.value !== undefined) map[line.key] = line.value;
      else if (at === lines.length || lines[at].indent <= indent) throw new Error(`${line.where}: key ${line.key} has no value`);
      else map[line.key] = lines[at].item ? sequence(indent + 2) : mapping(indent + 2);
    }
    return map;
  }

  function sequence(indent) {
    const list = [];
    while (at < lines.length && lines[at].indent === indent && lines[at].item) {
      const line = lines[at];
      if (line.key === undefined) {
        at++;
        list.push(line.value);
      } else {
        line.item = false;
        line.indent = indent + 2;
        list.push(mapping(indent + 2));
      }
    }
    return list;
  }

  if (lines.length === 0) throw new Error(`${file}: empty`);
  const document = mapping(0);
  if (at < lines.length) throw new Error(`${lines[at].where}: unexpected indentation`);
  return document;
}

const filled = (value) => typeof value === "string" && value.trim() !== "";
const list = (value) => (Array.isArray(value) ? value : []);
const repeated = (values) => values.filter((value, index) => values.indexOf(value) !== index);

export function configProblems(config) {
  const problems = [];
  if (config.blank_issues_enabled !== false) problems.push("blank_issues_enabled is not false");
  const links = list(config.contact_links);
  for (const link of links)
    for (const key of ["name", "url", "about"]) if (!filled(link?.[key])) problems.push(`a contact link has no ${key}`);
  if (config.contact_links !== undefined && !Array.isArray(config.contact_links)) problems.push("contact_links is not a list");
  if (links.length > 1) problems.push(`${links.length} contact links, not at most 1`);
  for (const link of links)
    if (filled(link?.url) && !/^https:\/\/github\.com\/.+\/SECURITY\.md(#[a-z-]+)?$/.test(link.url)) problems.push("a contact link does not lead to SECURITY.md");
  return problems;
}

export function formProblems(form) {
  const problems = [];
  for (const key of Object.keys(form)) if (!FORM_KEYS.has(key)) problems.push(`unknown key ${key}`);
  for (const key of ["name", "description"]) if (!filled(form[key])) problems.push(`${key} is empty`);
  if (filled(form.description) && form.description.length > LONGEST_DESCRIPTION) problems.push(`the description has ${form.description.length} characters, not at most ${LONGEST_DESCRIPTION}`);
  if (/\[P\d\]/i.test(form.title ?? "")) problems.push("the title fixes a priority the filer did not choose");
  const labels = list(form.labels);
  if (labels.length === 0 || !labels.every(filled)) problems.push("labels is not a list of names");
  for (const label of labels.filter(filled)) if (!LABELS.includes(label)) problems.push(`labels names ${label}, which scripts/ci/labels-schema.json lacks`);
  const [first, ...rest] = list(form.body);
  const opening = first?.type === "markdown" && first.attributes?.value;
  const fields = first?.type === "markdown" ? rest : list(form.body);
  if (!filled(opening)) problems.push("the form does not start with a markdown text");
  else for (const words of OPENING) if (!opening.includes(words)) problems.push(`the opening text lacks ${words}`);
  if (fields.length < 1 || fields.length > MOST_FIELDS) problems.push(`${fields.length} fields, not 1 to ${MOST_FIELDS}`);
  if (fields.length > 0 && fields[0]?.validations?.required !== true) problems.push("the first field is not required");
  for (const field of fields.slice(1)) if (field?.validations?.required === true) problems.push(`field ${field.id ?? "?"} is required; only the first may be`);
  for (const field of fields) {
    const name = field?.id ?? "?";
    if (!FIELD_TYPES.has(field?.type)) problems.push(`field ${name} has type ${field?.type}`);
    if (!filled(field?.id)) problems.push("a field has no id");
    else if (!/^[A-Za-z0-9_-]+$/.test(field.id)) problems.push(`field ${name} has an id that is not letters, digits, - and _`);
    if (!filled(field?.attributes?.label)) problems.push(`field ${name} has no label`);
    else if (MAINTAINER_WORK.test(field.attributes.label)) problems.push(`field ${name} asks for maintainer work: ${field.attributes.label}`);
    if (field?.type === "dropdown") {
      const options = list(field.attributes?.options);
      if (options.length < 2 || !options.every(filled)) problems.push(`field ${name} needs two or more options`);
      for (const option of new Set(repeated(options))) problems.push(`field ${name} repeats option ${option}`);
    }
    if (field?.validations?.required === true && field.attributes?.value !== undefined)
      problems.push(`field ${name} is required but pre-filled, so an untouched form passes`);
  }
  for (const id of new Set(repeated(fields.map((field) => field?.id)))) problems.push(`id ${id} is repeated`);
  for (const label of new Set(repeated(fields.map((field) => field?.attributes?.label))))
    problems.push(`label ${label} is repeated`);
  return problems;
}

function main() {
  let options;
  try {
    options = parseArgs({ options: { dir: { type: "string" }, json: { type: "boolean" }, help: { type: "boolean" } } }).values;
  } catch (error) {
    console.error(`${error.message}\n${USAGE}`);
    return 2;
  }
  if (options.help) {
    console.log(USAGE);
    return 0;
  }
  const dir = options.dir ?? ".github/ISSUE_TEMPLATE";
  const parsed = {};
  const lines = [];
  let problems = 0;
  const unread = fs.existsSync(dir) ? fs.readdirSync(dir).filter((entry) => entry !== "config.yml" && !FORMS.includes(entry)) : [];
  for (const file of ["config.yml", ...FORMS]) {
    let found;
    try {
      parsed[file] = parseForm(fs.readFileSync(path.join(dir, file), "utf8"), file);
      found = file === "config.yml" ? configProblems(parsed[file]) : formProblems(parsed[file]);
    } catch (error) {
      found = [error.code === "ENOENT" ? "missing" : error.message];
    }
    problems += found.length;
    for (const problem of found) lines.push(`PROBLEM ${file}: ${problem}`);
    if (found.length === 0)
      lines.push(file === "config.yml" ? `ok ${file}` : `ok ${file}: ${parsed[file].body.filter((field) => field.type !== "markdown").length} fields; labels ${parsed[file].labels.join(", ")}`);
  }
  for (const entry of unread.sort()) lines.push(`PROBLEM ${entry}: not one of the four files this check reads`);
  problems += unread.length;
  if (options.json) console.log(JSON.stringify(parsed, null, 2));
  else console.log([...lines, `issue-forms-check: ${FORMS.length + 1 + unread.length} files, ${problems} problems`].join("\n"));
  return problems === 0 ? 0 : 1;
}

if (process.argv[1] && path.resolve(process.argv[1]) === import.meta.filename) process.exitCode = main();
