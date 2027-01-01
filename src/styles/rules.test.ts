import { describe, expect, it } from "vitest";

const sheets = import.meta.glob<string>("./*.css", { query: "?raw", import: "default", eager: true });
const sheet = (name: string) => sheets[`./${name}.css`];
const flat = (text: string) => text.replace(/\s+/g, " ").trim();

const rules = new Map<string, string>();
for (const [path, css] of Object.entries(sheets)) {
  const add = (scope: string, selector: string, body: string) => {
    const key = `${path.slice(2, -4)}|${scope}|${flat(selector)}`;
    rules.set(key, `${rules.get(key) ?? ""} ${flat(body)}`.trim());
  };
  for (const [, prelude, nested, body] of css.matchAll(/([^{};]+)\{(?:((?:[^{}]*\{[^{}]*\})+)\s*|([^{}]*))\}/g)) {
    if (nested === undefined) add("", prelude, body);
    else for (const [, selector, inner] of nested.matchAll(/([^{}]+)\{([^{}]*)\}/g)) add(flat(prelude), selector, inner);
  }
}

function rule(name: string, scope: string, selector: string): string {
  const body = rules.get(`${name}|${scope}|${selector}`);
  if (body === undefined) throw new Error(`no rule for ${selector} in ${name}.css ${scope}`);
  return body;
}

const stage = (query: string) => `@container stage (inline-size ${query})`;
const FORCED = "@media (forced-colors: active)";
const SETTINGS_296 = "@container settings (inline-size < 296px)";
const FRAME_560 = "@container frame (inline-size <= 560px)";
const FRAME_400 = "@container frame (inline-size < 400px)";
const LOW = "@media (max-height: 400px)";
const FOCUS_ROOM = "scroll-padding-block: calc(var(--focus-w) + var(--focus-offset));";
const ELLIPSIS = "text-overflow: ellipsis;";
const ANYWHERE = "overflow-wrap: anywhere;";
const HIDDEN = "display: none;";
const DOT = 'content: "·"; content: "·" / "";';
const START_EDGE = "text-align: -webkit-match-parent; text-align: match-parent;";
const POPOVER_HEIGHT = "clamp(80px, 100cqb - var(--dock-h, 0px) - 8px, ";

type Guard = [sheet: string, scope: string, selector: string, ...declared: string[]];

