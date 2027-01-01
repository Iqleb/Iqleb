import { test } from "node:test";
import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { configProblems, formProblems, parseForm } from "./issue-forms-check.mjs";

const SCRIPT = path.resolve(import.meta.dirname, "issue-forms-check.mjs");
const FORMS_DIR = path.resolve(import.meta.dirname, "../../.github/ISSUE_TEMPLATE");

const SCHEMA = JSON.parse(fs.readFileSync(path.resolve(import.meta.dirname, "labels-schema.json"), "utf8"));
const SCHEMA_NAMES = SCHEMA.labels.map((label) => label.name);
const FILES = ["config.yml", "00-bug-report.yml", "01-idea.yml", "02-question.yml"];

const parse = (text) => parseForm(text, "form.yml");
const refused = (text, message) => assert.throws(() => parse(text), message);

function run(args) {
  return spawnSync(process.execPath, [SCRIPT, ...args], { encoding: "utf8", stdio: ["ignore", "pipe", "pipe"] });
}

function copyOfForms(change) {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "issue-forms-"));
  fs.cpSync(FORMS_DIR, dir, { recursive: true });
  change(dir);
  return dir;
}

const NOTICE = { type: "markdown", attributes: { value: "Write in any language. Do not attach private files. [Report](https://github.com/o/r/blob/main/SECURITY.md#reporting-a-vulnerability)." } };
const field = (id, extra = {}) => ({ type: "input", id, attributes: { label: id.toUpperCase() }, ...extra });
const required = { validations: { required: true } };
const fields = (count) => Array.from({ length: count }, (_, index) => field(`f${index}`, index === 0 ? required : {}));

function form({ body = fields(3), ...overrides } = {}) {
  return { name: "Problem", description: "A wrong result.", labels: ["type:bug"], body: [NOTICE, ...body], ...overrides };
}

test("the subset parses into mappings, sequences, strings and booleans", () => {
  const text = [
    'name: "Defect"',
    "labels:",
    '  - "bug"',
    '  - "a: b"',
    "blank_issues_enabled: false",
    "",
    "body:",
    '  - type: "dropdown"',
    '    id: "priority"',
    "    attributes:",
    '      label: "Priority \\"now\\"\\n"',
    "      options:",
    '        - "P1"',
    '        - "P2"',
    "    validations:",
    "      required: true",
    '  - type: "input"',
    '    id: "first-site"',
    "",
  ].join("\r\n");
  assert.deepEqual(parse(text), {
    name: "Defect",
    labels: ["bug", "a: b"],
    blank_issues_enabled: false,
    body: [
      { type: "dropdown", id: "priority", attributes: { label: 'Priority "now"\n', options: ["P1", "P2"] }, validations: { required: true } },
      { type: "input", id: "first-site" },
    ],
  });
});

test("an escaped backslash before a slash is accepted", () => {
  assert.deepEqual(parse('name: "x\\\\/y"\n'), { name: "x\\/y" });
});

test("an empty file and a file of blank lines are refused", () => {
  refused("", /form\.yml: empty/);
  refused("\n   \n", /form\.yml: empty/);
});

test("an unquoted sentence, a number and a quoted word with trailing text are refused", () => {
  refused("name: A defect\n", /form\.yml:1: write the value as a double-quoted string/);
  refused("name: 12\n", /write the value as a double-quoted string/);
  refused("name: 'single'\n", /write the value as a double-quoted string/);
  refused('name: "a" # note\n', /write the value as a double-quoted string/);
  refused('name: "a" "b"\n', /write the value as a double-quoted string/);
  refused('name: "a"  \n', /write the value as a double-quoted string/);
});

test("a bare word is refused, whatever YAML reads it as", () => {
  for (const word of ["null", "yes", "no", "on", "off", "y", "n", "~", "True", "NULL", "yes-no", "dropdown"])
    refused(`name: ${word}\n`, /form\.yml:1: write the value as a double-quoted string/);
});

test("a comment, a document marker, a block scalar, an anchor and a tag are refused", () => {
  refused('# note\nname: "a"\n', /form\.yml:1: not a "key: value" line/);
  refused('---\nname: "a"\n', /form\.yml:1: not a "key: value" line/);
  refused("name: |\n  text\n", /write the value as a double-quoted string/);
  refused('name: &a "x"\n', /write the value as a double-quoted string/);
  refused('name: !!str "x"\n', /write the value as a double-quoted string/);
  refused('Name: "x"\n', /not a "key: value" line/);
  refused('name:"x"\n', /not a "key: value" line/);
  refused('name:  "x"\n', /write the value as a double-quoted string/);
});

