const LANGUAGES = ["en", "ar", "es", "fr"];
const SIZES = [[560, 480], [1024, 640], [1280, 800]];
const SCALES = [1, 1.25, 1.5, 2];
const TREES = ["idle", "ready-table"];
const REFLOWED = ["idle", "ready-table", "stopped", "failed", "error", "settings"];
const SPACED = ["idle", "ready-table", "converting", "done", "failed"];
const SCALED = ["idle", "returning-list-open", "ready-table", "done", "settings", "maximized"];
const NAMED = { "A11Y-4": TREES, "SIZE-5": REFLOWED, "SCALE-1": SCALED, "SCALE-2": SPACED };

const CHECKS = {
  "A11Y-1": "every text and control lies inside a landmark, and the heading Iqleb inside main",
  "A11Y-2": "every control has a name of its own that holds the words it shows, and the row of each control and Tab stop in the accessibility table holds its name, role, size and keyboard use",
  "A11Y-3": "one heading of level 1, and no level skipped",
  "A11Y-4": "a screen reader meets main, then the heading Iqleb, then the heading of the screen",
  "A11Y-5": "Tab reaches every enabled control once and returns, and F6 visits the regions in order",
  "A11Y-6": "Escape gives focus back to the control that opened a popover, a menu, a page or the search",
  "SIZE-1": "nothing scrolls sideways and no control leaves the window",
  "SIZE-2": "no text is cut without an ellipsis, and every shortened text is whole in a tooltip",
  "SIZE-3": "the action bar keeps its buttons whole",
  "SIZE-4": "the list, the panel and the terminal give way to the stage as the window narrows",
  "SIZE-5": "at 320 px the start, ready, stopped, failed and Settings screens and the error box are one column without an overlap",
  "SCALE-1": "at 125, 150 and 200 percent the frame, gaps, hairlines and glyphs keep their size and nothing moves",
  "SCALE-2": "with wider text spacing nothing overlaps and no control is cut",
  "CONTRAST-1": "with forced colours every edge, icon, chosen row and pressed button stays visible",
  "CONTRAST-2": "with more contrast the first light is dimmed, the drag ring is a solid line and muted text reaches 7:1",
};

