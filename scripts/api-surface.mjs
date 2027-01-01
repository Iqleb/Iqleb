import fs from "node:fs";
import { parseArgs } from "node:util";

const USAGE = `usage: node scripts/api-surface.mjs <rustdoc.json> [--tags <list.tsv>]
       [--toolchain <text>] [--out <list.tsv>] [--check <list.tsv>] [--preview <rustdoc.json>]
       [--closure | --mentioned]

Reads the rustdoc JSON of iqleb-core and prints one tab-separated line per
public item reachable from the crate root: path, kind, tag, doc-hidden, cfg,
source, members and traits. The tag of a path is copied from --tags, and a new
path is tagged "untagged". With --closure it prints instead every type that a
keep-tagged item mentions in a field or a signature and that no keep-tagged
path names. With --mentioned it prints every path that a field or a signature
of some other public item mentions.

The first line of the list records the rustdoc JSON format_version and the
--toolchain text. --out writes the list to a file, which may be the --tags
file. --check regenerates the list with the tags and the toolchain text of the
given file and compares: exit 0 when equal, 1 with the differing lines when
not, 3 when the file was made with another format_version. --preview names
the rustdoc JSON of the crate built with default features: --check then also
fails when a path of that JSON is not tagged "keep" in the list, or a path
tagged "keep" is missing from it.`;

const { values, positionals } = parseArgs({
  allowPositionals: true,
  options: {
    tags: { type: "string" },
    toolchain: { type: "string", default: "toolchain not recorded" },
    out: { type: "string" },
    check: { type: "string" },
    preview: { type: "string" },
    closure: { type: "boolean", default: false },
    mentioned: { type: "boolean", default: false },
  },
});
if (positionals.length !== 1 || (values.preview && !values.check)) {
  console.error(USAGE);
  process.exit(2);
}

const doc = JSON.parse(fs.readFileSync(positionals[0], "utf8"));
const kindOf = (item) => Object.keys(item.inner)[0];
const attrText = (item) => JSON.stringify(item.attrs ?? []);
const hiddenOf = (item) => (attrText(item).includes("doc(hidden)") ? "doc-hidden" : "-");
const cfgOf = (item) => (attrText(item).includes("CfgTrace") ? "cfg" : "-");

const tags = new Map();
const tagFile = values.tags ?? values.check;
if (tagFile) {
  for (const line of fs.readFileSync(tagFile, "utf8").split("\n")) {
    const cells = line.split("\t");
    if (cells.length >= 3 && cells[0] !== "path") tags.set(cells[0], cells[2]);
  }
}

