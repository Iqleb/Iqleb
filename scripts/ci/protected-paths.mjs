import { generatedFileSources, protectedFileReason } from "../../.agents/policy/changed-files.mjs";

const RELEASE_ENV = "IQLEB_RELEASE_COMMIT";
const ZERO_SHA = /^0+$/;
const RELEASE_STAMPED = "website/data/formats.json";
const ADVISORY_RECORD = ".agents/policy/advisory-lock-updates.txt";
const ADVISORY_LINE = /^(RUSTSEC-\d{4}-\d{4}|GHSA(-[23456789cfghjmpqrvwx]{4}){3}|CVE-\d{4}-\d{4,})\s+(\S+)\s+(\S+)\s+#\d+$/;
const LOCK_STRING = /^"([^"\\]*)"$/;
const LOCK_FIELDS = ["name", "version", "source", "checksum"];
const DEPENDENCY_SECTION = /(^|\.)(dependencies|dev-dependencies|build-dependencies)(\.|$)|^(patch|replace)(\.|$)/;

function rawEntries(git, args) {
  const tokens = git(["diff", "--raw", "--no-abbrev", "-z", "--no-renames", ...args]).split("\0");
  const entries = new Map();
  for (let i = 0; i + 1 < tokens.length; i += 2) {
    const [, , oldSha, newSha] = tokens[i].trim().split(/\s+/);
    entries.set(tokens[i + 1], { oldSha, newSha });
  }
  return entries;
}

function changedEntries(git, base) {
  if (base) {
    const entries = rawEntries(git, [`${base}...HEAD`]);
    return { entries, sourceEntries: entries, results: [entries], parents: [] };
  }
  const staged = rawEntries(git, ["--cached"]);
  let mergeHead;
  try {
    mergeHead = git(["rev-parse", "-q", "--verify", "MERGE_HEAD"]).trim();
  } catch {
    return { entries: staged, sourceEntries: staged, results: [staged], parents: [] };
  }
  const againstOther = rawEntries(git, ["--cached", mergeHead]);
  const mergeBase = git(["merge-base", "HEAD", mergeHead]).trim();
  return {
    entries: new Map([...staged].filter(([file]) => againstOther.has(file))),
    sourceEntries: new Map([...againstOther, ...staged]),
    results: [staged, againstOther],
    parents: ["HEAD", mergeHead].map((parent) => rawEntries(git, [mergeBase, parent])),
  };
}

function blobText(git, sha) {
  return ZERO_SHA.test(sha) ? "" : git(["cat-file", "blob", sha]);
}

function dependencyLines(text) {
  let section = "";
  const lines = [];
  for (const raw of text.split("\n")) {
    const line = raw.trim();
    if (!line || line.startsWith("#")) continue;
    const header = /^\[+\s*([^\]]*?)\s*\]+$/.exec(line);
    if (header) {
      section = header[1];
    } else if (DEPENDENCY_SECTION.test(section)) {
      lines.push(`${section}\t${line}`);
    }
  }
  return lines.sort().join("\n");
}

function dependencyFiles(git, entries) {
  const files = [];
  for (const [file, { oldSha, newSha }] of entries) {
    if (file.split("/").pop() !== "Cargo.toml" || oldSha === newSha) continue;
    if (dependencyLines(blobText(git, oldSha)) !== dependencyLines(blobText(git, newSha))) files.push(file);
  }
  return files;
}

function readLock(text) {
  const preamble = [];
  const packages = [];
  let current;
  let list;
  for (const line of text.replace(/\r\n/g, "\n").split("\n")) {
    if (list) {
      const item = /^ ("[^"\\]*"),$/.exec(line);
      if (item) list.push(item[1]);
      else if (line === "]") list = undefined;
      else return null;
      continue;
    }
    if (line === "") continue;
    if (line === "[[package]]") {
      current = new Map();
      packages.push(current);
      continue;
    }
    if (!current && (line.startsWith("#") || /^version = [0-9]+$/.test(line))) {
      preamble.push(line);
      continue;
    }
    const field = /^([a-z]+) = (.*)$/.exec(line);
    if (!current || !field || current.has(field[1])) return null;
    const [, key, value] = field;
    if (key === "dependencies" && value === "[") current.set(key, (list = []));
    else if (LOCK_FIELDS.includes(key) && LOCK_STRING.test(value)) current.set(key, value);
    else return null;
  }
  if (list || packages.some((entry) => !entry.has("name") || !entry.has("version"))) return null;
  const entries = new Map();
  for (const entry of packages) {
    const key = `${LOCK_STRING.exec(entry.get("name"))[1]} ${LOCK_STRING.exec(entry.get("version"))[1]}`;
    if (entries.has(key)) return null;
    entries.set(key, entry);
  }
  return { preamble: preamble.join("\n"), entries };
}

const crateOf = (key) => key.split(" ")[0];