const GUARDS: Record<string, Guard[]> = {
  "marks the chosen item and the handle in use": [
    ["endpanel", "", 'button.switch[aria-checked="true"], button.switch[aria-checked="true"]:is(:hover, :active)', "background: var(--v8-sw-on);"],
    ["controls", "", 'button.seg__item[aria-checked="true"]', "box-shadow: inset 0 0 0 1px var(--v8-ctl);"],
    ["controls", "", 'button.tabs__tab[aria-selected="true"]', "box-shadow: inset 0 -2px 0 var(--v8-tx);"],
    ["frame", "", ".widthhandle:hover::after, .widthhandle:focus-visible::after, .widthhandle[data-dragging]::after", "opacity: 0.55;"],
  ],
  "draws what a contrast theme would otherwise lose": [
    ["bar", FORCED, ".filestage > .bar", "border-end-start-radius: var(--radius-island); border-end-end-radius: var(--radius-island); outline: 1px solid CanvasText; outline-offset: -1px;"],
    ["calm", "", ".ntoken > .icon, .nline__row > .icon, .npop__list > li > .icon", "color: var(--v8-mut);"],
    ["calm", "", '.ntoken[data-tone="loss"] > .icon, .nline__row[data-tone="loss"] > .icon, .npop__list > li[data-tone="loss"] > .icon', "color: var(--v8-warn-mark);"],
    ["calm", FORCED, ".bar .planline, .bar .ntoken", "border: 1px solid ButtonBorder;"],
    ["calm", FORCED, '.bar .planline[aria-expanded="true"], .bar .ntoken[aria-expanded="true"]', "border-color: Highlight;"],
    ["calm", FORCED, ".targetlist__list > li[data-active] .targetlist__beta", "color: HighlightText;"],
    ["calm", FORCED, '.targetlist__list > li[aria-selected="true"]', "outline: 1px solid Highlight;"],
    ["calm", FORCED, ".planline__part[data-set]::after, .adjust__row[data-set] .field > span::before, .adjust__row[data-set] .check::before", "background: CanvasText;"],
    ["controls", FORCED, "button.seg__item", "border: 1px solid ButtonBorder;"],
    ["controls", FORCED, 'button.seg__item[aria-checked="true"]', "border: 2px solid Highlight;"],
    ["controls", FORCED, 'button.tabs__tab[aria-selected="true"]', "border-block-end: 2px solid Highlight;"],
    ["endpanel", FORCED, "button.endpanel__back, button.setnav__row, button.keyrow, button.keyrow__chord", "border: 1px solid ButtonBorder;"],
    ["endpanel", FORCED, ".keycap", "border: 1px solid CanvasText;"],
    ["endpanel", FORCED, "button.switch::before, button.switch:hover::before", "background: CanvasText;"],
    ["endpanel", FORCED, 'button.switch[aria-checked="true"], button.switch[aria-checked="true"]:is(:hover, :active)', "background: Highlight;"],
    ["endpanel", FORCED, 'button.switch[aria-checked="true"]::before, button.switch[aria-checked="true"]:hover::before', "background: HighlightText;"],
    ["endpanel", FORCED, ".keyrow[data-set]::before", "background: CanvasText;"],
    ["frame", FORCED, ".frame, .frame__body > *", "outline: 1px solid CanvasText; outline-offset: -1px;"],
    ["frame", FORCED, ".widthhandle::after", "background: Highlight;"],
    ["frame", FORCED, ".widthhandle:hover::after, .widthhandle:focus-visible::after, .widthhandle[data-dragging]::after", "opacity: 1;"],
    ["frame", FORCED, "button.topbar__logo, button.status__item", "border: 1px solid ButtonBorder;"],
    ["glow", FORCED, ".glow", HIDDEN],
    ["inspect", FORCED, "button.outline__row[aria-current]::before", "inset-block: 0; inset-inline-start: 0; inline-size: 6px;", "background: Highlight;"],
    ["inspect", FORCED, 'button.filehead__inspect[aria-pressed="true"]', "border-color: Highlight;"],
    ["inspect", FORCED, ".data [data-current]", "outline: 1px solid Highlight; outline-offset: -1px;"],
    ["inspect", FORCED, ".filestage [data-outline-current]", "outline: 2px solid Highlight;"],
    ["menu", FORCED, ".palette, .menu__pop, .tooltip", "border: 1px solid CanvasText;"],
    ["menu", FORCED, ".menu__sep", "background: CanvasText;"],
    ["menu", FORCED, ".updatecheck", "border: 1px solid CanvasText;"],
    ["plan", FORCED, ".plan__dot", "background: CanvasText;"],
    ["preview", FORCED, ".data__head > .data__col", "border-color: Canvas;"],
    ["preview", FORCED, ".data tbody tr:hover > *, .data tbody tr:hover::after", "background: Canvas;"],
    ["preview", FORCED, ".data__frame::before, .data__frame::after, .data__frame[data-more-below] > .data__scroll::after", HIDDEN],
    ["preview", FORCED, ".typecard", "border: 1px solid CanvasText;"],
    ["preview", FORCED, 'button.data__typebtn[aria-expanded="true"], button.data__corner[aria-expanded="true"]', "outline: 1px solid Highlight;"],
    ["preview", FORCED, ".slidemap__grid > li", "border: 1px solid CanvasText;"],
    ["preview", FORCED, '.slidemap__grid > li[data-mark="unsupported"]', "border-width: 3px;"],
    ["sessions", FORCED, "button.runlist__row[aria-current]::before", "inset-block: 0;", "inline-size: 6px;", "background: Highlight;"],
    ["terminal", FORCED, ".term__hide", "border: 1px solid ButtonBorder;"],
  ],
  "keeps a settings row as tall as its text in a panel that scrolls": [
    ["endpanel", "", ".set--apart", "flex: none;"],
  ],
  "shows focus where no edge or neighbour cuts the ring": [
    ["calm", "", ".targetlist__list, .adjust", FOCUS_ROOM],
    ["calm", "", ".npop", FOCUS_ROOM],
    ["endpanel", "", ".endpanel__body", "padding: calc(var(--focus-w) + var(--focus-offset)) 16px 16px;", FOCUS_ROOM],
    ["endpanel", "", ".endpanel__body:is(:focus-visible, :has(> :is(.help, .notices):focus-visible))", "outline-offset: calc(-1 * var(--focus-w));"],
    ["endpanel", "", ":is(.help, .notices):focus-visible", "outline: none;"],
    ["endpanel", "", ".presetlist > li", "gap: var(--s-2xs);"],
    ["endpanel", "", ".presetnew", "gap: var(--s-2xs);"],
    ["endpanel", "", ".keyedit", "gap: var(--s-2xs);"],
    ["frame", "", ".status__item:focus-visible", "outline-offset: calc(-1 * var(--focus-w));"],
    ["inspect", "", ".inspect__settings", FOCUS_ROOM],
    ["inspect", "", ".outline__row:focus-visible", "outline: 2px solid var(--v8-tx);"],
    ["menu", "", ".menu__pop", "padding-block: 6px;"],
    ["plan", stage("< 640px"), ".plan__table td:has(.plan__acts)", "overflow: visible;"],
    ["preview", "", ".data__alltext:has(:focus-visible)", "outline: var(--focus-w) solid var(--focus-ring);"],
    ["preview", "", ".data__frame:has(> .data__scroll:focus-visible)", "outline: var(--focus-w) solid var(--focus-ring);"],
    ["preview", "", ".data__scroll:focus-visible", "outline: none;"],
    ["preview", "", ".slidemap:focus-visible", "outline: var(--focus-w) solid var(--focus-ring)"],
    ["sessions", "", "button.runlist__row:focus-visible", "outline: 2px solid var(--v8-tx);"],
    ["shell", "", ".app:has(> .filestage > .bar:is([data-flows], :focus-within))", "scroll-padding-block-end: var(--s-3xs);"],
    ["terminal", "", ".term :is(.o, .ln):focus-visible", "outline-offset: calc(-1 * var(--focus-w));"],
  ],
  "keeps every target large enough and apart": [
    ["bar", "", ".bar button, .bar select", "min-block-size: var(--control-h-sm);"],
    ["bar", "", ".bar button.switch", "min-block-size: 0;"],
    ["calm", "", ".bar button.adjust__reset", "min-block-size: 24px;"],
    ["calm", "", ".bar button.npop__action", "min-block-size: 24px;", "margin-block: calc((1lh - 24px) / 2);"],
    ["frame", "", ".status", "gap: 4px 2px;"],
    ["frame", "", ".status__kept > .status__item", "block-size: 24px;"],
    ["inspect", "", "button.inspect__reset", "min-block-size: 24px;"],
    ["inspect", "", ".inspect__body button.npop__action", "min-block-size: 24px;", "margin-block: calc((1lh - 24px) / 2);"],
    ["menu", "", "button.menu__item", "min-block-size: 32px;"],
    ["panels", "", ".filehead__tools > button, .filehead__tools > .tooltip-anchor > button", "min-block-size: 28px;"],
    ["preview", "", "button.data__typebtn, button.data__corner", "inline-size: 24px;", "block-size: 24px;"],
    ["preview", "", ".data__col", "min-block-size: 24px;"],
    ["preview", "", ".data__head > .data__col", "min-inline-size: 24px;"],
    ["stage", "", "button.start__formats", "min-block-size: 24px;", "margin-block: calc((1lh - 24px) / 2);"],
  ],
  "decides what gives way in the bar": [
    ["bar", "", ".bar__row > button, .bar__row > .tooltip-anchor > button, .bar__row > .targetlist", "flex: none;"],
    ["bar", "", ".bar__estimate", "flex: none; white-space: nowrap;"],
    ["bar", "", ".bar__row:has(> .targetlist)", "flex-wrap: nowrap;"],
    ["bar", "", ".bar__grow ~ .bar__acts", "flex-wrap: nowrap; min-inline-size: 0;"],
    ["bar", "", ".bar__acts, .bar__grow + *, .bar__row > :is(.bar__grow, .bar__figures) + .tooltip-anchor > *", "margin-inline-start: auto;"],
    ["bar", "", ".bar__res", "flex: 1 1 12ch;", "overflow: hidden;"],
    ["bar", "", ".bar__path", ELLIPSIS],
    ["bar", "", ".bar button.bar__claim", "white-space: normal;"],
    ["bar", "", ".bar__failure", "flex: 1 1 min(240px, 100% - var(--icon-md) - var(--s-2xs));"],
    ["bar", "", ".bar__failure > p", ANYWHERE],
    ["bar", stage("< 860px"), ".bar__row > .bar__res", "order: 1; flex: 1 1 100%;"],
    ["bar", stage("< 860px"), ".plan ~ .bar__estimate:has(+ .bar__acts > .ntoken-anchor)", HIDDEN],
    ["bar", stage("< 720px"), ".bar__estimate", HIDDEN],
    ["bar", stage("< 640px"), ".bar__row:has(> .targetlist)", "flex-wrap: wrap;"],
    ["bar", stage("< 480px"), ".bar__check", "grid-template-columns: minmax(0, 1fr);"],
    ["calm", "", ".filestage > .bar[data-flows]", "position: relative;"],
    ["calm", "", ".ntoken-anchor", "min-inline-size: 72px;"],
    ["calm", "", ".ntoken__more", "flex: none;"],
    ["calm", "", ".ntoken__title", ELLIPSIS],
    ["calm", "", ".bar .ntoken", "max-inline-size: 400px;"],
    ["calm", "", ".plan:has(.planline)", "min-inline-size: 48px;"],
    ["calm", "", ".planline__more", "flex: none;"],
    ["calm", "", ".planline__part", "max-inline-size: 100%;"],
    ["calm", "", ".planline__part > bdi", ELLIPSIS],
    ["calm", "", '.planline[data-cut="text"] > .planline__more', "visibility: hidden;"],
    ["calm", stage("< 640px"), ".bar .planline", HIDDEN],
    ["calm", stage("< 640px"), ".bar__acts:has(> .ntoken-anchor)", "flex: 1000 1 auto;"],
    ["calm", stage("< 640px"), ".bar__acts > .ntoken-anchor", "flex-grow: 1; inline-size: 190px; max-inline-size: max-content;"],
    ["plan", "", ".plan__acts", "margin-inline-start: auto;"],
    ["plan", stage("< 640px"), ".plan__acts", "flex: 1 0 100%;"],
    ["plan", stage(">= 860px"), ".filestage:has(.plan__table) .bar__res", "flex-basis: 24ch;"],
    ["plan", stage("< 640px"), ".plan__table ~ .bar .planline", "display: inline-flex;"],
    ["plan", stage("< 640px"), ".plan__table ~ .bar .planline__part:not([data-set], [data-place])", HIDDEN],
    ["plan", stage("< 640px"), ".plan__table ~ .bar .planline__parts", "block-size: auto;"],
    ["plan", stage("< 640px"), ".plan__table ~ .bar .planline__part", "white-space: normal;"],
    ["plan", stage("< 640px"), ".plan__table ~ .bar .planline__part::before", "content: none;"],
  ],
  "keeps popovers and menus whole inside the window": [
    ["calm", "", ".bar", "position: relative;"],
    ["calm", "", ".targetlist__list, .adjust", "inset-block-end: calc(100% - 6px);"],
    ["calm", "", ".adjust", `max-block-size: ${POPOVER_HEIGHT}70dvh);`],
    ["calm", "", ".npop", `max-block-size: ${POPOVER_HEIGHT}70dvh);`],
    ["calm", "", ".targetlist__list", `max-block-size: ${POPOVER_HEIGHT}min(320px, 60dvh));`],
    ["calm", stage("< 640px"), ".adjust, .npop", "inset-inline: var(--s-sm);", "inline-size: auto;"],
    ["menu", "", ".menu__pop", "position: fixed;", "max-inline-size: calc(100vw - 32px);", "max-block-size: calc(100dvh - 16px);", "overflow-y: auto;"],
    ["preview", "", ".typecard", "position: fixed; inset: 0 auto auto 0;"],
    ["preview", "", ".typecard:not([data-open])", HIDDEN],
    ["terminal", "", ".term", "z-index: 1;"],
    ["terminal", "", ".frame__main > .stage:has(.menu__pop)", "z-index: 2;"],
  ],
  "wraps or scrolls instead of squeezing": [
    ["calm", stage("<= 480px"), '.adjust__row .field select, .adjust__row .field input[type="text"], .adjust__row .field input[type="number"], .adjust__row .field input[type="range"]', "inline-size: 100%;"],
    ["inspect", SETTINGS_296, '.inspect__group .adjust__row .field select, .inspect__group .adjust__row .field input[type="text"], .inspect__group .adjust__row .field input[type="number"]', "inline-size: 100%;"],
    ["bar", "", ".bar__estimate, .bar__plan, .bar__assure, .bar__note", ANYWHERE],
    ["calm", "", ".nline__text", "overflow-wrap: break-word;"],
    ["calm", stage("<= 480px"), ".adjust__row .field:has(> select, > input)", "grid-template: none / minmax(0, 1fr);", "row-gap: var(--s-3xs);"],
    ["controls", "", "select", ELLIPSIS],
    ["controls", "", ".seg", "flex-wrap: wrap;"],
    ["controls", "", ".tabs", "flex-wrap: wrap;"],
    ["endpanel", "", ".routes thead th", "white-space: normal;"],
    ["endpanel", "", ".routes th:first-child", "padding-inline-end: 8px;"],
    ["endpanel", "", ".routes .pick", "min-inline-size: 116px;"],
    ["endpanel", "", ".presetlist > li", "flex-wrap: wrap;"],
    ["endpanel", "", ".presetlist > li > :first-child", "flex: 1 0 100%;"],
    ["endpanel", "", ".presetlist__name > bdi", ANYWHERE],
    ["endpanel", "", ".presetnew", "display: flex; flex-wrap: wrap;"],
    ["endpanel", "", ".presetnew > label", "flex: 1 0 100%;"],
    ["endpanel", "", ".presetnew > input", "flex: 1 1 140px;"],
    ["endpanel", "", "button.setnav__row", "white-space: normal;"],
    ["endpanel", "", "button.keyrow", "white-space: normal;"],
    ["endpanel", "", ".endpanel__head", "min-block-size: 52px;"],
    ["endpanel", "", ".endpanel__head > h2", "min-inline-size: min-content;", "overflow-wrap: break-word;"],
    ["endpanel", "", ".endpanel__crumb", "flex: 0 1 24px; min-inline-size: 14px;"],
    ["endpanel", "", ".set:has(> .pick)", "grid-template-columns: minmax(min-content, 1fr) minmax(0, 182px);"],
    ["endpanel", "", ".frame .pick > select", "appearance: none; inline-size: 100%; min-inline-size: 0;", "overflow: hidden;"],
    ["feedback", "", ".status-line", ANYWHERE],
    ["frame", "", ".frame__body", "min-inline-size: 0;"],
    ["frame", "", ".status__kept > p", "max-block-size: 20dvh; overflow-y: auto;"],
    ["frame", FRAME_560, ".topbar__new", HIDDEN],
    ["frame", FRAME_400, ".status", "flex-wrap: wrap; block-size: auto;"],
    ["frame", FRAME_400, ".topbar", "gap: 0;"],
    ["inspect", LOW, '.inspect__body[data-inspect="settings"]', "overflow-y: auto;"],
    ["inspect", LOW, ".inspect__settings", "flex: none; overflow: visible;"],
    ["inspect", "", ".inspect__settings", "container: settings / inline-size;"],
    ["inspect", SETTINGS_296, ".inspect__group .adjust__row .field:has(> select, > input)", "grid-template: none / minmax(0, 1fr);"],
    ["inspect", "", ".inspect__tools", "flex-wrap: wrap;"],
    ["inspect", "", ".inspect__find", "flex: 1 1 124px;"],
    ["inspect", "", ".outline__rows[data-numbered] .outline__row", "grid-template-columns: 16px max-content minmax(0, 1fr);"],
    ["inspect", "", ".outline__differ, .outline__note", "max-inline-size: 9em;"],
    ["menu", "", ".menu__head", ANYWHERE],
    ["menu", "", ".tooltip", "max-inline-size: 280px;", "overflow-wrap: break-word;"],
    ["menu", "", ".palette__option", "display: flex; flex-wrap: wrap;"],
    ["menu", "", ".palette__option > bdi", "max-inline-size: 100%;", ANYWHERE],
    ["menu", "", ".palette__hint", ANYWHERE],
    ["panels", "", ".filehead__tools", "flex: none;"],
    ["panels", "", ".filehead > div:first-child", "flex: 1 1 16rem;"],
    ["plan", "", ".plan__status", ANYWHERE],
    ["plan", "", ".plan__failed th, .plan__failed td", ANYWHERE],
    ["plan", "", ".plan__name > span:not(.icon):not(.plan__dot)", ANYWHERE],
    ["plan", "", ".plan__path", ANYWHERE],
    ["plan", "", ".plan__kind .plan__name > span:not(.icon):not(.plan__disclose)", "white-space: normal;", ANYWHERE],
    ["plan", stage("<= 520px"), ".plan__kind .plan__name", "flex-wrap: wrap;", "inline-size: calc(100% + 7ch);"],
    ["plan", stage("<= 520px"), ".plan__kind > th", "overflow: visible;"],
    ["plan", stage("<= 520px"), ".plan__kind .plan__name > span:not(.icon):not(.plan__disclose)", "flex: 1 0 100%;"],
    ["plan", stage("<= 520px"), ".plan__kind .plan__name > .icon", HIDDEN],
    ["preview", "", ".bar__refused > .bar__res", ANYWHERE],
    ["preview", "", ".bar__refused > .bar__res > span > span", "white-space: nowrap;"],
    ["preview", "", ".bar__refused ~ .tooltip-anchor > button", "max-inline-size: 100%;", "white-space: normal;"],
    ["preview", "", ".typecard", ANYWHERE],
    ["preview", "", ".factlist td > .factlist__text", ANYWHERE, "inline-size: max-content; max-inline-size: 320px;"],
    ["preview", stage("< 400px"), ".filestage > .data", "flex-basis: 14rem;"],
    ["preview", stage("< 360px"), ".kv > div", "grid-template-columns: minmax(0, 1fr);"],
    ["shell", stage("< 400px"), ".app", "padding-inline: var(--s-sm);"],
    ["stage", "", ".filestage > .field > select", "max-inline-size: 100%;"],
  ],
  "lets each preview scroll by itself inside the stage": [
    ["preview", "", ".filestage > :is(.data, .document-preview, .slidemap, .image-preview)", "flex: 1 1 9rem;", "max-block-size: max-content;"],
    ["preview", `${stage(">= 400px")} and (block-size >= 400px)`, ".filestage[data-readback] > :is(.data, .document-preview, .slidemap)", "flex-basis: 6rem;"],
    ["preview", "", ".data", "display: grid; grid-template-columns: minmax(0, 1fr); align-content: start;"],
    ["preview", "", ".data__frame", "max-block-size: 100%;"],
    ["preview", "", ".image-preview canvas", "max-block-size: 100%;"],
    ["preview", "", ".picpair", "grid-auto-rows: minmax(0, max-content);"],
    ["preview", "", ".picpair__fig", "min-block-size: 0;"],
    ["preview", "", ".picpair__box", "min-block-size: 0;"],
    ["preview", stage("< 640px"), '.filestage > .picpair[data-count="2"]', "flex-basis: 22rem;"],
    ["preview", "", ".data__scroll", "overscroll-behavior: contain auto;", "position: relative;"],
    ["preview", "", ".slidemap", "overscroll-behavior: contain auto;", "overflow: auto"],
    ["preview", "", ".document-preview", "position: relative", "grid-auto-rows: max-content;"],
    ["preview", "", ".document-preview > *", "scroll-margin-block-end: 8rem;"],
    ["preview", "", ".document-preview pre", "white-space: pre-wrap;", ANYWHERE],
    ["preview", "", ".data thead th", "position: sticky;", "inset-block-start: 0;"],
    ["preview", "", ".data thead tr::after", "position: sticky; inset-block-start: 0;"],
    ["preview", "", ".data .data__row", "position: sticky;", "inset-inline-start: 0;"],
    ["preview", "", ".data tr::after", 'content: ""; display: table-cell; inline-size: 100%;'],
    ["preview", "", ".data__frame::before, .data__frame::after", "inset-block: 0 var(--bar-h, 0px);"],
    ["preview", "", ".data__frame::after", "inset-inline-end: var(--bar-w, 0px);"],
    ["preview", "", ".data__frame[data-more-below] > .data__scroll::after", "position: sticky;", "--fade-below: 24px;", "block-size: var(--fade-below);", "margin-block-start: calc(var(--fade-below) * -1);"],
    ["preview", "@container stage (block-size >= 480px)", ".data__frame[data-more-below] > .data__scroll::after", "--fade-below: calc(var(--data-row-h) * 4 / 3);"],
  ],
  "sizes the islands": [
    ["stage", "", ".stage", "container: stage / size;"],
    ["stage", "", ".start", "flex: 1 0 auto;", "justify-content: center;"],
    ["shell", "", ".app", "overflow: hidden auto;"],
    ["menu", "", ".palette[open]", "display: flex; flex-direction: column;"],
    ["menu", "", ".palette > :not(.palette__list)", "flex: none;"],
    ["sessions", "", ".frame__body > .runlist", "inline-size: var(--list-w, 240px);"],
    ["endpanel", "", ".frame__body > .endpanel", "inline-size: var(--panel-w, clamp(280px, 100% - 488px, 380px));"],
    ["endpanel", FRAME_560, ".frame__body > .endpanel", "inline-size: 380px;"],
    ["frame", "", ".widthhandle", "position: absolute;", "cursor: col-resize;", "touch-action: none;"],
    ["frame", "", '.widthhandle[data-side="list"]', "inset-inline-start: var(--list-w, 240px);"],
    ["frame", "", '.widthhandle[data-side="panel"]', "inset-inline-end: var(--panel-w, 380px);"],
    ["frame", "", '.frame[data-maximized="true"] .frame__body', "padding: 0;"],
    ["frame", "", '.frame[data-maximized="true"] .widthhandle', "margin-inline: 0;"],
    ["frame", "", ":root[data-resizing]", "user-select: none;"],
    ["glow", "", '.frame[data-maximized="true"] .glow', HIDDEN],
    ["terminal", "", ".frame__main > .stage", "min-block-size: min(100% - 40px - var(--s-2xs), var(--dock-h, 0px) + 6rem);"],
    ["terminal", "", ".term", "flex: 0 1 auto;", "min-block-size: 40px;", "container: term / size;"],
    ["terminal", "", ".term__head", "min-block-size: 40px;"],
    ["terminal", "@container term (block-size < 72px)", ".term__body", "visibility: hidden;"],
    ["terminal", "@keyframes term-open", "from", "block-size: 0; min-block-size: 0;"],
    ["terminal", "@keyframes term-close", "to", "block-size: 0; min-block-size: 0;"],
    ["terminal", "", ".term .ln", "white-space: nowrap;", ELLIPSIS, "overflow: hidden;"],
    ["terminal", "", ".term .ln:is(.cmd, [data-cut])", "display: flex;", "white-space: pre;"],
    ["terminal", "", ".term .ln[data-cut] > :not(:last-child)", "flex: 1 0 30%;", "min-inline-size: 0;", "max-inline-size: max-content;"],
    ["terminal", "", ".term .res[data-cut] > :not(:last-child)", "flex-basis: 20%;"],
    ["terminal", "", ".term .ln bdi, .term .ln__facts", "overflow: hidden;", ELLIPSIS],
  ],
  "holds in both directions of writing": [
    ["calm", "", ".planline__part[data-set] > bdi", "order: 1;"],
    ["bar", "", ".bar__path::before", 'content: "\\200E";'],
    ["calm", "", ".adjust__path", "direction: ltr;"],
    ["calm", "", ':root[dir="rtl"] .adjust__path', "justify-content: flex-end;"],
    ["endpanel", "", ".about__build", START_EDGE],
    ["endpanel", "", ".about__build, .help__command", "user-select: text;"],
    ["inspect", "", ".outline__name", START_EDGE],
    ["menu", "", ".palette__option > bdi", START_EDGE],
    ["menu", "", ".updatecheck__url", "overflow-wrap: anywhere;", "user-select: text;", START_EDGE],
    ["preview", "", ".factlist__text", "unicode-bidi: isolate"],
    ["preview", "", ".reading__list", "padding-inline: var(--s-lg);"],
    ["sessions", "", ".runlist__name", START_EDGE],
  ],
  "ends an item with a dot no reader says, so a wrapped line never starts with one": [
    ["base", "", ".meta", "flex-wrap: wrap;"],
    ["base", "", ".meta > li:not(:last-child)::after", DOT],
    ["preview", "", ".data__caption", "flex-wrap: wrap;"],
    ["preview", "", ".pdftables__rule > :not(:last-child)::after, .inspect__caption > :not(:last-child)::after, .data__caption > :not(:last-child)::after", DOT],
    ["preview", stage("< 360px"), ".data__caption > .data__check::after", "content: none;"],
    ["inspect", "", ".inspect__caption", "flex-wrap: wrap;"],
    ["bar", "", ".bar__proof", "flex-wrap: wrap;"],
    ["bar", "", ".bar__proof > span:not(:last-child)::after", DOT],
    ["bar", "", ".bar__plan:has(+ .bar__assure)::after", DOT],
    ["bar", stage("< 360px"), ".bar__proof > span:has(.bar__claim)::after", "content: none;"],
    ["calm", "", ".planline__part + .planline__part::before", DOT],
    ["calm", "", ".nline__title:not(:last-child)::after", DOT.replaceAll("·", "·\\200B")],
    ["plan", "", ".plan__disclose:empty::before", 'content: "\\200b"; content: "\\200b" / "";'],
  ],
  "keeps quiet text at 4.5:1 on a hovered, open or selected ground": [
    ["calm", "", '.ntoken:hover > .ntoken__more, .ntoken[aria-expanded="true"] > .ntoken__more', "color: var(--v8-cell);"],
    ["sessions", "", ".runlist__row[aria-current] > .runlist__to", "color: var(--v8-cell);"],
  ],
  "stands marks, tabs and buttons level with the first line beside them": [
    ["bar", "", ".bar__mark:has(+ .bar__failure)", "align-self: flex-start;"],
    ["bar", "", ".bar__row:has(> .bar__refused)", "align-items: flex-start;"],
    ["bar", "", ".bar__mark:has(+ .bar__refused)", "margin-block-start: 6px;"],
    ["preview", "", ".bar__refused", "align-items: flex-start;", "margin-block-start: calc((var(--control-h-sm) - 1lh) / 2);"],
    ["inspect", "", ".inspect__head", "align-items: flex-start;", "padding-block: 12px 0;"],
    ["inspect", "", ".inspect__head .tabs__tab", "block-size: 40px;", "padding-block-end: 12px;"],
    ["plan", "", ".plan__name > .plan__mark", "align-self: flex-start; block-size: 1lh;"],
  ],
  "tells names, notes and failures apart by their colour": [
    ["bar", "", '.bar[data-face="failed"] .bar__mark, .bar__mark:has(+ .bar__failure)', "color: var(--v8-err);"],
    ["inspect", "", ".outline__row", "color: var(--v8-cell);"],
    ["inspect", "", ".outline__row > .icon", "color: var(--v8-mut);"],
    ["plan", "", ".plan__num", "color: var(--v8-mut);"],
  ],
  "paints the line under the heads of a folder's tables once": [
    ["plan", "", ".plan__table table", "border-collapse: separate; border-spacing: 0;"],
    ["plan", "", ".plan__failed table", "border-collapse: separate; border-spacing: 0;"],
  ],
  "lets a press through a tooltip to the control under it": [
    ["menu", "", ".tooltip", "pointer-events: none;"],
  ],
  "draws a drop-down list on Linux as on Windows, because the one of GTK cuts its words": [
    ["controls", "", '.frame[data-platform="linux"] select', "appearance: none;", "overflow: hidden;", "padding-inline-end: 22px;", "background-position: right 12px center, right 8px center;"],
    ["controls", "", ':root[dir="rtl"] .frame[data-platform="linux"] select', "background-position: left 8px center, left 12px center;"],
  ],
  "gives columns of numbers figures of one width": [
    ["preview", "", '.data :is(.data__row, td[data-type="integer"], td[data-type="float"], [data-number])', "font-variant-numeric: tabular-nums;"],
  ],
  "draws a button that cannot run like a disabled one": [
    ["controls", "", 'button:disabled, button[aria-disabled="true"]', "opacity: 0.5;"],
  ],
};