test("a repeated key and a key with no value are refused", () => {
  refused('name: "a"\nname: "b"\n', /form\.yml:2: key name is repeated/);
  refused('body:\nname: "a"\n', /form\.yml:1: key body has no value/);
  refused("body:\n", /form\.yml:1: key body has no value/);
  refused('body:\n- "a"\n', /form\.yml:1: key body has no value/);
});

test("a line whose indentation fits no open block is refused", () => {
  refused('  name: "1"\n', /form\.yml:1: unexpected indentation/);
  refused('body:\n  - "x"\n  name: "v"\n', /form\.yml:3: unexpected indentation/);
  refused('name: "1"\n- "x"\n', /form\.yml:2: unexpected indentation/);
});

test("a sequence item that is empty, nested or padded is refused", () => {
  refused("body:\n  -\n", /form\.yml:2: not a "key: value" line/);
  refused('body:\n  - - "x"\n', /form\.yml:2: write the value as a double-quoted string/);
  refused('body:\n  -  "x"\n', /form\.yml:2: write the value as a double-quoted string/);
  refused('body:\n  -  name: "x"\n', /form\.yml:2: write the value as a double-quoted string/);
});

test("a tab in the indentation is refused", () => {
  refused('\tname: "a"\n', /form\.yml:1: the indentation holds a character that is not a space/);
  refused('body:\n\tname: "1"\n', /form\.yml:2: the indentation holds a character that is not a space/);
  refused('body:\n  \tname: "1"\n', /form\.yml:2: the indentation holds a character that is not a space/);
  refused('body:\n  - \tname: "1"\n', /form\.yml:2/);
});

test("any other whitespace character in the indentation is refused", () => {
  for (const character of ["\u00a0", "\u000b", "\u000c", "\u2003", "\u2028", "\u3000", "\ufeff", "\r"])
    refused(`body:\n  ${character}name: "1"\n`, /form\.yml:2: the indentation holds a character that is not a space/);
  refused('\ufeffname: "a"\n', /form\.yml:1: the indentation holds a character that is not a space/);
});

test("a line of whitespace that is not all spaces is refused", () => {
  for (const blank of ["\t", "  \t", "\u00a0", "\u000c"])
    refused(`name: "1"\n${blank}\ntitle: "2"\n`, /form\.yml:2: the indentation holds a character that is not a space/);
  assert.deepEqual(parse('name: "1"\n    \ntitle: "2"\n'), { name: "1", title: "2" });
});

test("a tab, a control character, a second line break, a special space or a format character inside a line is refused", () => {
  const characters = ["\t", "\u0000", "\u001f", "\u007f", "\u0085", "\u009f", "\u2028", "\u2029", "\ufeff", "\ufffd", "\ufffe", "\uffff", "\r"];
  for (const character of [...characters, "\u00a0", "\u3000", "\u200b", "\u200f", "\u202e", "\u2066", "\ue000"]) {
    refused(`name: "x${character}y"\n`, /form\.yml:1: holds a tab, a control character or a character outside the subset/);
    refused(`name: ["x",${character}"y"]\n`, /form\.yml:1: holds a tab, a control character or a character outside the subset/);
  }
});

test("the only escapes are a quote, a backslash and a line feed", () => {
  for (const escape of ["\\/", "\\ud83d\\ude00", "\\uDFFF", "\\u00e9", "\\t", "\\r", "\\b", "\\f", "\\0", "\\x41", "\\e", "\\ ", "\\N", "\\_"])
    refused(`name: "${escape}"\n`, /form\.yml:1: write the value as a double-quoted string/);
  refused('name: "x\\"\n', /form\.yml:1: write the value as a double-quoted string/);
  assert.deepEqual(parse('name: "\\"\\\\\\n"\n'), { name: '"\\\n' });
});

test("a one-line list is refused", () => {
  for (const value of ["[]", '["a"]', '["a", "b"]', "[1]", "[1e5]", "[null]", "[true]", '[["a"]]', '[{"a": "b"}]', '["a", 2]', "[bug]", '["a",]'])
    refused(`labels: ${value}\n`, /form\.yml:1: write the value as a double-quoted string/);
});