function surface({ root, index, paths }) {
  function membersOf(item) {
    const kind = kindOf(item);
    const inner = item.inner[kind];
    const names = (ids) => ids.filter((id) => id != null).map((id) => index[id]).filter(Boolean);
    if (kind === "enum") return names(inner.variants).map((v) => v.name).join(",");
    if (kind === "trait") return names(inner.items).map((v) => v.name).join(",");
    if (kind === "struct") {
      const shape = inner.kind;
      if (shape.plain) return names(shape.plain.fields).filter((f) => f.visibility === "public").map((f) => f.name).join(",");
      if (shape.tuple) return `tuple:${names(shape.tuple).filter((f) => f.visibility === "public").length}`;
    }
    return "";
  }

  function traitsOf(item) {
    const kind = kindOf(item);
    if (kind !== "struct" && kind !== "enum") return "";
    const found = new Set();
    for (const implId of item.inner[kind].impls) {
      const impl = index[implId].inner.impl;
      if (impl.is_synthetic || impl.blanket_impl || !impl.trait) continue;
      found.add(impl.trait.path.split("::").pop());
    }
    return [...found].sort().join(",");
  }

  const rows = new Map();
  const idPaths = new Map();
  const seenModules = new Set();

  function record(path, item, kindLabel, source, hidden, cfg) {
    rows.set(path, {
      path,
      kind: kindLabel,
      hidden,
      cfg,
      source,
      members: item ? membersOf(item) : "",
      traits: item ? traitsOf(item) : "",
    });
  }

  function walkModule(id, prefix) {
    const key = `${id}@${prefix}`;
    if (seenModules.has(key)) return;
    seenModules.add(key);
    for (const childId of index[id].inner.module.items) visit(childId, prefix);
  }

  function visit(id, prefix) {
    const item = index[id];
    if (!item) return;
    const kind = kindOf(item);
    if (kind === "use") {
      const use = item.inner.use;
      if (use.is_glob) {
        record(`${prefix}::*`, null, "glob-reexport", use.source, hiddenOf(item), cfgOf(item));
        return;
      }
      const path = `${prefix}::${use.name}`;
      const target = use.id == null ? null : index[use.id];
      if (!target) {
        const external = use.id == null ? null : paths[use.id];
        const kindLabel = external ? external.kind : "external";
        record(path, null, kindLabel, external ? external.path.join("::") : use.source, hiddenOf(item), cfgOf(item));
        return;
      }
      const hidden = hiddenOf(item) === "doc-hidden" || hiddenOf(target) === "doc-hidden" ? "doc-hidden" : "-";
      const cfg = cfgOf(item) === "cfg" || cfgOf(target) === "cfg" ? "cfg" : "-";
      record(path, target, kindOf(target), use.source, hidden, cfg);
      if (!idPaths.has(use.id)) idPaths.set(use.id, []);
      idPaths.get(use.id).push(path);
      if (kindOf(target) === "module") walkModule(use.id, path);
      return;
    }
    if (item.visibility !== "public" || !item.name) return;
    const path = `${prefix}::${item.name}`;
    record(path, item, kind, "defined", hiddenOf(item), cfgOf(item));
    if (!idPaths.has(id)) idPaths.set(id, []);
    idPaths.get(id).push(path);
    if (kind === "module") walkModule(id, path);
  }

  walkModule(root, "iqleb_core");
  return { rows, idPaths };
}

const { index, paths } = doc;
const { rows, idPaths } = surface(doc);

function typeIds(node, out) {
  if (Array.isArray(node)) {
    for (const entry of node) typeIds(entry, out);
  } else if (node && typeof node === "object") {
    if (node.resolved_path && node.resolved_path.id != null) out.add(node.resolved_path.id);
    for (const value of Object.values(node)) typeIds(value, out);
  }
}

function mentioned(item, out, depth = 0) {
  const kind = kindOf(item);
  const inner = item.inner[kind];
  const member = (ids, all = false) => {
    for (const id of ids.filter((x) => x != null)) {
      const child = index[id];
      if (child && depth < 4 && (all || child.visibility === "public" || kindOf(child) === "variant")) mentioned(child, out, depth + 1);
    }
  };
  if (kind === "function") typeIds(inner.sig, out);
  else if (kind === "struct_field") typeIds(inner, out);
  else if (kind === "type_alias") typeIds(inner.type, out);
  else if (kind === "constant") typeIds(inner, out);
  else if (kind === "struct") {
    if (inner.kind.plain) member(inner.kind.plain.fields);
    if (inner.kind.tuple) member(inner.kind.tuple);
    for (const implId of inner.impls) {
      const impl = index[implId].inner.impl;
      if (impl.is_synthetic || impl.blanket_impl || impl.trait) continue;
      for (const m of impl.items) {
        const child = index[m];
        if (child && child.visibility === "public" && kindOf(child) === "function") typeIds(child.inner.function.sig, out);
      }
    }
  } else if (kind === "enum") member(inner.variants);
  else if (kind === "variant") {
    if (inner.kind.tuple) member(inner.kind.tuple, true);
    if (inner.kind.struct) member(inner.kind.struct.fields, true);
  }
}

if (values.mentioned) {
  const named = new Set();
  for (const id of idPaths.keys()) {
    const out = new Set();
    if (index[id]) mentioned(index[id], out);
    for (const target of out) if (target !== id) for (const path of idPaths.get(target) ?? []) named.add(path);
  }
  console.log([...named].sort().join("\n"));
  process.exit(0);
}

