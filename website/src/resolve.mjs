const SEMVER = /^v?(\d+)\.(\d+)\.(\d+)(?:-([0-9A-Za-z.-]+))?(?:\+[0-9A-Za-z.-]+)?$/;
const OS = /^(windows|linux|macos)-(x64|arm64)$/;
const EXTENSION = /^[^\s/\\]{1,64}$/;
const REASONS = {
  patent: "it isn't confirmed free of patent claims",
  "no-specification": "it has no published specification",
  "no-qualifying-engine": "no engine meets Iqleb's dependency rules",
  "would-edit-content": "turning its sensor data into a picture would mean editing it",
};

export function parseVersion(value) {
  const match = SEMVER.exec(value ?? "");
  if (!match) return null;
  return {
    core: [Number(match[1]), Number(match[2]), Number(match[3])],
    pre: match[4] ? match[4].split(".") : [],
    text: value.replace(/^v/, ""),
  };
}

function compareIdentifiers(a, b) {
  const numericA = /^\d+$/.test(a);
  const numericB = /^\d+$/.test(b);
  if (numericA && numericB) return Math.sign(Number(a) - Number(b));
  if (numericA !== numericB) return numericA ? -1 : 1;
  return a < b ? -1 : a > b ? 1 : 0;
}

export function compareVersions(a, b) {
  const left = parseVersion(a);
  const right = parseVersion(b);
  if (!left || !right) throw new Error(`not a version: ${left ? b : a}`);
  for (let i = 0; i < 3; i += 1) {
    if (left.core[i] !== right.core[i]) return Math.sign(left.core[i] - right.core[i]);
  }
  if (!left.pre.length || !right.pre.length) return Math.sign(right.pre.length - left.pre.length);
  for (let i = 0; i < Math.min(left.pre.length, right.pre.length); i += 1) {
    const order = compareIdentifiers(left.pre[i], right.pre[i]);
    if (order) return order;
  }
  return Math.sign(left.pre.length - right.pre.length);
}

export function normalizeExtension(value) {
  const ext = String(value ?? "").toLowerCase().replace(/^\.+/, "");
  return EXTENSION.test(ext) ? ext : null;
}

function decode(value) {
  try {
    return decodeURIComponent(value);
  } catch {
    return null;
  }
}

export function parseHash(hash) {
  const values = new Map();
  for (const pair of String(hash ?? "").replace(/^#/, "").split("&")) {
    const at = pair.indexOf("=");
    if (at < 1) continue;
    const value = decode(pair.slice(at + 1));
    if (value !== null) values.set(pair.slice(0, at), value);
  }
  const os = values.get("os");
  return {
    v: parseVersion(values.get("v"))?.text ?? null,
    os: os && OS.test(os) ? os : null,
    ext: values.has("ext") ? normalizeExtension(values.get("ext")) : null,
  };
}

const own = (object, key) => (object && Object.hasOwn(object, key) ? object[key] : undefined);

function newestSince(a, b) {
  if (a === null || b === null) return null;
  return compareVersions(a, b) >= 0 ? a : b;
}

function lookupWrapper(data, ext) {
  const parts = ext.split(".");
  const wrapper = parts.pop();
  const entry = own(data.wrappers?.extensions, wrapper);
  if (!entry) return null;
  const inner = parts.join(".");
  const innerEntry = own(data.extensions, inner);
  if (innerEntry && data.wrappers.reads.includes(inner)) {
    return { type: "wrapped", format: innerEntry.format, since: newestSince(innerEntry.since, entry.since) };
  }
  return entry.standalone ? { type: "wrapper", wrapper, since: entry.since } : null;
}

export function lookupExtension(data, ext) {
  const exact = own(data.extensions, ext);
  if (exact) return { type: "extension", format: exact.format, option: exact.option, since: exact.since };
  const wrapped = lookupWrapper(data, ext);
  if (wrapped) return wrapped;
  const addon = own(data.addons, ext);
  if (addon) return { type: "addon", ...addon };
  const unsupported = own(data.unsupported, ext);
  if (unsupported) return { type: "unsupported", ...unsupported };
  return { type: "unknown" };
}

export function extensionStatus(data, ext, version) {
  const found = lookupExtension(data, ext);
  if (found.type === "addon") {
    const update = Boolean(version && found.since && compareVersions(found.since, version) > 0);
    return { status: "addon", ...found, update };
  }
  if (found.type === "unsupported" || found.type === "unknown") {
    return { status: found.type, ...found };
  }
  const label = data.formats?.[found.format]?.label ?? null;
  const extras = Object.values(data.optionInputs ?? {})
    .filter((input) => input.appliesTo.includes(ext) && input.since !== null)
    .filter((input) => !version || compareVersions(input.since, version) <= 0)
    .map((input) => input.option);
  const result = { ...found, label, extras };
  if (found.since === null) return { ...result, status: "unreleased" };
  if (version && compareVersions(found.since, version) > 0) return { ...result, status: "added" };
  return { ...result, status: found.option ? "option" : "supported" };
}

export function updateStatus(latest, data, version) {
  if (latest.status !== "released") return { state: "none", added: [], releases: [] };
  if (!version) return { state: "latest", added: [], releases: [] };
  const order = compareVersions(version, latest.version);
  if (order >= 0) return { state: order > 0 ? "newer" : "current", added: [], releases: [] };
  const added = Object.entries(data?.extensions ?? {})
    .filter(([, { since }]) => since !== null && compareVersions(since, version) > 0 && compareVersions(since, latest.version) <= 0)
    .map(([ext]) => ext)
    .sort();
  const releases = latest.releases.filter((release) => compareVersions(release.version, version) > 0);
  return { state: "outdated", added, releases };
}

export function downloadFor(latest, os) {
  if (latest.status !== "released" || !os) return { state: "unselected" };
  const asset = latest.downloads[os];
  return asset ? { state: "available", asset } : { state: "missing" };
}

export function extensionText(status, ext) {
  const name = `.${ext}`;
  const format = status.label ? ` as ${status.label}` : "";
  if (status.type === "wrapper" && ext.includes(".")) {
    return `Iqleb does not decompress ${name}. Extract the file first, then convert what is inside.`;
  }
  if (["pptm", "ppsm", "potm"].includes(ext)) return `Iqleb recognises ${name} but refuses it, because it can hold macros.`;
  switch (status.status) {
    case "added": {
      const option = status.option ? ` It needs an option: ${status.option}` : "";
      return `${name} is read${format} from version ${status.since}. Update to open it.${option}`;
    }
    case "supported":
      return `${name} is supported already${format}.`;
    case "option":
      return `${name} needs an option: ${status.option}`;
    case "unreleased":
      return `${name} is not in a released version yet.`;
    case "addon": {
      const release = status.since === null ? " Add-on support is not in a released version yet." : "";
      const update = status.update ? ` Add-on support starts in version ${status.since}. Update first.` : "";
      return `${status.name} needs an add-on, a separate program that Iqleb does not offer. Add-ons run only from the command line on Linux x86-64, with kernel 6.2 or later and Landlock turned on.${release}${update}`;
    }
    case "unsupported":
      return `${status.name} (${name}) is not supported because ${REASONS[status.reason] ?? "of a recorded decision"}.`;
    default:
      if (ext === "lzma") return "Iqleb reads .lzma only around a text file, such as .csv.lzma.";
      return `Iqleb does not know ${name}.`;
  }
}