test("the config needs blank issues off and may link once, to SECURITY.md", () => {
  const link = { name: "Report", url: "https://github.com/o/r/blob/main/SECURITY.md", about: "Private." };
  const config = (...links) => configProblems({ blank_issues_enabled: false, contact_links: links });
  assert.deepEqual(configProblems({ blank_issues_enabled: false }), []);
  assert.deepEqual(config(link), []);
  assert.deepEqual(config({ ...link, url: `${link.url}#reporting-a-vulnerability` }), []);
  assert.deepEqual(configProblems({ blank_issues_enabled: true }), ["blank_issues_enabled is not false"]);
  assert.deepEqual(configProblems({}), ["blank_issues_enabled is not false"]);
  for (const value of ["x", true, { name: "x", url: "https://example.com" }]) assert.deepEqual(configProblems({ blank_issues_enabled: false, contact_links: value }), ["contact_links is not a list"]);
  assert.deepEqual(config(link, link), ["2 contact links, not at most 1"]);
  assert.deepEqual(config({ ...link, url: "https://example.com/SECURITY.md" }), ["a contact link does not lead to SECURITY.md"]);
  assert.deepEqual(config({ name: "Other", url: " ", about: "x" }), ["a contact link has no url"]);
  assert.deepEqual(config({ url: link.url }), ["a contact link has no name", "a contact link has no about"]);
});

test("a form has 1 to 7 fields after its opening text", () => {
  assert.deepEqual(formProblems(form({ body: fields(1) })), []);
  assert.deepEqual(formProblems(form({ body: fields(7) })), []);
  assert.deepEqual(formProblems(form({ body: [] })), ["0 fields, not 1 to 7"]);
  assert.deepEqual(formProblems(form({ body: fields(8) })), ["8 fields, not 1 to 7"]);
  assert.deepEqual(formProblems({ ...form(), body: "text" }), ["the form does not start with a markdown text", "0 fields, not 1 to 7"]);
});

test("a form requires its first field and no other", () => {
  const [first, second, third] = fields(3);
  assert.deepEqual(formProblems(form({ body: [field("a"), second] })), ["the first field is not required"]);
  assert.deepEqual(formProblems(form({ body: [field("a", { validations: { required: false } }), second] })), ["the first field is not required"]);
  assert.deepEqual(formProblems(form({ body: [first, { ...second, ...required }, third] })), ["field f1 is required; only the first may be"]);
  assert.deepEqual(formProblems(form({ body: [first, { ...second, validations: { required: false } }] })), []);
});

test("a form asks for no maintainer work", () => {
  for (const label of ["Priority", "Severity", "Affected paths", "Acceptance criteria", "Labels", "How should we split this?", "Introduced by (PR number or unknown)"])
    assert.deepEqual(formProblems(form({ body: [...fields(1), field("x", { attributes: { label } })] })), [`field x asks for maintainer work: ${label}`]);
});

test("a form opens with any language, private files and private security reports", () => {
  const open = (value) => formProblems({ ...form(), body: [{ type: "markdown", attributes: { value } }, ...fields(1)] });
  const text = NOTICE.attributes.value;
  assert.deepEqual(open(text), []);
  assert.deepEqual(open(text.replace("any language", "English")), ["the opening text lacks any language"]);
  assert.deepEqual(open(text.replace("Do not attach private files", "Attach files")), ["the opening text lacks Do not attach private files"]);
  assert.deepEqual(open(text.replace("SECURITY", "README")), ["the opening text lacks /SECURITY.md#reporting-a-vulnerability)"]);
  assert.deepEqual(open(" "), ["the form does not start with a markdown text"]);
  assert.deepEqual(formProblems({ ...form(), body: fields(3) }), ["the form does not start with a markdown text"]);
  assert.deepEqual(formProblems({ ...form(), body: [{ ...field("a", required), attributes: { label: "A", value: text } }] }), ["the form does not start with a markdown text", "field a is required but pre-filled, so an untouched form passes"]);
  assert.deepEqual(formProblems(form({ body: [...fields(1), NOTICE] })), ["field ? has type markdown", "a field has no id", "field ? has no label"]);
});

test("a choice between known answers also accepts that a person does not know", () => {
  for (const file of FILES.slice(1))
    for (const { type, attributes } of parseForm(fs.readFileSync(path.join(FORMS_DIR, file), "utf8"), file).body)
      if (type === "dropdown") assert.equal(attributes.options.at(-1), "I don't know", `${file}: ${attributes.label}`);
});

