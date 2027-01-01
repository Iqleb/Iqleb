#!/usr/bin/env node
import { spawnSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

export const REQUIRED_DEPENDS = ["libwebkit2gtk-4.1-0", "libgtk-3-0"];
export const COMMENT_KEYS = ["Comment", "Comment[ar]", "Comment[es]", "Comment[fr]"];

export function parseControl(text) {
  const fields = {};
  let last = null;
  for (const line of text.split("\n")) {
    if (/^\s/.test(line) && last) fields[last] += `\n${line.trim()}`;
    else {
      const match = /^([A-Za-z][\w-]*):\s*(.*)$/.exec(line);
      if (match) fields[(last = match[1])] = match[2].trim();
    }
  }
  return fields;
}

export function controlProblems(fields, version) {
  const problems = [];
  if (!fields.Package) problems.push("the control file has no Package");
  if (fields.Version !== version) problems.push(`Version is ${fields.Version ?? "missing"}, not the workspace version ${version}`);
  if (fields.Architecture !== "amd64") problems.push(`Architecture is ${fields.Architecture ?? "missing"}, not amd64`);
  const depends = (fields.Depends ?? "").split(",").map((entry) => entry.trim().split(/[\s(]/)[0]);
  for (const name of REQUIRED_DEPENDS) {
    if (!depends.includes(name)) problems.push(`Depends does not name ${name}: ${fields.Depends ?? "no Depends line"}`);
  }
  return problems;
}

export function parseDesktopEntry(text) {
  const entry = {};
  let inEntry = false;
  for (const line of text.split(/\r?\n/)) {
    if (/^\[.*\]$/.test(line)) inEntry = line === "[Desktop Entry]";
    else if (inEntry && line && !line.startsWith("#")) {
      const at = line.indexOf("=");
      if (at > 0) entry[line.slice(0, at).trim()] = line.slice(at + 1).trim();
    }
  }
  return entry;
}

export function desktopProblems(entry, template) {
  const problems = [];
  if (!/\s%F$/.test(entry.Exec ?? "")) problems.push(`Exec does not take file arguments (%F): ${entry.Exec ?? "missing"}`);
  if (!entry.Categories) problems.push("Categories is missing");
  if (entry.MimeType !== template.MimeType) problems.push("MimeType differs from the generated template's list");
  for (const key of COMMENT_KEYS) {
    if (!entry[key]) problems.push(`${key} is missing`);
    else if (entry[key] !== template[key]) problems.push(`${key} is "${entry[key]}", not the template's "${template[key]}"`);
  }
  for (const [key, value] of Object.entries(entry)) {
    if (value.includes("{{")) problems.push(`${key} keeps an unfilled template variable: ${value}`);
  }
  return problems;
}

function option(argv, name) {
  const at = argv.indexOf(name);
  if (at < 0 || !argv[at + 1]) throw new Error(`${name} <value> is required`);
  return argv[at + 1];
}

function main(argv) {
  const deb = option(argv, "--deb");
  const payload = option(argv, "--payload");
  const version = option(argv, "--version");
  const template = parseDesktopEntry(fs.readFileSync(option(argv, "--template"), "utf8"));
  const control = spawnSync("dpkg-deb", ["-f", deb], { encoding: "utf8", stdio: ["ignore", "pipe", "pipe"] });
  if (control.status !== 0) throw new Error(`dpkg-deb -f ${deb} failed: ${control.stderr.trim()}`);
  const fields = parseControl(control.stdout);
  const applications = path.join(payload, "usr", "share", "applications");
  const entries = fs.existsSync(applications) ? fs.readdirSync(applications).filter((name) => name.endsWith(".desktop")) : [];
  const problems = controlProblems(fields, version);
  if (entries.length !== 1) problems.push(`expected one usr/share/applications/*.desktop, found ${entries.length}`);
  else problems.push(...desktopProblems(parseDesktopEntry(fs.readFileSync(path.join(applications, entries[0]), "utf8")), template));
  for (const problem of problems) console.error(`deb-checks: ${problem}`);
  if (problems.length) return 1;
  console.log(`deb-checks: ${fields.Package} ${fields.Version} ${fields.Architecture}; Depends: ${fields.Depends}`);
  console.log(`deb-checks: ${entries[0]} opens files (%F), lists ${template.MimeType.split(";").filter(Boolean).length} MIME types and a Comment in en, ar, es, fr`);
  return 0;
}

if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  try {
    process.exitCode = main(process.argv.slice(2));
  } catch (error) {
    console.error(`deb-checks: ${error.message}`);
    process.exitCode = 2;
  }
}
