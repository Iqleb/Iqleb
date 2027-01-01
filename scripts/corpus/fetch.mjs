import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { pathToFileURL } from "node:url";
import { parseArgs } from "node:util";
import { MANIFEST, RAW_BASE, cachePath, curlDownload, defaultCache, entries, insideRepo, pool, rawUrl, readManifest, selectSources, sha256 } from "./lib.mjs";

const USAGE = `usage: node scripts/corpus/fetch.mjs [options]

Downloads the files pinned in scripts/corpus/manifest.json into a cache outside
the repository and refuses any file whose SHA-256 differs from the manifest.

  --cache <dir>      cache directory (default: $IQLEB_CORPUS_CACHE, else the user cache dir)
  --source <id>      only this source (repeatable)
  --jobs <n>         parallel downloads (default 8)
  --verify           hash the cache against the manifest, download nothing
  --list             print sources, commits, licences, file counts and sizes
  --manifest <file>  manifest to use (default: scripts/corpus/manifest.json)
  --pin <draft>      write a manifest from a draft listing repo, commit and paths: every
                     file is downloaded twice and must hash the same; needs --out <file>
  --out <file>       where --pin writes the manifest`;

export async function fetchCorpus({ manifest, cache, ids, base = RAW_BASE, download = curlDownload, jobs = 8, verifyOnly = false }) {
  const summary = { cached: 0, fetched: 0, failures: [] };
  await pool(entries(manifest, ids), jobs, async (entry) => {
    const destination = cachePath(cache, entry);
    const current = fs.existsSync(destination) ? sha256(fs.readFileSync(destination)) : null;
    if (current === entry.sha256) {
      summary.cached++;
      return;
    }
    if (verifyOnly) {
      summary.failures.push(`${entry.id}: ${current === null ? "missing" : `sha256 ${current} differs from pinned ${entry.sha256}`}`);
      return;
    }
    const source = manifest.sources.find((candidate) => candidate.id === entry.source);
    const partial = `${destination}.part`;
    fs.mkdirSync(path.dirname(destination), { recursive: true });
    try {
      await download(rawUrl(base, source.repo, source.commit, entry.path), partial);
      const actual = sha256(fs.readFileSync(partial));
      if (actual !== entry.sha256) throw new Error(`sha256 ${actual} differs from pinned ${entry.sha256}`);
      fs.renameSync(partial, destination);
      summary.fetched++;
    } catch (error) {
      fs.rmSync(partial, { force: true });
      fs.rmSync(destination, { force: true });
      summary.failures.push(`${entry.id}: ${error.message}`);
    }
  });
  return summary;
}

export async function pinDraft({ draft, base = RAW_BASE, download = curlDownload, jobs = 8 }) {
  const scratch = fs.mkdtempSync(path.join(os.tmpdir(), "corpus-pin-"));
  const dropped = [];
  try {
    const sources = [];
    for (const source of draft.sources) {
      const maxBytes = source.maxBytes ?? 8 * 1024 * 1024;
      const files = await pool(source.files, jobs, async (file, index) => {
        const url = rawUrl(base, source.repo, source.commit, file.path);
        const copies = [0, 1].map((n) => path.join(scratch, `${source.id}-${index}-${n}`));
        try {
          await download(url, copies[0]);
          await download(url, copies[1]);
        } catch (error) {
          dropped.push(`${source.id}/${file.path}: ${error.message}`);
          return null;
        }
        const first = fs.readFileSync(copies[0]);
        const second = fs.readFileSync(copies[1]);
        fs.rmSync(copies[0]);
        fs.rmSync(copies[1]);
        if (sha256(first) !== sha256(second)) throw new Error(`${source.id}/${file.path} hashed differently on two downloads`);
        if (first.length > maxBytes) {
          dropped.push(`${source.id}/${file.path}: ${first.length} bytes exceeds ${maxBytes}`);
          return null;
        }
        return { path: file.path, ...(file.ext ? { ext: file.ext } : {}), size: first.length, sha256: sha256(first) };
      });
      sources.push({
        id: source.id,
        repo: source.repo,
        commit: source.commit,
        license: source.license,
        licenseUrl: `https://github.com/${source.repo}/blob/${source.commit}/${source.licenseFile}`,
        files: files.filter(Boolean).sort((a, b) => (a.path < b.path ? -1 : 1)),
      });
    }
    return { manifest: { version: 1, sources }, dropped };
  } finally {
    fs.rmSync(scratch, { recursive: true, force: true });
  }
}