test("a form needs a name, a description, labels and only known keys", () => {
  assert.deepEqual(formProblems(form({ name: " " })), ["name is empty"]);
  assert.deepEqual(formProblems(form({ description: undefined })), ["description is empty"]);
  assert.deepEqual(formProblems(form({ description: "d".repeat(200) })), []);
  assert.deepEqual(formProblems(form({ description: "d".repeat(201) })), ["the description has 201 characters, not at most 200"]);
  assert.deepEqual(formProblems(form({ labels: [] })), ["labels is not a list of names"]);
  assert.deepEqual(formProblems(form({ labels: "bug" })), ["labels is not a list of names"]);
  assert.deepEqual(formProblems(form({ labels: ["type:bug", ""] })), ["labels is not a list of names"]);
  assert.deepEqual(formProblems(form({ assignees: ["someone"] })), ["unknown key assignees"]);
  assert.deepEqual(formProblems(form({ title: "Class: " })), []);
});

test("a form label that scripts/ci/labels-schema.json lacks is a problem", () => {
  const lacks = (name) => `labels names ${name}, which scripts/ci/labels-schema.json lacks`;
  for (const name of Object.keys(SCHEMA.legacy).filter((legacy) => !SCHEMA_NAMES.includes(legacy)))
    assert.deepEqual(formProblems(form({ labels: [name] })), [lacks(name)], name);
  for (const name of ["bug", "enhancement", "needs-owner", "Type:Bug", "type:bug ", "type", "status:done", "name", "labels", "legacy"])
    assert.deepEqual(formProblems(form({ labels: [name] })), [lacks(name)], name);
  assert.deepEqual(formProblems(form({ labels: ["type:bug", "bug", "status:triage", "triage"] })), [lacks("bug"), lacks("triage")]);
  assert.deepEqual(formProblems(form({ labels: ["bug", ""] })), ["labels is not a list of names", lacks("bug")]);
});

test("every label of scripts/ci/labels-schema.json is accepted on a form", () => {
  assert.ok(SCHEMA_NAMES.length >= 60, `${SCHEMA_NAMES.length} labels`);
  for (const name of SCHEMA_NAMES) assert.deepEqual(formProblems(form({ labels: [name] })), [], name);
  assert.deepEqual(formProblems(form({ labels: ["type:bug", "status:triage"] })), []);
});

test("a form that names a label the schema lacks fails the run", () => {
  for (const [file, from, to] of [
    ["00-bug-report.yml", '"type:bug"', '"bug"'],
    ["01-idea.yml", '"type:feature"', '"feature"'],
    ["02-question.yml", '"status:triage"', '"triage"'],
  ]) {
    const dir = copyOfForms((copy) => {
      const target = path.join(copy, file);
      const text = fs.readFileSync(target, "utf8");
      assert.ok(text.includes(`  - ${from}\n`), `${file} names ${from}`);
      fs.writeFileSync(target, text.replace(`  - ${from}\n`, `  - ${to}\n`));
    });
    const result = run(["--dir", dir]);
    assert.equal(result.status, 1, result.stdout);
    assert.ok(result.stdout.split("\n").includes(`PROBLEM ${file}: labels names ${JSON.parse(to)}, which scripts/ci/labels-schema.json lacks`), result.stdout);
    assert.match(result.stdout, /^issue-forms-check: 4 files, 1 problems$/m);
  }
});

test("a title that fixes a priority is a problem", () => {
  assert.deepEqual(formProblems(form({ title: "[P2] " })), ["the title fixes a priority the filer did not choose"]);
  assert.deepEqual(formProblems(form({ title: "[p0] defect" })), ["the title fixes a priority the filer did not choose"]);
  assert.deepEqual(formProblems(form({ title: "[Pn] " })), []);
});

test("a field needs a known type, an id and a label", () => {
  const body = fields(3);
  assert.deepEqual(formProblems(form({ body: [body[0], { ...body[1], type: "checkboxes" }, body[2]] })), ["field f1 has type checkboxes"]);
  assert.deepEqual(formProblems(form({ body: [{ ...body[0], type: "textarea" }, body[1], body[2]] })), []);
  assert.deepEqual(formProblems(form({ body: [body[0], { type: "input", attributes: { label: "L" } }] })), ["a field has no id"]);
  assert.deepEqual(formProblems(form({ body: [body[0], { type: "input", id: "x" }] })), ["field x has no label"]);
  for (const id of ["a b", "\u0633\u0624\u0627\u0644", "caf\u00e9"]) assert.deepEqual(formProblems(form({ body: [body[0], field(id, { attributes: { label: "L" } })] })), [`field ${id} has an id that is not letters, digits, - and _`]);
});