function installMatrix() {
  const CONTROLS = new Set(["button", "checkbox", "combobox", "link", "listbox", "menuitem", "menuitemradio", "option", "radio", "separator", "slider", "spinbutton", "switch", "tab", "textbox"]);
  const LANDMARKS = new Set(["banner", "complementary", "contentinfo", "main", "navigation", "region"]);
  const NEEDS_NO_LANDMARK = "dialog, [role=dialog], [aria-live], [role=status], [role=alert], [role=log]";
  const CONTROL = "a[href], button, input, select, summary, textarea";
  const LEFT_OUT_WHOLE = ".filestage:has(.plan__table) .bar__res > span + span";
  const ROW = "li, tr, [role=option], [role^=menuitem], [role=radio], [role=tab]";
  const LIST = "ul, ol, table, [role=listbox], [role=menu], [role=radiogroup], [role=tablist]";
  const SAID_BY_ITS_WORDS = new Set(["button", "link", "menuitem", "menuitemradio", "option", "radio", "switch", "tab"]);
  const range = document.createRange();

  const root = () => document.querySelector("dialog[open]") ?? document.body;
  const drawn = (el) => el.checkVisibility({ visibilityProperty: true }) && !el.closest("[inert]");
  const exposed = (el) => drawn(el) && !el.closest("[aria-hidden=true]");
  const all = (selector, test = exposed) => [...root().querySelectorAll(selector)].filter(test);
  const clean = (text) => text.replace(/[\u2066-\u2069]/g, "").replace(/\s+/g, " ").trim();
  const letters = (text) => text.toLowerCase().replace(/\([^()]*\)|[^\p{L}\p{N}]/gu, "");
  const what = (el) => `${[el.tagName.toLowerCase(), ...el.classList].slice(0, 3).join(".")} "${clean(el.computedName || el.textContent).slice(0, 40)}"`;
  const settled = () => new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(() => setTimeout(done))));
  const fiberOf = (el) => (el ? el[Object.keys(el).find((key) => key.startsWith("__reactFiber$"))] : null);
  const settingsFiber = () => {
    const container = document.getElementById?.("root");
    const rootKey = container && Object.keys(container).find((key) => key.startsWith("__reactContainer$"));
    if (rootKey) {
      const stack = [container[rootKey].stateNode.current];
      while (stack.length > 0) {
        const fiber = stack.pop();
        if (!fiber) continue;
        if (fiber.memoizedProps?.settings?.setLang) return fiber;
        stack.push(fiber.sibling, fiber.child);
      }
    }
    let fiber = fiberOf(document.querySelector(".frame"));
    while (fiber && !fiber.memoizedProps?.settings?.setLang) fiber = fiber.return;
    return fiber;
  };
  const meets = (a, b, slack = 1) => Math.min(a.right, b.right) - Math.max(a.left, b.left) > slack && Math.min(a.bottom, b.bottom) - Math.max(a.top, b.top) > slack;
  const texts = (test = drawn) => {
    const walker = document.createTreeWalker(root(), NodeFilter.SHOW_TEXT);
    const found = [];
    while (walker.nextNode()) {
      const node = walker.currentNode;
      const el = node.parentElement;
      if (!node.data.trim() || !test(el)) continue;
      range.selectNodeContents(node);
      const box = range.getBoundingClientRect();
      if (box.width > 0) found.push({ el, box, data: node.data });
    }
    return found;
  };

  let kept = null;
  let byPointer = true;
  document.addEventListener("pointerdown", () => { byPointer = true; }, true);
  document.addEventListener("keydown", () => { byPointer = false; }, true);
  const keep = () => {
    kept = {
      theme: document.documentElement.getAttribute("data-theme"),
      focus: document.activeElement, byPointer, quiet: document.querySelector("[data-quiet-focus]"),
      scrolled: [...document.querySelectorAll("*")].filter((el) => el.scrollHeight > el.clientHeight || el.scrollWidth > el.clientWidth).map((el) => [el, el.scrollTop, el.scrollLeft]),
    };
    document.documentElement.removeAttribute("data-theme");
  };
  const restore = async () => {
    if (kept.theme) document.documentElement.setAttribute("data-theme", kept.theme);
    await settled();
    if (document.activeElement !== kept.focus && kept.focus.isConnected) quietly(() => (kept.focus === document.body ? document.activeElement.blur() : kept.focus.focus({ preventScroll: true })));
    if (kept.quiet === document.activeElement) kept.quiet?.setAttribute("data-quiet-focus", "");
    if (kept.byPointer && !byPointer) (document.querySelector("[data-dismissable], [role=menu]") ?? document.body).dispatchEvent(new PointerEvent("pointerdown", { bubbles: true }));
    for (const [el, top, left] of kept.scrolled) el.scrollTo({ top, left, behavior: "instant" });
  };

  const speak = async (language) => {
    const expectedDir = language === "ar" ? "rtl" : "ltr";
    const synced = () =>
      settingsFiber()?.memoizedProps?.settings?.lang === language &&
      document.documentElement.lang === language &&
      document.documentElement.dir === expectedDir;
    const before = window.__CALLS__.length;
    if (!synced()) settingsFiber().memoizedProps.settings.setLang(language);
    for (const end = Date.now() + 30000; !synced();) {
      if (Date.now() > end) throw new Error(`the language did not change to ${language}`);
      await new Promise((next) => setTimeout(next, 10));
    }
    await document.fonts.ready;
    await settled();
    await settled();
    window.__CALLS__ = window.__CALLS__.filter((call, i) => i < before || call.cmd !== "save_settings");
  };

  const depth = (el) => { let n = 0; for (let up = el; up; up = up.parentElement) n++; return n; };
  const controls = (screens) => all(`${CONTROL}, [role], [tabindex]`).map((el) => ({ el, role: el.computedRole, name: clean(el.computedName) }))
    .filter(({ el, role }) => el.tabIndex >= 0 || (CONTROLS.has(role) && role !== "separator"))
    .map((control) => (CONTROLS.has(control.role) || (control.name && control.role !== "paragraph") ? control : { ...control, role: "text", name: clean(control.el.innerText) }))
    .map((control) => ({
      ...control,
      screen: screens.map(([screen, selector]) => [screen, control.el.closest(selector)]).filter(([, box]) => box).sort((a, b) => depth(b[1]) - depth(a[1]))[0]?.[0],
    }));

  const a11y = async (screens) => {
    await settled();
    const failures = [];
    const landmarks = new Set(all("main, nav, aside, header, footer, section, [role]").filter((el) => LANDMARKS.has(el.computedRole)));
    const placed = (el) => {
      for (let up = el; up; up = up.parentElement) if (landmarks.has(up)) return true;
      return el.closest(NEEDS_NO_LANDMARK) !== null;
    };
    const shown = controls(screens);
    for (const el of new Set([...shown.map((control) => control.el), ...texts(exposed).map((text) => text.el)])) if (!placed(el)) failures.push(["A11Y-1", what(el), "lies outside every landmark"]);

    const level = (el) => Number(el.getAttribute("aria-level") ?? el.tagName.slice(1));
    const headings = all("h1, h2, h3, h4, h5, h6, [role=heading]");
    if (root() === document.body && !headings.some((el) => el.closest("[inert]"))) {
      const first = headings.filter((el) => level(el) === 1);
      const covered = document.querySelector("main")?.closest("[inert]");
      if (!covered && first.length !== 1) failures.push(["A11Y-3", "the page", `has ${first.length} headings of level 1`]);
      if (!covered && !(first[0]?.closest("main") && first[0].textContent === "Iqleb")) failures.push(["A11Y-1", "the heading Iqleb", "is not inside main"]);
    }
    headings.forEach((el, i) => {
      if (i > 0 && level(el) > level(headings[i - 1]) + 1) failures.push(["A11Y-3", what(el), `is of level ${level(el)} after level ${level(headings[i - 1])}`]);
    });

    for (const [, same] of Map.groupBy(shown, ({ screen, role, name }) => `${screen} ${role} ${name}`)) {
      if (same[0].name === "") same.forEach(({ el }) => failures.push(["A11Y-2", what(el), "has no name"]));
      else if (same.length > 1 && same[0].role !== "text") {
        const rows = same.map(({ el }) => el.closest(ROW));
        const lists = new Set(rows.map((row) => row?.parentElement.closest(LIST) ?? null));
        if (new Set(rows).size < same.length || lists.size > 1 || lists.has(null)) failures.push(["A11Y-2", what(same[1].el), `shares its name with ${what(same[0].el)}`]);
      }
    }
    const written = texts().filter(({ el }) => !el.closest(".visually-hidden"));
    for (const { el, role, name } of shown) {
      const label = written.filter((text) => el.contains(text.el)).map((text) => text.data).join(" ");
      if (SAID_BY_ITS_WORDS.has(role) && !letters(name).includes(letters(label))) failures.push(["A11Y-2", what(el), `shows "${clean(label)}", and its name does not hold these words`]);
    }
    return {
      failures,
      controls: shown.map(({ el, screen, role, name }) => {
        const { width, height } = el.getBoundingClientRect();
        return { what: what(el), screen, role, name, width, height, stop: el.tabIndex >= 0, enabled: !el.matches(":disabled") };
      }),
      stops: stops().map(what),
    };
  };

  let walk = null;
  let pressedIn = null;
  const hidden = ["focus", "blur", "focusin", "focusout"];
  const listen = (event) => {
    event.stopImmediatePropagation();
    if (event.type === "focusin") walk?.push(event.target);
  };
  const quietly = (act) => {
    hidden.forEach((type) => window.addEventListener(type, listen, true));
    act();
    if (!walk) hidden.forEach((type) => window.removeEventListener(type, listen, true));
  };
  const stops = () => all("*", drawn).filter((el) => el.tabIndex >= 0 && !el.matches(":disabled"));
  const startWalk = () => {
    const expected = stops();
    if (expected.length === 0 || document.querySelector("[role=menu], [role=listbox]:not(dialog *)")) return null;
    walk = [];
    quietly(() => expected[0].focus({ preventScroll: true }));
    walk = [];
    return { tabs: expected.length, regions: root() === document.body ? all("[data-region]", drawn).length : 0 };
  };
  const beginCycle = (event) => {
    if (event.key !== "F6") return;
    window.removeEventListener("keydown", beginCycle, true);
    walk = [];
    pressedIn = document.activeElement?.closest("[data-region]")?.dataset.region ?? "no region";
  };
  const tabbed = () => {
    const expected = stops();
    const reached = walk.filter((el) => el.tabIndex >= 0);
    const made = new Set(walk.filter((el) => el.tabIndex < 0));
    walk = [];
    const order = [...expected.slice(1), expected[0]];
    const kept = expected.length === 1 && document.activeElement === expected[0];
    const at = kept ? -1 : order.findIndex((el, i) => reached[i] !== el);
    const failures = document.querySelectorAll("[tabindex]:not([tabindex^='-'], [tabindex='0'])").length ? [["A11Y-5", "the page", "has a tabindex above 0"]] : [];
    if (at >= 0) failures.push(["A11Y-5", what(order[at]), reached[at] ? `is not the next Tab stop, ${what(reached[at])} is` : "is never reached by Tab"]);
    for (const el of made) failures.push(["A11Y-5", what(el), "is a Tab stop only because it scrolls, and the accessibility table does not name it"]);
    expected[0].focus({ preventScroll: true });
    walk = null;
    window.addEventListener("keydown", beginCycle, true);
    return failures;
  };
  const cycled = () => {
    const regions = all("[data-region]", drawn);
    const from = regions.indexOf(stops()[0].closest("[data-region]"));
    const order = regions.map((_, i) => regions[(from + 1 + i) % regions.length]);
    const reached = (walk ?? []).map((el) => el.closest("[data-region]"));
    const at = order.findIndex((region, i) => reached[i] !== region);
    walk = null;
    window.removeEventListener("keydown", beginCycle, true);
    hidden.forEach((type) => window.removeEventListener(type, listen, true));
    if (at < 0) return [];
    const why = reached[at] ? `is not the next one F6 visits, ${reached[at].dataset.region} is` : "is never reached by F6";
    return [["A11Y-5", `the region ${order[at].dataset.region}`, `${why}, after the first F6 found the focus in ${pressedIn}`]];
  };

  const moves = (box, axis) => /auto|scroll/.test(getComputedStyle(box)[`overflow${axis}`]) && (axis === "X" ? box.scrollWidth > box.clientWidth : box.scrollHeight > box.clientHeight);
  const scroller = (el, axis) => { for (let up = el.parentElement; up; up = up.parentElement) if (moves(up, axis)) return up; return null; };
  const outside = (el) => {
    const { left, right, top, bottom } = el.getBoundingClientRect();
    return ((left < -0.5 || right > innerWidth + 0.5) && !scroller(el, "X")) || ((top < -0.5 || bottom > innerHeight + 0.5) && !scroller(el, "Y"));
  };
  const cutBy = ({ el, box }) => {
    for (let up = el; up && up !== document.body; up = up.parentElement) {
      const style = getComputedStyle(up);
      if (style.display === "inline" || style.display === "contents") continue;
      const edge = up.getBoundingClientRect();
      if (/hidden|clip/.test(style.overflowX) && (box.right > edge.right + 1 || box.left < edge.left - 1)) return { up, shortened: style.textOverflow === "ellipsis" };
      if (/hidden|clip/.test(style.overflowY) && (box.top > edge.bottom - 4 || box.bottom < edge.top + 4)) return el.matches(LEFT_OUT_WHOLE) ? null : { up: el, shortened: up.nextElementSibling?.textContent === "…" };
      if (/hidden|clip/.test(style.overflowY) && (box.bottom > edge.bottom + 4 || box.top < edge.top - 4)) return { up, shortened: style.webkitLineClamp !== "none" };
      if (/auto|scroll/.test(style.overflowX + style.overflowY)) return null;
    }
    return null;
  };
  const tooltips = () => {
    const container = document.getElementById("root");
    const root = container[Object.keys(container).find((key) => key.startsWith("__reactContainer$"))];
    const found = new Map();
    const enter = (first, parent) => {
      for (let fiber = first; fiber; fiber = fiber.sibling) {
        if (fiber.type === "span" && fiber.stateNode.matches(".tooltip-anchor")) found.set(fiber.stateNode, parent.memoizedProps);
        enter(fiber.child, fiber);
      }
    };
    enter(root.stateNode.current, null);
    return found;
  };
  const told = (el, tips) => {
    const copy = el.cloneNode(true);
    copy.querySelectorAll(".visually-hidden").forEach((part) => part.remove());
    const text = clean(copy.textContent).replace(/^…/, "");
    for (let up = el; up && up !== document.body; up = up.parentElement) {
      const tip = tips.get(up);
      if (tip && clean(tip.label).includes(text) && (!tip.disabled || up.querySelector("[aria-expanded=true]"))) return true;
    }
    return false;
  };
  const cuts = (check, inside = "body") => {
    const failures = [];
    const shortened = new Set(all("*", drawn).filter((el) => getComputedStyle(el).textOverflow === "ellipsis" && el.scrollWidth > el.clientWidth + 1 && el.closest(inside)));
    for (const text of texts()) {
      if (!text.el.closest(inside) || text.el.closest(".visually-hidden")) continue;
      const cut = cutBy(text);
      if (cut?.shortened) shortened.add(cut.up);
      else if (cut && ![...shortened].some((el) => el.contains(text.el))) failures.push([check, what(text.el), "is cut without an ellipsis"]);
    }
    return { failures, shortened };
  };
  const sizes = async () => {
    await settled();
    const { failures, shortened } = cuts("SIZE-2");
    const page = document.scrollingElement;
    if (page.scrollWidth > innerWidth) failures.push(["SIZE-1", "the page", `is ${page.scrollWidth} px wide`]);
    for (const el of all(CONTROL, drawn)) if (outside(el)) failures.push(["SIZE-1", what(el), "leaves the window"]);
    const untold = () => {
      const tips = tooltips();
      return [...shortened].filter((el) => !el.closest(".tooltip") && !told(el, tips));
    };
    if (untold().length > 0) await settled();
    for (const el of untold()) failures.push(["SIZE-2", what(el), "is shortened, and no tooltip has the whole text"]);

    const bar = document.querySelector(".bar");
    if (bar && drawn(bar)) {
      const edge = bar.getBoundingClientRect();
      for (const el of bar.querySelectorAll("button:not(.planline, .ntoken, .npop *, .adjust *, .targetlist__list *)")) {
        if (!drawn(el)) continue;
        const { left, right } = el.getBoundingClientRect();
        if (left < edge.left - 0.5 || right > edge.right + 0.5 || el.scrollWidth > el.clientWidth + 1) failures.push(["SIZE-3", what(el), "is not whole in the action bar"]);
        else if (el.matches(".primary") && outside(el)) failures.push(["SIZE-3", what(el), "is not fully visible"]);
      }
    }

    const box = (selector) => { const el = document.querySelector(selector); return el && el.checkVisibility({ visibilityProperty: true }) ? el.getBoundingClientRect() : null; };
    const [stage, panel, list, terminal] = [".stage", ".endpanel", ".runlist", ".term"].map(box);
    const pressed = document.querySelector('.topbar [data-action="toggleConversions"]')?.getAttribute("aria-pressed") === "true";
    const rule = (ok, element, why) => { if (!ok) failures.push(["SIZE-4", element, why]); };
    if (panel && innerWidth < 640) rule(meets(panel, stage), "the end panel", "does not lie over the stage");
    if (panel && innerWidth > 900) rule(!meets(panel, stage), "the end panel", "covers the stage");
    if (list && innerWidth < 640) rule(pressed, "the conversions list", "opened by itself");
    if (list && innerWidth > 640) rule(!meets(list, stage), "the conversions list", "covers the stage");
    if (list && panel && innerWidth < 1200) rule(false, "the conversions list", "does not give way to the end panel");
    if (pressed && innerWidth > 1200) rule(list || box(".outline"), "the conversions list", "is not beside the stage");
    if (terminal && bar) rule([...bar.querySelectorAll("button")].filter(drawn).every((el) => !meets(el.getBoundingClientRect(), terminal) && !outside(el)), "the terminal", "leaves the action bar cut");
    const start = document.querySelector(".start");
    if (start && drawn(start)) {
      const app = document.querySelector("main.app");
      const parts = [...start.querySelectorAll("*")].filter(drawn).map((el) => el.getBoundingClientRect()).filter(({ height }) => height > 0);
      const { top } = app.getBoundingClientRect();
      rule(Math.min(...parts.map((part) => part.top)) - top + app.scrollTop >= -0.5 && Math.max(...parts.map((part) => part.bottom)) - top + app.scrollTop <= app.scrollHeight + 0.5, "the start screen", "is cut instead of scrolling");
    }
    return failures;
  };

  const inView = (box, from) => {
    const seen = { left: box.left, right: box.right, top: box.top, bottom: box.bottom };
    for (let up = from; up; up = scroller(up, "Y")) {
      const edge = up.getBoundingClientRect();
      seen.top = Math.max(seen.top, edge.top);
      seen.bottom = Math.min(seen.bottom, edge.bottom);
    }
    return seen;
  };
  const overlaps = (check) => {
    const stuck = all("*", drawn).filter((el) => getComputedStyle(el).position === "sticky");
    stuck.forEach((el) => { el.style.position = "static"; });
    const seen = texts().filter(({ el }) => !el.closest(".visually-hidden, .tooltip, .typecard") && !cutBy({ el, box: el.getBoundingClientRect() }))
      .map(({ el, box }) => { const within = scroller(el, "Y"); return { el, box, within, view: inView(box, within) }; });
    const failures = [];
    seen.forEach((a, i) => seen.slice(i + 1).forEach((b) => {
      if (a.el !== b.el && (a.within === b.within ? meets(a.box, b.box, 2) : meets(a.view, b.view, 2))) failures.push([check, what(a.el), `overlaps ${what(b.el)}`]);
    }));
    stuck.forEach((el) => { el.style.position = ""; });
    return failures;
  };
  const reflow = async () => {
    await settled();
    const failures = [...overlaps("SIZE-5"), ...all(CONTROL, drawn).filter(outside).map((el) => ["SIZE-5", what(el), "leaves the window"])];
    const main = document.querySelector("main");
    if (document.scrollingElement.scrollWidth > innerWidth || main.scrollWidth > main.clientWidth) failures.push(["SIZE-5", "the page", "scrolls sideways"]);
    const words = document.querySelector(".error__text, .bar__failure");
    if (words) {
      const ruler = words.appendChild(document.createElement("span"));
      ruler.style.cssText = "position: absolute; inline-size: 12ch";
      if (words.getBoundingClientRect().width < ruler.getBoundingClientRect().width) failures.push(["SIZE-5", what(words), "is under 12 characters wide"]);
      ruler.remove();
    }
    return failures;
  };
  const spaced = async () => {
    const sheet = new CSSStyleSheet();
    sheet.replaceSync("* { line-height: 1.5 !important; letter-spacing: 0.12em !important; word-spacing: 0.16em !important; } p { margin-block-end: 2em !important; }");
    document.adoptedStyleSheets = [...document.adoptedStyleSheets, sheet];
    await settled();
    const failures = [...overlaps("SCALE-2"), ...all(CONTROL, drawn).filter(outside).map((el) => ["SCALE-2", what(el), "leaves the window"]), ...cuts("SCALE-2", CONTROL).failures];
    document.adoptedStyleSheets = document.adoptedStyleSheets.filter((other) => other !== sheet);
    await settled();
    return failures;
  };

  const scaled = async () => {
    await settled();
    const islands = [...document.querySelectorAll(".frame__body > *, .frame__main > *")].filter(drawn).filter((el) => !el.matches(".frame__main, .tooltip-anchor"));
    return {
      boxes: all("*", drawn).map((el) => { const { left, top, width, height } = el.getBoundingClientRect(); return [what(el), left, top, width, height]; }),
      islands: islands.map((el) => { const { left, right } = el.getBoundingClientRect(); return [el.classList[0], left, right]; }),
      lines: all("*", drawn).flatMap((el) => { const style = getComputedStyle(el); return ["Top", "Right", "Bottom", "Left"].filter((side) => style[`border${side}Style`] !== "none").map((side) => [what(el), parseFloat(style[`border${side}Width`])]); }).filter(([, width]) => width > 0 && width <= 1),
      glyphs: all(".winbtn .icon", drawn).map((el) => { const { width, height } = el.getBoundingClientRect(); return [el.className, width, height]; }),
    };
  };

  const clear = (color) => /^rgba\(.+, 0\)$|^transparent$/.test(color);
  const layers = (el) => [null, "::before", "::after"].filter((pseudo) => { const style = getComputedStyle(el, pseudo); return style.display !== "none" && (!pseudo || style.content !== "none"); });
  const styles = (el) => layers(el).map((pseudo) => getComputedStyle(el, pseudo));
  const edged = (style) => ["Top", "Right", "Bottom", "Left"].some((side) => style[`border${side}Style`] !== "none" && parseFloat(style[`border${side}Width`]) > 0 && !clear(style[`border${side}Color`])) ||
    (style.outlineStyle !== "none" && parseFloat(style.outlineWidth) > 0 && !clear(style.outlineColor));
  const colorOf = (name) => {
    const probe = document.body.appendChild(document.createElement("i"));
    probe.style.color = name;
    const { color } = getComputedStyle(probe);
    probe.remove();
    return color;
  };
  let soft = [];
  const plain = async () => {
    await settled();
    soft = all("*", drawn).flatMap((el) => layers(el).filter((pseudo) => {
      const style = getComputedStyle(el, pseudo);
      return (style.boxShadow !== "none" || /gradient|url/.test(style.backgroundImage)) && !edged(style);
    }).map((pseudo) => [el, pseudo]));
  };
  const forced = async () => {
    await settled();
    const [ink, highlight] = ["CanvasText", "Highlight"].map(colorOf);
    const lit = (style) => style.backgroundColor === highlight || (edged(style) && [style.borderTopColor, style.borderBottomColor, style.outlineColor].includes(highlight));
    const failures = [];
    for (const [el, pseudo] of soft) {
      if (drawn(el) && layers(el).includes(pseudo) && !styles(el).some((style) => edged(style) || style.backgroundColor === highlight)) failures.push(["CONTRAST-1", what(el), "loses its only edge, a shadow or a picture"]);
    }
    for (const el of all("*", drawn)) for (const style of styles(el)) if (style.maskImage !== "none" && style.backgroundColor !== ink) failures.push(["CONTRAST-1", what(el), `has an icon in ${style.backgroundColor}, not in CanvasText`]);
    for (const el of all("[aria-selected=true], [aria-pressed=true], [aria-checked=true], [aria-current]:not([aria-current=false])", drawn)) {
      if (!styles(el).some((style) => lit(style) || edged(style)) && !el.querySelector(".menu__check, .icon--check")) failures.push(["CONTRAST-1", what(el), "does not show that it is chosen"]);
    }
    for (const el of all(".progress__fill", drawn)) if (getComputedStyle(el).backgroundColor !== highlight) failures.push(["CONTRAST-1", what(el), "is not filled in Highlight"]);
    for (const el of document.querySelectorAll(".light, .glow")) if (getComputedStyle(el).display !== "none") failures.push(["CONTRAST-1", what(el), "is still drawn"]);
    const ring = document.querySelector(".stage[data-drop]");
    if (ring && getComputedStyle(ring, "::after").outlineColor !== highlight) failures.push(["CONTRAST-1", "the drag ring", "is not an outline in Highlight"]);
    return failures;
  };
  const channels = (color) => color.match(/[\d.]+/g).slice(0, 3).map((part) => part / 255).map((part) => (part <= 0.04045 ? part / 12.92 : ((part + 0.055) / 1.055) ** 2.4));
  const luminance = (color) => channels(color).reduce((sum, part, i) => sum + part * [0.2126, 0.7152, 0.0722][i], 0);
  const more = async () => {
    await settled();
    const failures = [];
    const ground = luminance(colorOf("var(--v8-win)"));
    for (const role of ["--v8-mut", "--v8-faint"]) {
      const ink = luminance(colorOf(`var(${role})`));
      const ratio = (Math.max(ink, ground) + 0.05) / (Math.min(ink, ground) + 0.05);
      if (ratio < 7) failures.push(["CONTRAST-2", role, `reaches ${ratio.toFixed(2)}:1 on the island`]);
    }
    const light = document.querySelector(".light");
    if (light && getComputedStyle(light).opacity !== "0.5") failures.push(["CONTRAST-2", "the first light", `has the opacity ${getComputedStyle(light).opacity}`]);
    const ring = document.querySelector(".stage[data-drop]");
    if (ring) {
      const { boxShadow, borderTopStyle, borderTopWidth, outlineStyle, outlineWidth } = getComputedStyle(ring, "::after");
      const line = [`${borderTopStyle} ${borderTopWidth}`, `${outlineStyle} ${outlineWidth}`].includes("solid 2px") || / 0px 0px 0px 2px/.test(boxShadow);
      if (!line) failures.push(["CONTRAST-2", "the drag ring", "is not a solid line of 2 px"]);
    }
    return failures;
  };

  window.__matrix__ = { a11y, cycled, forced, keep, more, plain, reflow, restore, scaled, sizes, spaced, speak, startWalk, tabbed };
}

