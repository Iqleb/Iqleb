export const DEFAULT_WAIT_MS = 45000;

const POST_OPEN_SELECTOR = ".panel > .bar, .plan__table, .refusal, .panel > .status-line, .error";

export function resolveWaitMs(env = process.env, fallback = DEFAULT_WAIT_MS) {
  const raw = env?.GUI_SMOKE_WAIT_MS;
  if (raw === undefined || raw === "") return fallback;
  const parsed = Number(raw);
  return Number.isFinite(parsed) && parsed > 0 ? parsed : fallback;
}

export async function waitUntil(
  probe,
  ms = DEFAULT_WAIT_MS,
  intervalMs = 50,
  waitFn = (delay) => new Promise((resolve) => setTimeout(resolve, delay)),
) {
  const deadline = Date.now() + ms;
  let seen = await probe();
  while (!seen && Date.now() < deadline) {
    await waitFn(intervalMs);
    seen = await probe();
  }
  return Boolean(seen);
}

export async function waitWhile(probe, ...limits) {
  return !(await waitUntil(async () => !(await probe()), ...limits));
}

export const TRANSITIONING_SCRIPT = `document.getAnimations().some((animation) => animation instanceof CSSTransition && animation.playState !== "finished")`;

export async function readSettled(evalJs, read, ms = DEFAULT_WAIT_MS, waitFn) {
  const moving = await waitWhile(() => evalJs(TRANSITIONING_SCRIPT), ms, 50, waitFn);
  return { moving, seen: await read() };
}

export function languageScript(language) {
  const dir = language === "ar" ? "rtl" : "ltr";
  return `document.documentElement.lang === ${JSON.stringify(language)} && document.documentElement.dir === ${JSON.stringify(dir)}`;
}

export async function loadReady({
  applySeed,
  collectCsp,
  navigate,
  waitFor,
  evalJs,
  waitFn = (delay) => new Promise((resolve) => setTimeout(resolve, delay)),
  next = {},
  timeoutMs = DEFAULT_WAIT_MS,
}) {
  await applySeed(next);
  await collectCsp();
  await navigate();
  const mounted = await waitFor(".start", timeoutMs);
  if (!mounted) {
    throw new Error(`load timed out waiting for .start after ${timeoutMs}ms`);
  }
  const language = next?.settings?.language;
  if (language) {
    const langOk = await waitUntil(() => evalJs(languageScript(language)), timeoutMs, 50, waitFn);
    if (!langOk) {
      throw new Error(`load timed out waiting for language ${language} after ${timeoutMs}ms`);
    }
  }
}

export async function openFileReady({
  loadPage,
  resetCalls,
  clickPrimary,
  wait,
  waitGone,
  waitFor,
  waitLang,
  openAllSettings,
  next = {},
  timeoutMs = DEFAULT_WAIT_MS,
}) {
  await loadPage(next);
  await resetCalls();
  const clicked = await clickPrimary(".start .primary");
  if (!clicked) {
    throw new Error("openFile could not click .start .primary");
  }
  await wait(30);
  const stillBusy = await waitGone(".start", ".panel > .muted", timeoutMs);
  if (stillBusy) {
    throw new Error(`openFile timed out waiting for .start and .panel > .muted to clear after ${timeoutMs}ms`);
  }
  const ready = await waitFor(POST_OPEN_SELECTOR, timeoutMs);
  if (!ready) {
    throw new Error(`openFile timed out waiting for post-open panel (${POST_OPEN_SELECTOR}) after ${timeoutMs}ms`);
  }
  const language = next?.settings?.language;
  if (language) {
    const langOk = await waitLang(language, timeoutMs);
    if (!langOk) {
      throw new Error(`openFile timed out waiting for language ${language} after ${timeoutMs}ms`);
    }
  }
  await openAllSettings();
}

export function isDockFlush(flush) {
  return flush === "flush" || flush === "static";
}

export const HINT_DIRECTION_SCRIPT = `(() => {
  const input = document.querySelector(".inspect__settings input[type=text]");
  const id = input?.getAttribute("aria-describedby")?.split(" ")[0];
  const help = id ? document.getElementById(id) : null;
  return help ? getComputedStyle(help).direction : null;
})()`;

export const DOCK_FLUSH_SCRIPT = `(() => {
  const dock = document.querySelector(".panel > .bar");
  if (!dock) return "missing dock";
  if (getComputedStyle(dock).position !== "sticky") return "static";
  const bottom = dock.getBoundingClientRect().bottom;
  dock.style.position = "static";
  const natural = dock.getBoundingClientRect().bottom;
  dock.style.position = "";
  const app = document.querySelector(".app");
  if (!app) return "missing app";
  const edge = app.getBoundingClientRect().bottom;
  return Math.abs(bottom - Math.min(natural, edge)) < 1 ? "flush" : bottom + " vs " + Math.min(natural, edge);
})()`;