test("a dropdown needs two or more distinct options", () => {
  const body = fields(2);
  const dropdown = (options) => form({ body: [...body, { type: "dropdown", id: "size", attributes: { label: "Size", options } }] });
  assert.deepEqual(formProblems(dropdown(["S", "M"])), []);
  assert.deepEqual(formProblems(dropdown(["S"])), ["field size needs two or more options"]);
  assert.deepEqual(formProblems(dropdown(undefined)), ["field size needs two or more options"]);
  assert.deepEqual(formProblems(dropdown(["S", " "])), ["field size needs two or more options"]);
  assert.deepEqual(formProblems(dropdown(["S", "M", "S", "S"])), ["field size repeats option S"]);
});

test("a required field that is pre-filled is a problem", () => {
  const withField = (extra) => form({ body: [field("x", { attributes: { label: "X", ...extra.attributes }, ...required }), field("y", { attributes: { label: "Y", ...extra.second } })] });
  assert.deepEqual(formProblems(withField({ attributes: { value: "- [ ] " } })), ["field x is required but pre-filled, so an untouched form passes"]);
  assert.deepEqual(formProblems(withField({ second: { value: "- [ ] " } })), []);
  assert.deepEqual(formProblems(withField({ attributes: { placeholder: "- [ ] " } })), []);
});

test("a repeated id or label is a problem", () => {
  const body = fields(3);
  assert.deepEqual(formProblems(form({ body: [body[0], { ...body[1], id: "f0" }, body[2]] })), ["id f0 is repeated"]);
  assert.deepEqual(formProblems(form({ body: [body[0], body[1], { ...body[2], attributes: { label: "F1" } }] })), ["label F1 is repeated"]);
});

test("the repository's forms pass and the output names each form's fields and labels", () => {
  const result = run([]);
  assert.equal(result.status, 0, result.stdout);
  assert.deepEqual(result.stdout.trimEnd().split("\n"), [
    "ok config.yml",
    "ok 00-bug-report.yml: 6 fields; labels type:bug, status:triage",
    "ok 01-idea.yml: 3 fields; labels type:feature, status:triage",
    "ok 02-question.yml: 2 fields; labels status:triage",
    "issue-forms-check: 4 files, 0 problems",
  ]);
});

test("--json prints the parsed files", () => {
  const result = run(["--json"]);
  assert.equal(result.status, 0);
  const parsed = JSON.parse(result.stdout);
  assert.deepEqual(Object.keys(parsed), FILES);
  assert.equal(parsed["config.yml"].blank_issues_enabled, false);
  assert.deepEqual(parsed["02-question.yml"].labels, ["status:triage"]);
});

test("a tab before a key of a form fails the run", () => {
  const dir = copyOfForms((copy) => {
    const file = path.join(copy, "00-bug-report.yml");
    fs.writeFileSync(file, `\t${fs.readFileSync(file, "utf8")}`);
  });
  const result = run(["--dir", dir]);
  assert.equal(result.status, 1, result.stdout);
  assert.match(result.stdout, /^PROBLEM 00-bug-report\.yml: 00-bug-report\.yml:1: the indentation holds a character that is not a space$/m);
  assert.match(result.stdout, /^issue-forms-check: 4 files, 1 problems$/m);
});

test("a missing form and a form outside the subset fail the run", () => {
  const dir = copyOfForms((copy) => {
    fs.rmSync(path.join(copy, "02-question.yml"));
    fs.appendFileSync(path.join(copy, "01-idea.yml"), "title: A sentence\n");
  });
  const result = run(["--dir", dir]);
  assert.equal(result.status, 1, result.stdout);
  assert.match(result.stdout, /^PROBLEM 02-question\.yml: missing$/m);
  assert.match(result.stdout, /^PROBLEM 01-idea\.yml: 01-idea\.yml:\d+: write the value as a double-quoted string$/m);
  assert.match(result.stdout, /^ok 00-bug-report\.yml: 6 fields; labels type:bug, status:triage$/m);
  assert.match(result.stdout, /^issue-forms-check: 4 files, 2 problems$/m);
});