export const MATRIX_SCRIPT = `(${installMatrix})();`;

function readAccessibilityTable(markdown) {
  const lines = markdown.split(/\r?\n/).filter((line) => line.startsWith("|")).map((line) => line.slice(1, line.lastIndexOf("|")).split("|").map((cell) => cell.trim()));
  const under = (first, second) => {
    const rest = lines.slice(lines.findIndex((line) => line[0] === first && line[1] === second) + 2);
    const end = rest.findIndex((line) => line.length !== rest[0].length);
    return end < 0 ? rest : rest.slice(0, end);
  };
  const pattern = (name) => name.split(/\{\w+\}/).map((part) => part.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")).join(".+");
  return {
    screens: under("Screen", "Element").map(([name, element]) => [name, element.replaceAll("`", "")]),
    rows: under("Screen", "Control").map(([screen, , role, name, keyboard, , , minimum]) => {
      const quoted = [...name.matchAll(/"([^"]+)"/g)].map((match) => match[1]);
      return {
        screen, keyboard, minimum, quoted,
        role: role.split(",")[0],
        names: new RegExp(`^(?:${quoted.map(pattern).join("|")})(?: ?, set by you)?$`, "is"),
        size: minimum.split(" x ").map(Number),
      };
    }),
  };
}

function compareWithTable(control, { rows }) {
  const near = rows.filter(({ screen, role }) => screen === control.screen && role === control.role);
  const row = near.find(({ quoted }) => quoted.includes(control.name)) ?? near.find(({ names }) => names.test(control.name));
  if (!row) return `has no row in the accessibility table (${control.screen ?? "no screen"}, ${control.role})`;
  if (control.width < row.size[0] * 0.98 - 0.5 || control.height < row.size[1] - 0.5) return `is ${Math.round(control.width)} x ${Math.round(control.height)} px, and the table says at least ${row.minimum}`;
  const reached = /^(?:One )?Tab stop/.test(row.keyboard);
  if (control.enabled && control.stop && !reached) return "is a Tab stop, and the table says it is not";
  return control.enabled && !control.stop && !/arrow keys|^Not a Tab stop/.test(row.keyboard) ? "is not a Tab stop, and the table says it is" : null;
}

function compareScales(state, now, first) {
  const failures = [];
  const near = (a, b, slack) => Math.abs(a - b) <= slack;
  now.boxes.forEach(([name, ...box], i) => {
    const before = first.boxes[i];
    if (before?.[0] === name && !box.every((side, j) => near(side, before[j + 1], 1))) failures.push([name, `moves from ${before.slice(1).map(Math.round)} to ${box.map(Math.round)}`]);
  });
  now.glyphs.forEach(([name, ...box], i) => { if (!box.every((side, j) => near(side, first.glyphs[i][j + 1], 0.01))) failures.push([name, `is ${box.join(" x ")} px`]); });
  now.lines.forEach(([name, width], i) => { if (!near(width, first.lines[i]?.[1], 0.34)) failures.push([name, `has a line of ${width} px`]); });
  const [left, ...rest] = now.islands.toSorted((a, b) => a[1] - b[1]);
  if (state !== "maximized") rest.reduce((before, island) => { if (island[1] > before[2] && !near(island[1] - before[2], 8, 0.5)) failures.push([island[0], `is ${island[1] - before[2]} px from ${before[0]}`]); return island; }, left);
  return failures.map((failure) => ["SCALE-1", ...failure]);
}

export function compareStops(light, dark) {
  if (light.join() === dark.join()) return [];
  const only = (from, other) => {
    const left = [...other];
    return from.filter((stop) => !left.includes(stop) || !left.splice(left.indexOf(stop), 1)).join(", ") || "none";
  };
  return [["A11Y-5", "the page", `has other Tab stops than in light, only in light: ${only(light, dark)}, only in dark: ${only(dark, light)}`]];
}

export function createMatrix({ send, evalJs, media, table }) {
  const { screens, rows } = readAccessibilityTable(table);
  const found = Object.fromEntries(Object.keys(CHECKS).map((name) => [name, new Map()]));
  const measured = Object.fromEntries(Object.keys(CHECKS).map((name) => [name, new Set()]));
  let spent = 0;
  const page = (call) => evalJs(`window.__matrix__.${call}`);
  const show = (...features) => send("Emulation.setEmulatedMedia", { features: [...media.filter(({ name }) => !features.some((feature) => feature.name === name)), { name: "prefers-reduced-motion", value: "reduce" }, ...features] });
  const at = (width, height, deviceScaleFactor = 1) => send("Emulation.setDeviceMetricsOverride", { width, height, deviceScaleFactor, mobile: false });
  const press = (key, code, times) => Promise.all(Array.from({ length: times }, () => ["keyDown", "keyUp"]).flat().map((type) => send("Input.dispatchKeyEvent", { type, key, code: key, windowsVirtualKeyCode: code })));
  const note = (state, where, names, failures) => {
    for (const name of names) measured[name].add(state);
    for (const [name, element, why] of failures) {
      const line = `${where}: ${element} ${why}`;
      found[name].set(line, (found[name].get(line) ?? new Set()).add(state));
    }
  };
  const walk = async (state, where) => {
    const length = await page("startWalk()");
    if (!length) return;
    await press("Tab", 9, length.tabs + 6);
    note(state, where, ["A11Y-5"], await page("tabbed()"));
    await press("F6", 117, length.regions + 1);
    const failures = await page("cycled()");
    if (length.regions > 0) note(state, where, ["A11Y-5"], failures);
  };

  const visit = async (state) => {
    const began = performance.now();
    const language = await evalJs("document.documentElement.lang");
    await page("keep()");
    await show();
    for (const spoken of LANGUAGES) {
      await page(`speak(${JSON.stringify(spoken)})`);
      for (const [width, height] of SIZES) {
        const where = `${width}x${height} ${spoken}`;
        await at(width, height);
        note(state, where, ["SIZE-1", "SIZE-2", "SIZE-3", "SIZE-4"], await page("sizes()"));
        if (spoken !== "en" && spoken !== "ar") continue;
        const light = await page(`a11y(${JSON.stringify(screens)})`);
        note(state, where, ["A11Y-1", "A11Y-2", "A11Y-3"], light.failures);
        if (spoken === "en") note(state, where, ["A11Y-2"], light.controls.map((control) => ["A11Y-2", control.what, compareWithTable(control, { rows })]).filter(([, , why]) => why));
        if (width === 1024) continue;
        await walk(state, where);
        if (width === 560) continue;
        await show({ name: "prefers-color-scheme", value: "dark" });
        const dark = await page(`a11y(${JSON.stringify(screens)})`);
        note(state, `${where} dark`, ["A11Y-1", "A11Y-2", "A11Y-3"], dark.failures);
        note(state, `${where} dark`, ["A11Y-5"], compareStops(light.stops, dark.stops));
        await show();
      }
      if (REFLOWED.includes(state)) {
        await at(320, 640);
        note(state, `320x640 ${spoken}`, ["SIZE-5"], await page("reflow()"));
      }
      if (SPACED.includes(state)) {
        await at(1024, 640);
        note(state, `1024x640 ${spoken}`, ["SCALE-2"], await page("spaced()"));
      }
    }
    await page('speak("en")');
    await at(1024, 640);
    await page("plain()");
    await show({ name: "forced-colors", value: "active" });
    note(state, "1024x640 en, forced colours", ["CONTRAST-1"], await page("forced()"));
    for (const scheme of ["light", "dark"]) {
      await show({ name: "prefers-contrast", value: "more" }, { name: "prefers-color-scheme", value: scheme });
      note(state, `1024x640 en ${scheme}, more contrast`, ["CONTRAST-2"], await page("more()"));
    }
    await show();
    if (SCALED.includes(state)) {
      let first;
      for (const scale of SCALES) {
        await at(1024, 640, scale);
        const now = await page("scaled()");
        first ??= now;
        note(state, `1024x640 en at ${scale * 100} %`, ["SCALE-1"], compareScales(state, now, first));
      }
    }
    if (TREES.includes(state)) note(state, "en", ["A11Y-4"], await readTree());
    await page(`speak(${JSON.stringify(language)})`);
    await send("Emulation.clearDeviceMetricsOverride");
    await send("Emulation.setEmulatedMedia", { features: media });
    await page("restore()");
    spent += performance.now() - began;
  };

  const readTree = async () => {
    const { result: { nodes } } = await send("Accessibility.getFullAXTree");
    const byId = new Map(nodes.map((node) => [node.nodeId, node]));
    const read = [];
    const enter = (node) => {
      const role = node.role?.value;
      if (!node.ignored && ["main", "heading"].includes(role)) read.push([role, node.properties?.find(({ name }) => name === "level")?.value.value, node.name?.value].filter(Boolean).join(" "));
      for (const id of node.childIds ?? []) if (byId.has(id)) enter(byId.get(id));
    };
    enter(nodes[0]);
    const order = read.slice(read.indexOf("main"));
    return order[0] === "main" && order[1] === "heading 1 Iqleb" && /^heading 2 ./.test(order[2]) ? [] : [["A11Y-4", "the page", `reads ${order.slice(0, 3).join(", ")}`]];
  };

  const dump = () => ({
    measured: Object.fromEntries(Object.entries(measured).map(([name, states]) => [name, [...states]])),
    found: Object.fromEntries(Object.entries(found).map(([name, lines]) => [name, [...lines].map(([line, states]) => [line, [...states]])])),
  });

  return { visit, dump, note, seconds: () => Math.round(spent / 1000) };
}

export function matrixReport(dumps) {
  return Object.entries(CHECKS).map(([name, title]) => {
    const measured = new Set(dumps.flatMap((dump) => dump.measured[name]));
    const found = new Map();
    for (const [line, states] of dumps.flatMap((dump) => dump.found[name])) found.set(line, new Set([...(found.get(line) ?? []), ...states]));
    return {
      name: `${name} ${title}`,
      screens: measured.size,
      unmet: measured.size === 0 ? ["any screen"] : (NAMED[name] ?? []).filter((state) => !measured.has(state)),
      failures: [...found].map(([line, states]) => `${[...states].slice(0, 3).join(", ")}${states.size > 3 ? ` and ${states.size - 3} more` : ""}, ${line}`),
    };
  });
}