if (values.closure) {
  const sourceIds = new Map();
  for (const row of rows.values()) if (row.source !== "defined") sourceIds.set(row.source, row.path);
  const keepPaths = new Set([...rows.keys()].filter((p) => tags.get(p) === "keep"));
  const queue = [];
  const reached = new Map();
  const enqueue = (id, via) => {
    if (reached.has(id)) return;
    reached.set(id, via);
    queue.push(id);
  };
  for (const [id, list] of idPaths) if (list.some((p) => keepPaths.has(p))) enqueue(id, null);
  while (queue.length) {
    const id = queue.shift();
    const out = new Set();
    if (index[id]) mentioned(index[id], out);
    for (const target of out) {
      const external = !index[target] ? paths[target] : null;
      if (external && ["std", "core", "alloc"].includes(external.path[0])) continue;
      enqueue(target, id);
    }
  }
  const lines = [];
  for (const [id, via] of reached) {
    if (via === null) continue;
    const external = !index[id] ? paths[id] : null;
    const names = idPaths.get(id) ?? (external ? [sourceIds.get(external.path.join("::"))].filter(Boolean) : []);
    const label = names.length ? names.join(" | ") : `${(paths[id] ?? { path: [id] }).path.join("::")} (not nameable)`;
    if (names.length && names.every((p) => keepPaths.has(p))) continue;
    lines.push(`${label}\t${idPaths.get(via)?.[0] ?? paths[via]?.path.join("::") ?? via}`);
  }
  console.log(`keep-tagged paths: ${keepPaths.size}`);
  console.log(lines.sort().join("\n"));
  process.exit(0);
}

const FORMAT_MARK = "# rustdoc JSON format_version ";
const header = ["path", "kind", "tag", "doc-hidden", "cfg", "source", "members", "traits"].join("\t");
const body = [...rows.values()]
  .sort((a, b) => (a.path < b.path ? -1 : a.path > b.path ? 1 : 0))
  .map((row) => [row.path, row.kind, tags.get(row.path) ?? "untagged", row.hidden, row.cfg, row.source, row.members || "-", row.traits || "-"].join("\t"));
const render = (first) => `${[first, header, ...body].join("\n")}\n`;

if (values.check) {
  const committed = fs.readFileSync(values.check, "utf8");
  const first = committed.split("\n", 1)[0];
  if (!first.startsWith(`${FORMAT_MARK}${doc.format_version},`)) {
    console.error(`api-surface: ${values.check} starts with "${first}" and this rustdoc JSON has format_version ${doc.format_version}; regenerate the list with --out`);
    process.exit(3);
  }
  const fresh = render(first);
  let failed = false;
  if (fresh !== committed) {
    const old = new Set(committed.split("\n"));
    const now = new Set(fresh.split("\n"));
    for (const line of old) if (!now.has(line)) console.log(`- ${line}`);
    for (const line of now) if (!old.has(line)) console.log(`+ ${line}`);
    console.error(`api-surface: ${values.check} differs from the public surface; regenerate it with --out and tag the new paths`);
    failed = true;
  }
  let preview = "";
  if (values.preview) {
    const previewDoc = JSON.parse(fs.readFileSync(values.preview, "utf8"));
    if (previewDoc.format_version !== doc.format_version) {
      console.error(`api-surface: ${values.preview} has format_version ${previewDoc.format_version} and ${positionals[0]} has ${doc.format_version}; build both with one toolchain`);
      process.exit(3);
    }
    const reachable = new Set(surface(previewDoc).rows.keys());
    const kept = new Set([...tags].filter(([, tag]) => tag === "keep").map(([path]) => path));
    const exposed = [...reachable].filter((path) => !kept.has(path)).sort();
    const missing = [...kept].filter((path) => !reachable.has(path)).sort();
    for (const path of exposed) console.log(`+ ${path} is reachable with default features and is not tagged keep`);
    for (const path of missing) console.log(`- ${path} is tagged keep and is not reachable with default features`);
    if (exposed.length || missing.length) {
      console.error(`api-surface: the default-features surface differs from the keep-tagged paths of ${values.check}`);
      failed = true;
    }
    preview = `, ${reachable.size} with default features`;
  }
  if (failed) process.exit(1);
  console.log(`api-surface: ok (${body.length} paths${preview})`);
  process.exit(0);
}

const text = render(`${FORMAT_MARK}${doc.format_version}, ${values.toolchain}`);
if (values.out) fs.writeFileSync(values.out, text);
else process.stdout.write(text);