test("a file the check does not read fails the run", () => {
  for (const name of ["03-other.yml", "03-other.yaml", "legacy.md", "CONFIG.yml"]) {
    let sameAsAFormFile = false;
    const dir = copyOfForms((copy) => {
      sameAsAFormFile = fs.existsSync(path.join(copy, name));
      if (!sameAsAFormFile) fs.writeFileSync(path.join(copy, name), 'name: "Other"\n');
    });
    if (sameAsAFormFile) continue;
    const result = run(["--dir", dir]);
    assert.equal(result.status, 1, `${name}\n${result.stdout}`);
    assert.ok(result.stdout.split("\n").includes(`PROBLEM ${name}: not one of the four files this check reads`), result.stdout);
    assert.match(result.stdout, /^issue-forms-check: 5 files, 1 problems$/m);
  }
});

test("a directory that does not exist reports every file as missing", () => {
  const result = run(["--dir", path.join(os.tmpdir(), "issue-forms-no-such-directory")]);
  assert.equal(result.status, 1);
  assert.equal(result.stdout.match(/^PROBLEM .*: missing$/gm).length, 4);
  assert.match(result.stdout, /^issue-forms-check: 4 files, 4 problems$/m);
});

test("--help prints the usage with the file list and an unknown option is a usage error", () => {
  const help = run(["--help"]);
  assert.equal(help.status, 0);
  assert.match(help.stdout, /^usage: node scripts\/ci\/issue-forms-check\.mjs/);
  for (const name of FILES) assert.ok(help.stdout.includes(name), name);
  const unknown = run(["--nope"]);
  assert.equal(unknown.status, 2);
  assert.match(unknown.stderr, /usage: node scripts\/ci\/issue-forms-check\.mjs/);
});

function problemsOf(file, text) {
  try {
    const parsed = parseForm(text, file);
    return file === "config.yml" ? configProblems(parsed) : formProblems(parsed, file);
  } catch (error) {
    return [error.message];
  }
}

const atTop = (line) => (text) => `${line}\n${text}`;
const atEnd = (line) => (text) => `${text}${line}\n`;
const firstQuoted = /^( *(?:- )?[a-z_]+): (".*")$/m;
const firstNested = /^ {4}[a-z_]+: .*$/m;
const value = (replacement) => (text) => text.replace(firstQuoted, (_, key) => `${key}: ${replacement}`);
const key = (replacement) => (text) => text.replace(/^[a-z_]+/, replacement);
const besideNested = (line) => (text) => text.replace(firstNested, (found) => `${found}\n    ${line}`);
const swap = (from, to) => (text) => text.replace(from, to);