export const FOCUS_UNDER_DOCK_SCRIPT = `(() => {
  const focused = document.activeElement;
  const dock = document.querySelector(".panel > .bar");
  if (!dock || !focused || focused === document.body || dock.contains(focused)) return null;
  const box = focused.getBoundingClientRect();
  const app = document.querySelector(".app");
  const dockRect = dock.getBoundingClientRect();
  const { top, left, right } = dockRect;
  const bottom = app ? Math.min(dockRect.bottom, app.getBoundingClientRect().bottom) : dockRect.bottom;
  return box.height < top && box.bottom > top && box.top < bottom && box.right > left && box.left < right
    ? (focused.getAttribute("aria-label") || focused.labels?.[0]?.textContent || focused.textContent || "").trim().slice(0, 24) + " " + Math.round(box.bottom) + ">" + Math.round(top)
    : null;
})()`;

export const READABLE_META_SCRIPT = `(() => {
  const name = document.querySelector(".filename");
  const meta = document.querySelector(".meta");
  if (!name || !meta) return null;
  const lineHeight = parseFloat(getComputedStyle(name).lineHeight);
  const metaHeights = [...document.querySelectorAll(".meta > li")].map((li) => li.getBoundingClientRect().height);
  const metaLine = parseFloat(getComputedStyle(meta).lineHeight);
  return {
    nameLines: Math.round(name.getBoundingClientRect().height / lineHeight),
    metaWrapped: metaHeights.filter((h) => h > metaLine * 1.5).length,
  };
})()`;

export const ERROR_REFLOW_SCRIPT = `(() => {
  const box = (el) => el.getBoundingClientRect();
  const text = document.querySelector(".error__text, .bar__failure");
  if (!text) return null;
  const actions = document.querySelector(".error__actions");
  const parts = [text.querySelector("strong"), text.querySelector("p"), ...document.querySelectorAll(".error__actions button, .bar[data-face=failed] button")].filter(Boolean).map(box);
  const hits = (a, b) => Math.min(a.right, b.right) - Math.max(a.left, b.left) > 1 && Math.min(a.bottom, b.bottom) - Math.max(a.top, b.top) > 1;
  const ruler = text.appendChild(document.createElement("span"));
  ruler.style.cssText = "position:absolute;inline-size:12ch";
  const twelveCh = box(ruler).width;
  ruler.remove();
  return {
    width: Math.round(box(text).width), twelveCh: Math.round(twelveCh),
    overlap: parts.some((a, i) => parts.slice(i + 1).some((b) => hits(a, b))),
    below: !actions || box(actions).top >= box(text).bottom - 1,
  };
})()`;

export const FANOUT_ROW_REFLOW_SCRIPT = `(() => {
  const box = (el) => el.getBoundingClientRect();
  const row = document.querySelector(".fanout__row");
  const name = row?.querySelector(".fanout__name");
  const cell = row?.querySelector("td");
  const path = cell?.querySelector(".plan__path");
  if (!name || !path) return null;
  const buttons = [...cell.querySelectorAll("button")].map(box);
  const parts = [box(name), box(path), ...buttons];
  const hits = (a, b) => Math.min(a.right, b.right) - Math.max(a.left, b.left) > 1 && Math.min(a.bottom, b.bottom) - Math.max(a.top, b.top) > 1;
  const edge = box(cell);
  const hang = getComputedStyle(cell).overflowX === "visible" ? 5 : 1;
  const ruler = name.appendChild(document.createElement("span"));
  ruler.style.cssText = "position:absolute;inline-size:12ch;font:inherit";
  const twelveCh = box(ruler).width;
  ruler.remove();
  return {
    name: Math.round(box(name).width), twelveCh: Math.round(twelveCh), buttons: buttons.length,
    overlap: parts.some((a, i) => parts.slice(i + 1).some((b) => hits(a, b))),
    inside: buttons.every((b) => b.left >= edge.left - hang && b.right <= edge.right + hang),
    whole: path.scrollWidth <= path.clientWidth && box(path).right <= edge.right + 1 && box(path).left >= edge.left - 1,
    targets: buttons.every((b) => b.width >= 24 && b.height >= 24),
  };
})()`;

export function middayZone(now) {
  const offset = 12 - now.getUTCHours();
  return `Etc/GMT${offset > 0 ? "-" : "+"}${Math.abs(offset)}`;
}