for (const [why, guards] of Object.entries(GUARDS)) {
  it.each(guards)(`${why}: %s.css %s %s`, (name, scope, selector, ...declared) => {
    for (const text of declared) expect(rule(name, scope, selector)).toContain(text);
  });
}

const CUT = /text-overflow|white-space: nowrap|overflow: hidden/;

it.each<[string, string, string, RegExp]>([
  ["bar", "", ".bar__failure > p", CUT],
  ["bar", "", ".bar__estimate, .bar__plan, .bar__assure, .bar__note", CUT],
  ["bar", "", ".bar__res", /tabular-nums/],
  ["bar", "", '.bar[data-face="failed"] .bar__mark, .bar__mark:has(+ .bar__failure)', /align-self/],
  ["calm", "", ".nline__text", /overflow-wrap: anywhere|text-overflow|white-space: nowrap|overflow: hidden/],
  ["controls", FORCED, 'button.seg__item[aria-checked="true"]', /outline/],
  ["endpanel", "", ".routes th, .routes td", /overflow-wrap|text-overflow|white-space: nowrap|overflow: hidden/],
  ["endpanel", "", ".routes", /table-layout/],
  ["endpanel", "", ".presetlist__name > bdi", CUT],
  ["feedback", "", ".status-line", CUT],
  ["inspect", FORCED, 'button.filehead__inspect[aria-pressed="true"]', /outline/],
  ["menu", "", ".menu__head", CUT],
  ["menu", "", ".palette__option > bdi", CUT],
  ["menu", "", ".tooltip", /overflow-wrap: anywhere|display: flex|text-overflow|white-space: nowrap|overflow: hidden/],
  ["plan", "", ".plan__status", CUT],
  ["plan", "", ".plan__name > span:not(.icon):not(.plan__dot)", CUT],
  ["plan", "", ".plan__path", CUT],
  ["preview", "", ".bar__refused > .bar__res", CUT],
  ["preview", "", ".factlist td > .factlist__text", CUT],
  ["preview", "", ".document-preview pre", /overflow-x/],
  ["preview", "", ".data table", /tabular-nums/],
  ["preview", "", ".data__scroll", /(?:^| |-)block-size/],
  ["preview", "", ".document-preview", /(?:^| |-)block-size/],
  ["preview", "", ".slidemap", /(?:^| |-)block-size/],
  ["terminal", "", ".term__head", /(?:^| )block-size/],
])("%s.css %s %s declares nothing that matches the pattern after it", (name, scope, selector, pattern) => {
  expect(rule(name, scope, selector)).not.toMatch(pattern);
});

