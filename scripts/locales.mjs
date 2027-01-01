#!/usr/bin/env node
import { existsSync, readFileSync, readdirSync, writeFileSync } from "node:fs";
import path from "node:path";
import { pathToFileURL } from "node:url";

const USAGE = `usage: node scripts/locales.mjs get <key>...
       node scripts/locales.mjs set <key> <language> <text> [--file <file>]
       node scripts/locales.mjs missing

Reads and writes single interface strings under src/locales, so that no locale
file has to be opened whole. A <key> that ends in * matches every key with that
start. set needs --file, such as stage or reasons/pdf, only for a key that
English does not have yet. missing lists each key that a language lacks and
exits 1 when there is one.
`;
const ROOT = path.resolve(import.meta.dirname, "../src/locales");
const NOT_MESSAGES = new Set(["meta", "checks"]);
const INVISIBLE = /[\p{Cf}\u00a0\u202f]/gu;

export function serialize(messages) {
  return `${JSON.stringify(messages, null, 2).replace(INVISIBLE, (char) => `\\u${char.charCodeAt(0).toString(16).padStart(4, "0")}`)}\n`;
}

export function languages(root = ROOT) {
  return readdirSync(root, { withFileTypes: true })
    .filter((entry) => entry.isDirectory())
    .map((entry) => entry.name)
    .sort((a, b) => Number(b === "en") - Number(a === "en") || (a < b ? -1 : 1));
}

export function readFile(root, language, file) {
  const target = path.join(root, language, `${file}.json`);
  return existsSync(target) ? JSON.parse(readFileSync(target, "utf8")) : {};
}

export function readLanguage(root, language) {
  const folder = path.join(root, language);
  if (!existsSync(folder)) return {};
  return Object.fromEntries(
    readdirSync(folder, { recursive: true })
      .filter((name) => name.endsWith(".json"))
      .map((name) => name.slice(0, -5).replaceAll("\\", "/"))
      .filter((file) => !NOT_MESSAGES.has(file))
      .sort()
      .map((file) => [file, readFile(root, language, file)]),
  );
}

function fileOf(files, key) {
  return Object.keys(files).find((file) => Object.hasOwn(files[file], key));
}

export function get(root, pattern) {
  const matches = pattern.endsWith("*") ? (key) => key.startsWith(pattern.slice(0, -1)) : (key) => key === pattern;
  const tables = languages(root).map((language) => [language, readLanguage(root, language)]);
  return Object.entries(tables[0][1]).flatMap(([file, messages]) =>
    Object.keys(messages)
      .filter(matches)
      .map((key) => ({ key, file, texts: Object.fromEntries(tables.map(([language, files]) => [language, files[file]?.[key] ?? null])) })),
  );
}

export function set(root, key, language, text, newFile) {
  if (!languages(root).includes(language)) throw new Error(`no language ${language} under src/locales`);
  const english = readLanguage(root, "en");
  const file = fileOf(english, key) ?? (language === "en" ? newFile : undefined);
  if (!file) throw new Error(`English has no ${key}; add it first with: set ${key} en <text> --file <file>`);
  if (!english[file]) throw new Error(`no file ${file} in src/locales/en`);
  const messages = { ...readFile(root, language, file), [key]: text };
  const order = Object.keys({ ...english[file], [key]: text });
  const ordered = Object.fromEntries(order.filter((name) => Object.hasOwn(messages, name)).map((name) => [name, messages[name]]));
  writeFileSync(path.join(root, language, `${file}.json`), serialize(ordered));
  return file;
}

export function missing(root) {
  const english = readLanguage(root, "en");
  return languages(root).slice(1).flatMap((language) => {
    const files = readLanguage(root, language);
    return Object.entries(english).flatMap(([file, messages]) =>
      Object.keys(messages)
        .filter((key) => !Object.hasOwn(files[file] ?? {}, key))
        .map((key) => ({ language, file, key })),
    );
  });
}

function main([command, ...args]) {
  if (command === "get" && args.length) {
    const found = args.flatMap((pattern) => get(ROOT, pattern));
    for (const { key, file, texts } of found) {
      console.log(`${key} (${file})`);
      for (const [language, text] of Object.entries(texts)) console.log(`  ${language}: ${text === null ? "MISSING" : JSON.stringify(text)}`);
    }
    return found.length ? 0 : 1;
  }
  if (command === "set" && (args.length === 3 || (args.length === 5 && args[3] === "--file"))) {
    const [key, language, text, , file] = args;
    console.log(`src/locales/${language}/${set(ROOT, key, language, text, file)}.json`);
    return 0;
  }
  if (command === "missing" && !args.length) {
    const gaps = missing(ROOT);
    for (const { language, file, key } of gaps) console.log(`${language} ${file} ${key}`);
    return gaps.length ? 1 : 0;
  }
  process.stderr.write(USAGE);
  return 2;
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  try {
    process.exitCode = main(process.argv.slice(2));
  } catch (error) {
    console.error(error.message);
    process.exitCode = 1;
  }
}