const MALFORMED = [
  ["a tab before the first key", (text) => `\t${text}`],
  ["a tab as the indentation of a nested line", swap("\n  ", "\n\t")],
  ["a tab after the spaces of an indentation", swap("\n    ", "\n  \t  ")],
  ["a tab between a key and its value", swap(": ", ":\t")],
  ["a tab inside a string", swap(': "', ': "\t')],
  ["a tab at the end of a line", swap('"\n', '"\t\n')],
  ["an indentation of three spaces", swap("\n  - ", "\n   - ")],
  ["an indentation of five spaces", swap(firstNested, (found) => ` ${found}`)],
  ["a nested line two spaces deeper than its block", swap(firstNested, (found) => `  ${found}`)],
  ["a first line that is indented", (text) => `  ${text}`],
  ["a list at the indentation of its key", swap("\n  - ", "\n- ")],
  ["a no-break space as indentation", swap("\n  ", "\n\u00a0\u00a0")],
  ["an unquoted colon in a key", atTop('na:me: "x"')],
  ["a space in a key", atTop('my key: "x"')],
  ["a capital letter in a key", key("Name")],
  ["a digit in a key", atTop('name2: "x"')],
  ["a hyphen in a key", atTop('first-name: "x"')],
  ["a double-quoted key", key('"name"')],
  ["a single-quoted key", key("'name'")],
  ["a non-ASCII key", atTop('cl\u00e9: "x"')],
  ["an empty key", atTop(': "x"')],
  ["an empty quoted key", atTop('"": "x"')],
  ["a complex key", atTop('? "name"\n: "x"')],
  ["a merge key", atTop("<<: *a")],
  ["a key repeated at the top", (text) => text.replace(/^.*$/m, (found) => `${found}\n${found}`)],
  ["a key repeated at another depth", swap(firstNested, (found) => `${found}\n${found}`)],
  ["a key repeated one space deeper", swap(firstNested, (found) => `${found}\n ${found}`)],
  ["a key the forms do not use beside a nested key", besideNested('foo: "x"')],
  ...["on", "off", "yes", "no", "y", "n", "true", "false", "null"].map((word) => [`the key ${word} beside a nested key`, besideNested(`${word}: "x"`)]),
  ["the key null at the top", atTop('null: "x"')],
  ["the key on in place of a key that opens a block", swap(/^( *)[a-z_]+:$/m, (_, indent) => `${indent}on:`)],
  ["a key the forms do not use in place of a key that opens a block", swap(/^( *)[a-z_]+:$/m, (_, indent) => `${indent}foo:`)],
  ["the key on at the top", atTop('on: "x"')],
  ["an anchor", value('&a "x"')],
  ["an alias", value("*a")],
  ["a tag", value('!!str "x"')],
  ["a local tag", value('!x "x"')],
  ["a literal block scalar", value("|\n      text")],
  ["a folded block scalar", value(">\n      text")],
  ["an empty flow mapping", value("{}")],
  ["a flow mapping", value('{"a": "b"}')],
  ["an empty flow sequence", value("[]")],
  ["a flow sequence", value('["a"]')],
  ["a document start marker", atTop("---")],
  ["a document start marker at the end", atEnd("---")],
  ["a document end marker", atEnd("...")],
  ["a directive", atTop("%YAML 1.1")],
  ["a comment line", atTop("# note")],
  ["a comment after a value", swap(firstQuoted, (found) => `${found} # note`)],
  ["a space after a value", swap(firstQuoted, (found) => `${found} `)],
  ["a second value on a line", swap(firstQuoted, (found) => `${found} "y"`)],
  ["two spaces after a colon", swap(": ", ":  ")],
  ["no space after a colon", swap(': "', ':"')],
  ["a byte order mark", (text) => `\ufeff${text}`],
  ["one line that ends in CRLF", swap("\n", "\r\n")],
  ["a lone carriage return as a line end", swap("\n", "\r")],
  ["a carriage return inside a string", swap(': "', ': "\r')],
  ["a NUL inside a string", swap(': "', ': "\u0000')],
  ["U+0085 inside a string", swap(': "', ': "\u0085')],
  ["U+2028 inside a string", swap(': "', ': "\u2028')],
  ["a no-break space inside a string", swap(': "', ': "\u00a0')],
  ["a right-to-left override inside a string", swap(': "', ': "\u202e')],
  ["a string that continues on the next line", swap(': "', ': "\n  ')],
  ["a single-quoted value", value("'x'")],
  ["an unquoted sentence", value("plain words")],
  ["an unquoted word", value("word")],
  ["a number", value("12")],
  ["a null word", value("null")],
  ["a tilde", value("~")],
  ["an unquoted yes", value("yes")],
  ["a capitalised boolean", value("True")],
  ["a slash escape", value('"\\/"')],
  ["a hexadecimal escape", value('"\\x41"')],
  ["a Unicode escape", value('"\\u0041"')],
  ["a tab escape", value('"\\t"')],
  ["a list item with no value", swap(/^( *)- .*$/m, (_, indent) => `${indent}-`)],
  ["a list inside a list item", swap(/^( *)- /m, (_, indent) => `${indent}- - `)],
  ["a list item that opens a block", swap(/^( *)- .*$/m, (_, indent) => `${indent}- name:\n${indent}    label: "x"`)],
];

const CONFIG_WITH_LINK = 'blank_issues_enabled: false\ncontact_links:\n  - name: "Report"\n    url: "https://github.com/o/r/blob/main/SECURITY.md"\n    about: "Private."\n';
const original = (file) => (file === "config.yml" ? CONFIG_WITH_LINK : fs.readFileSync(path.join(FORMS_DIR, file), "utf8"));

test("the unchanged forms have no problem", () => {
  for (const file of FILES) assert.deepEqual(problemsOf(file, original(file)), [], file);
});

test("every malformed variant of every form is a problem", () => {
  assert.ok(MALFORMED.length >= 30, `${MALFORMED.length} variants`);
  assert.equal(new Set(MALFORMED.map(([name]) => name)).size, MALFORMED.length);
  const accepted = [];
  for (const file of FILES) {
    const text = original(file);
    for (const [name, change] of MALFORMED) {
      const changed = change(text);
      assert.notEqual(changed, text, `${name} does not change ${file}`);
      if (problemsOf(file, changed).length === 0) accepted.push(`${file}: ${name}`);
    }
  }
  assert.deepEqual(accepted, []);
});