function pairBumps(before, after) {
  const removed = [...before.keys()].filter((key) => !after.has(key));
  const bumped = [...after.keys()].filter((key) => !before.has(key));
  const byCrate = (a, b) => (crateOf(a) < crateOf(b) ? -1 : crateOf(a) > crateOf(b) ? 1 : 0);
  removed.sort(byCrate);
  bumped.sort(byCrate);
  if (!bumped.length || removed.length !== bumped.length || removed.some((key, i) => crateOf(key) !== crateOf(bumped[i]))) return null;
  return new Map(removed.map((key, i) => [key, bumped[i]]));
}

const fromRegistry = (entry) => /^"registry\+/.test(entry.get("source") ?? "") && /^"[0-9a-f]{64}"$/.test(entry.get("checksum") ?? "");

function addedRecordLines(git, entries) {
  const entry = entries.get(ADVISORY_RECORD);
  if (!entry) return [];
  const old = new Set(blobText(git, entry.oldSha).split("\n").map((line) => line.trim()));
  return blobText(git, entry.newSha)
    .split("\n")
    .map((line) => line.trim())
    .filter((line) => line && !line.startsWith("#") && !old.has(line));
}

function advisoryRecordCovers(git, entries, { oldSha, newSha }) {
  const lines = addedRecordLines(git, entries).map((line) => ADVISORY_LINE.exec(line));
  if (!lines.length || lines.some((match) => !match) || ZERO_SHA.test(newSha)) return false;
  const named = new Set(lines.map((match) => `${match[3]} ${match[4]}`));
  const before = readLock(blobText(git, oldSha));
  const after = readLock(blobText(git, newSha));
  if (!before || !after || before.preamble !== after.preamble) return false;
  const pairs = pairBumps(before.entries, after.entries);
  if (!pairs) return false;
  for (const [old, bumped] of pairs) {
    const [from, to] = [before.entries.get(old), after.entries.get(bumped)];
    if (!named.has(bumped) || !fromRegistry(to) || from.get("source") !== to.get("source")) return false;
  }
  const dependency = (quoted) => (pairs.has(quoted.slice(1, -1)) ? `"${pairs.get(quoted.slice(1, -1))}"` : quoted);
  const repointed = (entry) =>
    JSON.stringify([...entry].map(([key, value]) => [key, key === "dependencies" ? value.map(dependency) : value]));
  return [...before.entries].every(([key, entry]) => pairs.has(key) || repointed(entry) === JSON.stringify([...after.entries.get(key)]));
}

export function protectedOffenders(git, base) {
  const { entries, sourceEntries, results, parents } = changedEntries(git, base);
  const release = process.env[RELEASE_ENV] === "1";
  const [changed, ...others] = results.map((result) => dependencyFiles(git, result));
  const dependencyChange = changed.some((file) => others.every((other) => other.includes(file)));
  const parentChanges = parents.map((parent) => dependencyFiles(git, parent).length > 0);
  const mergesLocks = (file) =>
    parentChanges.includes(true) && parents.every((parent, side) => parentChanges[side] || parent.has(file));
  const found = [];
  const waived = [];
  for (const [file, { oldSha, newSha }] of entries) {
    const reason = protectedFileReason(file);
    const name = file.split("/").pop().toLowerCase();
    if (!reason) continue;
    if (name === "changelog.md" || name === "cargo.lock") {
      if (release) {
        waived.push(file);
      } else if (name === "changelog.md") {
        found.push(`${file}: ${reason} A release commit sets ${RELEASE_ENV}=1 (docs/engineering/releases.md).`);
      } else if (!dependencyChange && !mergesLocks(file) && !advisoryRecordCovers(git, entries, entries.get(file))) {
        found.push(
          `${file}: ${reason} It may change only together with a dependency change in a Cargo.toml, or as a lock-only advisory fix whose every bumped package and version a line added to ${ADVISORY_RECORD} names (docs/engineering/dependency-policy.md); otherwise stop and ask.`,
        );
      }
      continue;
    }
    const sources = generatedFileSources(file);
    if (!sources.length) continue;
    if (release && file === RELEASE_STAMPED) {
      waived.push(file);
      continue;
    }
    const sourceChanged = sources.some((source) =>
      source.endsWith("/")
        ? [...sourceEntries].some(([name, entry]) => name.startsWith(source) && entry.oldSha !== entry.newSha)
        : sourceEntries.has(source) && sourceEntries.get(source).oldSha !== sourceEntries.get(source).newSha,
    );
    if (!sourceChanged) {
      found.push(`${file}: ${reason} Change ${sources.join(" or ")} in the same commit and regenerate.`);
    }
  }
  if (waived.length) {
    process.stderr.write(`PROTECTED PATHS: ${RELEASE_ENV}=1 allows ${waived.join(", ")}\n`);
  }
  return found;
}
