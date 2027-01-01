const IPC_HOST = "ipc.localhost";
const HOSTLESS = ["data:", "blob:", "about:"];

export function strayRequests(urls, appOrigin) {
  const appHost = new URL(appOrigin).host;
  return [...new Set(urls)].filter((url) => {
    let parsed;
    try {
      parsed = new URL(url);
    } catch {
      return true;
    }
    if (HOSTLESS.includes(parsed.protocol)) return false;
    return parsed.host !== appHost && parsed.host !== IPC_HOST;
  });
}

export const PROBLEM_EVENTS = ["Runtime.consoleAPICalled", "Runtime.exceptionThrown", "Log.entryAdded"];

const shown = ({ type, subtype, value, description, preview }) =>
  subtype !== "error" && preview
    ? `{ ${preview.properties.map((property) => `${property.name}: ${property.value}`).join(", ")} }`
    : (description ?? String(value ?? type));

export function pageProblem(method, params) {
  if (method === "Runtime.consoleAPICalled") {
    return ["error", "assert"].includes(params.type) ? `console.${params.type}: ${params.args.map(shown).join(" ")}` : null;
  }
  if (method === "Runtime.exceptionThrown") {
    const { text, url, lineNumber, exception } = params.exceptionDetails;
    return `${text}${url ? ` at ${url}:${lineNumber + 1}` : ""}: ${exception ? shown(exception) : ""}`;
  }
  if (method !== "Log.entryAdded" || params.entry.level !== "error") return null;
  return [params.entry.text, params.entry.url].filter(Boolean).join(" ");
}

export const settled = () =>
  Promise.allSettled(
    document
      .getAnimations()
      .filter(({ playState, effect }) => playState === "running" && effect.getComputedTiming().endTime < Infinity)
      .map(({ finished }) => finished),
  ).then(() => new Promise((resolve) => requestAnimationFrame(() => requestAnimationFrame(() => resolve(null)))));

export function renameOnPage(from, to) {
  const walker = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
  while (walker.nextNode()) {
    const { nodeValue } = walker.currentNode;
    if (nodeValue.includes(from)) walker.currentNode.nodeValue = nodeValue.replaceAll(from, to);
  }
}

const KEY_LIKE = /^[a-z][a-z0-9]*[A-Z][A-Za-z0-9]*$/;
const PLACEHOLDER = /\{[A-Za-z]\w*\}/;
const PLURAL_SOURCE = /(^|\|)(zero|one|two|few|many|other) /;

export function missingKeyText(strings) {
  return [...new Set(strings.map((text) => text.trim()).filter(Boolean))].filter(
    (text) => KEY_LIKE.test(text) || PLACEHOLDER.test(text) || (text.includes("|") && PLURAL_SOURCE.test(text)),
  );
}

export function devUrl(location) {
  const url = new URL(location);
  return url.hostname === "localhost" && url.port === "1420";
}

export function newEntries(before, after) {
  const known = new Set(before);
  return after.filter((name) => !known.has(name));
}

export const fillPlaceholders = (template, values) => template.replace(/\{(\w+)\}/g, (whole, name) => values[name] ?? whole);

export function installProblems(info, expected) {
  if (!expected) return [];
  const problems = [];
  if (info?.installKind !== expected) problems.push(`app_info installKind is ${info?.installKind}, not ${expected}`);
  if (["windows-installer", "microsoft-store", "deb"].includes(expected) && info?.cliInstalled !== true) {
    problems.push(`app_info cliInstalled is ${info?.cliInstalled}, not true, for a ${expected} install`);
  }
  return problems;
}