function describe(manifest) {
  return manifest.sources.map((source) => {
    const bytes = source.files.reduce((sum, file) => sum + file.size, 0);
    return `${source.id}\t${source.repo}@${source.commit}\t${source.license}\t${source.files.length} files\t${(bytes / 1048576).toFixed(1)} MiB`;
  });
}

async function main(argv) {
  let values;
  try {
    ({ values } = parseArgs({
      args: argv,
      options: {
        cache: { type: "string" },
        source: { type: "string", multiple: true, default: [] },
        jobs: { type: "string", default: "8" },
        verify: { type: "boolean", default: false },
        list: { type: "boolean", default: false },
        manifest: { type: "string", default: MANIFEST },
        pin: { type: "string" },
        out: { type: "string" },
      },
    }));
  } catch (error) {
    console.error(`corpus fetch: ${error.message.split("\n")[0]}\n${USAGE}`);
    return 2;
  }
  const jobs = Number(values.jobs);
  if (!Number.isInteger(jobs) || jobs < 1) {
    console.error(`corpus fetch: --jobs must be a positive integer\n${USAGE}`);
    return 2;
  }
  try {
    if (values.pin) {
      if (!values.out) throw Object.assign(new Error("--pin needs --out"), { usage: true });
      const { manifest, dropped } = await pinDraft({ draft: JSON.parse(fs.readFileSync(values.pin, "utf8")), jobs });
      readManifest(writeManifest(values.out, manifest));
      for (const line of dropped) console.error(`dropped ${line}`);
      console.log(describe(manifest).join("\n"));
      return 0;
    }
    const manifest = readManifest(values.manifest);
    selectSources(manifest, values.source);
    if (values.list) {
      console.log(describe({ sources: selectSources(manifest, values.source) }).join("\n"));
      return 0;
    }
    const cache = path.resolve(values.cache ?? defaultCache());
    if (insideRepo(cache)) throw Object.assign(new Error(`cache ${cache} is inside the repository; choose a directory outside it`), { usage: true });
    const summary = await fetchCorpus({ manifest, cache, ids: values.source, jobs, verifyOnly: values.verify });
    for (const failure of summary.failures) console.error(`refused ${failure}`);
    console.log(`corpus ${values.verify ? "verify" : "fetch"}: cache ${cache} cached ${summary.cached} fetched ${summary.fetched} refused ${summary.failures.length}`);
    return summary.failures.length === 0 ? 0 : 1;
  } catch (error) {
    console.error(`corpus fetch: ${error.message}${error.usage ? `\n${USAGE}` : ""}`);
    return error.usage ? 2 : 1;
  }
}

function writeManifest(file, manifest) {
  const body = manifest.sources.map((source) => {
    const { files, ...head } = source;
    const rows = files.map((file) => `   ${JSON.stringify(file)}`).join(",\n");
    return `  {\n${Object.entries(head).map(([key, value]) => `   ${JSON.stringify(key)}: ${JSON.stringify(value)},`).join("\n")}\n   "files": [\n${rows.replace(/^ {3}/gm, "    ")}\n   ]\n  }`;
  });
  fs.writeFileSync(file, `{\n "version": 1,\n "sources": [\n${body.join(",\n")}\n ]\n}\n`);
  return file;
}

if (import.meta.url === pathToFileURL(process.argv[1]).href) process.exitCode = await main(process.argv.slice(2));