test("a key the forms do not use is refused at every depth", () => {
  for (const word of ["on", "off", "yes", "no", "y", "n", "true", "false", "null", "foo", "a"]) {
    refused(`${word}: "x"\n`, new RegExp(`form\\.yml:1: key ${word} is not one the forms use`));
    refused(`${word}:\n  name: "x"\n`, new RegExp(`form\\.yml:1: key ${word} is not one the forms use`));
    refused(`body:\n  - type: "input"\n    attributes:\n      ${word}: "x"\n`, new RegExp(`form\\.yml:4: key ${word} is not one the forms use`));
    refused(`body:\n  - ${word}: "x"\n`, new RegExp(`form\\.yml:2: key ${word} is not one the forms use`));
    refused(`body:\n  - type: "a"\n    attributes:\n      options:\n        - ${word}: "x"\n`, new RegExp(`form\\.yml:5: key ${word} is not one the forms use`));
  }
});

test("the key on inside a field and the key null in the config fail the run", () => {
  const dir = copyOfForms((copy) => {
    const form = path.join(copy, "00-bug-report.yml");
    fs.writeFileSync(form, fs.readFileSync(form, "utf8").replace("    attributes:\n", '    attributes:\n      on: "x"\n'));
    const config = path.join(copy, "config.yml");
    fs.writeFileSync(config, `null: "x"\n${fs.readFileSync(config, "utf8")}`);
  });
  const result = run(["--dir", dir]);
  assert.equal(result.status, 1, result.stdout);
  assert.match(result.stdout, /^PROBLEM config\.yml: config\.yml:1: key null is not one the forms use$/m);
  assert.match(result.stdout, /^PROBLEM 00-bug-report\.yml: 00-bug-report\.yml:9: key on is not one the forms use$/m);
  assert.match(result.stdout, /^issue-forms-check: 4 files, 2 problems$/m);
});

test("a value is a double-quoted string of printable characters, true or false", () => {
  assert.deepEqual(parse('name: "a \\"b\\" \\\\ c\\nd ~!#[]{}"\nrequired: true\nvalue: false\n'), { name: 'a "b" \\ c\nd ~!#[]{}', required: true, value: false });
  for (const text of ["word", "yes-no", "first-site", "[]", '["a"]', '"\\t"', '"\\u00e9"', '"\\r"', '"\\b"', '"\u00a0"'])
    refused(`name: ${text}\n`, /form\.yml:1: /);
});

test("a string holds text of any language", () => {
  for (const text of ["caf\u00e9 \u00bfqu\u00e9?", "\u0627\u0643\u062a\u0628 \u0628\u0623\u064a \u0644\u063a\u0629\u060c \u0663", "\u4e2d\u6587", "\u0939\u093f\u0928\u094d\u0926\u0940", "\u{1f600}"])
    assert.deepEqual(parse(`name: "${text}"\n`), { name: text });
});

test("a block sits exactly two spaces deeper than its key, at most eight spaces deep", () => {
  refused('body:\n    name: "1"\n', /form\.yml:2: unexpected indentation/);
  refused('body:\n   name: "1"\n', /form\.yml:2: unexpected indentation/);
  refused('body:\n  - type: "a"\n      id: "b"\n', /form\.yml:3: unexpected indentation/);
  refused('body:\n  - attributes:\n', /form\.yml:2: key attributes has no value/);
  refused('body:\n  - attributes:\n      label: "x"\n', /form\.yml:2: key attributes has no value/);
  refused('body:\n  - type: "a"\n    attributes:\n      options:\n        - name: "y"\n          label: "z"\n', /form\.yml:6: unexpected indentation/);
  refused('body:\n  - type: "a"\n    attributes:\n       label: "z"\n', /form\.yml:4: unexpected indentation/);
  refused('          name: "1"\n', /form\.yml:1: unexpected indentation/);
  refused('- "x"\n', /form\.yml:1: unexpected indentation/);
  assert.deepEqual(parse('body:\n  - type: "a"\n    attributes:\n      options:\n        - "x"\n        - name: "y"\n'), {
    body: [{ type: "a", attributes: { options: ["x", { name: "y" }] } }],
  });
});

test("line ends are all LF or all CRLF", () => {
  assert.deepEqual(parse('name: "a"\r\ntitle: "b"\r\n'), { name: "a", title: "b" });
  refused('name: "a"\ntitle: "b"\r\n', /form\.yml:2: holds a tab, a control character or a character outside the subset/);
  refused('name: "a"\r\ntitle: "b"\n', /form\.yml:2: holds a tab, a control character or a character outside the subset/);
  refused('name: "a"\rtitle: "b"\n', /form\.yml:1: holds a tab, a control character or a character outside the subset/);
});