it.each([
  ["bar", /@media \((max|min)-width|\.bar__proof[^{]*::before \{[^}]*content: "·"/],
  ["calm", /@media \((max|min)-width|@container frame|\.(targetlist|plan)\b[^{]*\{[^}]*position: relative/],
  ["base", /\.meta[^{]*::before \{[^}]*content: "·"/],
  ["preview", /\.data__caption[^{]*::before|--dock-h|\.factlist td \{[^}]*text-overflow|\.paperpages:focus-visible \{[^}]*outline-offset: calc\(-1/],
  ["frame", /\.topbar__logo[^{]*\{[^}]*display: none/],
  ["endpanel", /\.presetlist[^}]*(?:nowrap|ellipsis)|\.set > \.set__sub \{/],
  ["inspect", /\.inspect__head \.iconbtn/],
])("%s.css holds nothing that would undo the rules above", (name, pattern) => {
  expect(sheet(name)).not.toMatch(pattern);
});

it("gives an aria-disabled button no hover or pressed fill", () => {
  const states = sheet("controls").match(/button[.\w]*:(?:hover|active)[^{]*\{/g) ?? [];
  expect(states).toHaveLength(7);
  for (const state of states) expect(state).toContain(':not([aria-disabled="true"])');
});

it.each([
  ["calm", ".npop {", "@container stage (inline-size < 640px)"],
  ["preview", "grid-template-columns: 112px minmax(0, 1fr);", "@container stage (inline-size < 360px)"],
])("keeps the narrow layout of %s.css after the rules it overrides", (name, base, narrow) => {
  expect(sheet(name)).toContain(base);
  expect(sheet(name).indexOf(narrow)).toBeGreaterThan(sheet(name).indexOf(base));
});

it("leaves no gap at the start of the macOS top bar, which lies under its native title bar", () => {
  expect(rule("frame", "", '.frame[data-platform="macos"] .topbar')).toBe("padding-inline-end: var(--s-2xs);");
});

it("lets the middle row of the frame shrink to nothing", () => {
  expect(sheet("frame")).toContain("grid-template-rows: 40px minmax(0, 1fr) auto;");
});

it("stops every animation and transition under reduced motion", () => {
  expect(rule("motion", "@media (prefers-reduced-motion: reduce)", "*, ::before, ::after")).toBe(
    "animation: none !important; transition: none !important; scroll-behavior: auto !important;",
  );
});

it("leaves the outline to focus in the forced colours of the two lists", () => {
  for (const name of ["sessions", "inspect"]) {
    const rows = [...rules].filter(([key]) => key.startsWith(`${name}|${FORCED}|`) && /runlist|outline__row/.test(key));
    expect(rows.length).toBeGreaterThan(0);
    for (const [key, body] of rows) expect(body, key).not.toMatch(/(?:^| )outline:/);
  }
});

describe("which part lies over which", () => {
  const layer = (name: string, selector: string) => Number(/z-index: (\d+);/.exec(rule(name, "", selector))![1]);
  const card = layer("preview", ".data thead th:has(.typecard[data-open])");
  const fades = [".data__frame::before, .data__frame::after", ".data__frame[data-more-below] > .data__scroll::after"].map((selector) => layer("preview", selector));

  it("puts the bar over the table and its fades, and under an open type card", () => {
    const bar = layer("bar", ".filestage > .bar");
    expect(bar).toBeGreaterThan(layer("preview", ".data thead .data__row"));
    for (const fade of fades) expect(bar).toBeGreaterThanOrEqual(fade);
    expect(bar).toBeLessThan(card);
  });

  it("puts an open type card over the fades, and the bar over the card while a popover of the bar is open", () => {
    for (const fade of fades) expect(card).toBeGreaterThan(fade);
    expect(layer("bar", ".filestage > .bar:has(.npop, .adjust, .targetlist__list)")).toBeGreaterThan(card);
  });
});

it("shrinks the plan line before the notice token", () => {
  const shrink = (selector: string) => Number(/flex: \d+ (\d+) /.exec(rule("calm", "", selector))![1]);
  expect(shrink(".plan")).toBeGreaterThanOrEqual(10000 * shrink(".ntoken-anchor"));
});

it("keeps the gap and the line height that each slide row counts, in both scripts", () => {
  expect(rule("preview", "", ".slidemap__grid")).toContain("gap: var(--s-2xs)");
  expect(sheet("brand-tokens")).toContain("--s-2xs: 8px;");
  expect(Math.max(...[...sheet("tokens").matchAll(/--type-(?:meta|caption): 400 12px\/(\d+)px/g)].map(([, px]) => Number(px)))).toBe(20);
});
