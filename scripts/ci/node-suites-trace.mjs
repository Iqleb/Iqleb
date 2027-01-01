import childProcess from "node:child_process";
import fs from "node:fs";
import { registerHooks, syncBuiltinESMExports } from "node:module";
import path from "node:path";
import { fileURLToPath } from "node:url";

const root = path.resolve(process.env.IQLEB_TRACE_ROOT);
const suite = (process.env.IQLEB_TRACE_SUITE ??= path.relative(root, process.argv[1] ?? "").split(path.sep).join("/"));
const target = path.join(process.env.IQLEB_TRACE_DIR, encodeURIComponent(suite));
const { appendFileSync } = fs;
const seen = new Set();
const text = (value) => (value instanceof URL ? fileURLToPath(value) : String(value));

function record(value) {
  if (typeof value === "number" || value === undefined) return;
  const file = path.relative(root, path.resolve(text(value))).split(path.sep).join("/");
  if (!file || file.startsWith("../") || path.isAbsolute(file) || seen.has(file)) return;
  seen.add(file);
  appendFileSync(target, `${file}\n`);
}

function wrap(owner, name, before) {
  const original = owner[name];
  owner[name] = Object.assign(function (...args) {
    before(...args);
    return original.apply(this, args);
  }, original);
}

for (const name of ["accessSync", "access", "readFileSync", "readFile", "openSync", "open", "createReadStream", "copyFileSync", "copyFile", "cpSync", "existsSync", "readdirSync", "readdir", "realpathSync", "statSync", "stat", "lstatSync", "lstat"]) wrap(fs, name, record);
for (const name of ["readFile", "open", "copyFile", "cp", "readdir", "realpath", "stat", "lstat", "access"]) wrap(fs.promises, name, record);
for (const name of ["spawn", "spawnSync", "execFile", "execFileSync"]) {
  wrap(childProcess, name, (command, args, options) => {
    const given = Array.isArray(args) ? args : [];
    const cwd = text((Array.isArray(args) ? options : args)?.cwd ?? process.cwd());
    for (const arg of given) if (typeof arg === "string" && !arg.includes("\0")) record(path.resolve(cwd, arg));
  });
}
syncBuiltinESMExports();
registerHooks({
  load(url, context, next) {
    if (url.startsWith("file:")) record(new URL(url));
    return next(url, context);
  },
});
