const IDENT_START = /[\p{L}_]/u;
const IDENT_PART = /[\p{L}\p{N}_]/u;
const RAW_STRING = /b?r(#*)"/y;
const TEST_ATTRIBUTE = /^(?:[A-Za-z_]\w*::)*test(?:\(.*\))?$/;
const TEST_MODULE = /^(?:.*_)?tests$/;
const VISIBILITY_SCOPES = new Set(["super", "crate", "self", "in"]);
const CLOSERS = new Set([")", "]", "}"]);

function joinContinuations(literal) {
  let out = "";
  for (let at = 0; at < literal.length; at++) {
    if (literal[at] !== "\\") {
      out += literal[at];
      continue;
    }
    if (literal[at + 1] === "\n") {
      at += 2;
      while (/\s/.test(literal[at] ?? "")) at++;
      at--;
      continue;
    }
    out += literal[at] + (literal[at + 1] ?? "");
    at++;
  }
  return out;
}

export function tokenize(source) {
  const text = source.replace(/\r\n?/g, "\n");
  const tokens = [];
  const length = text.length;
  let index = 0;
  let line = 1;

  const push = (value, kind, startLine) => tokens.push({ text: value, kind, line: startLine, endLine: line });

  const skipQuoted = (from, quote) => {
    let at = from + 1;
    while (at < length && text[at] !== quote) {
      if (text[at] === "\\") {
        at++;
        if (text[at] === "\n") line++;
      } else if (text[at] === "\n") line++;
      at++;
    }
    return at + 1;
  };

  while (index < length) {
    const char = text[index];
    if (char === "\n") {
      line++;
      index++;
      continue;
    }
    if (/\s/.test(char)) {
      index++;
      continue;
    }
    const startLine = line;
    if (char === "/" && text[index + 1] === "/") {
      let end = text.indexOf("\n", index);
      if (end < 0) end = length;
      push(text.slice(index, end).trimEnd(), "comment", startLine);
      index = end;
      continue;
    }
    if (char === "/" && text[index + 1] === "*") {
      let depth = 1;
      let at = index + 2;
      while (at < length && depth > 0) {
        if (text.startsWith("/*", at)) {
          depth++;
          at += 2;
        } else if (text.startsWith("*/", at)) {
          depth--;
          at += 2;
        } else {
          if (text[at] === "\n") line++;
          at++;
        }
      }
      const body = text
        .slice(index, at)
        .split("\n")
        .map((part) => part.trim())
        .join("\n");
      push(body, "comment", startLine);
      index = at;
      continue;
    }
    if (char === "r" || char === "b") {
      RAW_STRING.lastIndex = index;
      const raw = RAW_STRING.exec(text);
      if (raw) {
        const closing = `"${raw[1]}`;
        const bodyStart = index + raw[0].length;
        let end = text.indexOf(closing, bodyStart);
        end = end < 0 ? length : end + closing.length;
        for (let at = bodyStart; at < end; at++) if (text[at] === "\n") line++;
        push(text.slice(index, end), "string", startLine);
        index = end;
        continue;
      }
      if (char === "b" && text[index + 1] === '"') {
        const end = skipQuoted(index + 1, '"');
        push(joinContinuations(text.slice(index, end)), "string", startLine);
        index = end;
        continue;
      }
    }
    if (char === '"') {
      const end = skipQuoted(index, '"');
      push(joinContinuations(text.slice(index, end)), "string", startLine);
      index = end;
      continue;
    }
    const quoteAt = char === "b" && text[index + 1] === "'" ? index + 1 : index;
    if (text[quoteAt] === "'") {
      const next = text.codePointAt(quoteAt + 1);
      const width = next > 0xffff ? 2 : 1;
      if (text[quoteAt + 1] === "\\" || text[quoteAt + 1 + width] === "'") {
        const end = skipQuoted(quoteAt, "'");
        push(text.slice(index, end), "char", startLine);
        index = end;
        continue;
      }
      let end = quoteAt + 1;
      while (end < length && IDENT_PART.test(text[end])) end++;
      push(text.slice(index, end), "lifetime", startLine);
      index = end;
      continue;
    }
    if (IDENT_START.test(char)) {
      let end = index + 1;
      while (end < length && IDENT_PART.test(text[end])) end++;
      push(text.slice(index, end), "ident", startLine);
      index = end;
      continue;
    }
    if (/[0-9]/.test(char)) {
      let end = index + 1;
      while (end < length && IDENT_PART.test(text[end])) end++;
      push(text.slice(index, end), "number", startLine);
      index = end;
      continue;
    }
    const width = text.codePointAt(index) > 0xffff ? 2 : 1;
    push(text.slice(index, index + width), "punct", startLine);
    index += width;
  }
  return tokens;
}

function withoutInnerDocs(tokens) {
  return tokens.filter((token) => !(token.kind === "comment" && (token.text.startsWith("//!") || token.text.startsWith("/*!"))));
}

function withoutVisibility(tokens) {
  const out = [];
  for (let at = 0; at < tokens.length; at++) {
    const token = tokens[at];
    if (token.kind !== "ident" || token.text !== "pub") {
      out.push(token);
      continue;
    }
    if (tokens[at + 1]?.text === "(" && VISIBILITY_SCOPES.has(tokens[at + 2]?.text)) {
      let depth = 0;
      let end = at + 1;
      do {
        if (tokens[end].text === "(") depth++;
        if (tokens[end].text === ")") depth--;
        end++;
      } while (depth > 0 && end < tokens.length);
      at = end - 1;
    }
  }
  return out;
}

function closingBraces(tokens) {
  const matches = new Map();
  const stack = [];
  tokens.forEach((token, at) => {
    if (token.kind !== "punct") return;
    if (token.text === "{") stack.push(at);
    if (token.text === "}" && stack.length) matches.set(stack.pop(), at);
  });
  return matches;
}

function dropTrailingAttributes(out) {
  for (;;) {
    if (out.at(-1)?.text !== "]") return;
    let depth = 0;
    let at = out.length - 1;
    for (; at >= 0; at--) {
      if (out[at].text === "]") depth++;
      if (out[at].text === "[") depth--;
      if (depth === 0) break;
    }
    if (at < 1 || out[at - 1].text !== "#") return;
    out.length = at - 1;
  }
}

function withoutModulePlumbing(tokens) {
  const matches = closingBraces(tokens);
  const dropped = new Set();
  const out = [];
  for (let at = 0; at < tokens.length; at++) {
    if (dropped.has(at)) continue;
    const token = tokens[at];
    const isWord = token.kind === "ident" && tokens[at - 1]?.text !== "+" && tokens[at - 1]?.text !== ".";
    if (isWord && token.text === "use") {
      let depth = 0;
      while (at < tokens.length && !(tokens[at].text === ";" && depth === 0)) {
        if (tokens[at].text === "{") depth++;
        if (tokens[at].text === "}") depth--;
        at++;
      }
      dropTrailingAttributes(out);
      continue;
    }
    if (isWord && token.text === "mod" && tokens[at + 1]?.kind === "ident") {
      if (tokens[at + 2]?.text === ";") {
        at += 2;
        dropTrailingAttributes(out);
        continue;
      }
      if (TEST_MODULE.test(tokens[at + 1].text) && tokens[at + 2]?.text === "{" && matches.has(at + 2)) {
        dropped.add(matches.get(at + 2));
        at += 2;
        dropTrailingAttributes(out);
        continue;
      }
    }
    out.push(token);
  }
  return out;
}

function withoutTrailingCommas(tokens) {
  return tokens.filter((token, at) => !(token.text === "," && token.kind === "punct" && CLOSERS.has(tokens[at + 1]?.text)));
}

export function normalise(source) {
  return withoutTrailingCommas(withoutModulePlumbing(withoutVisibility(withoutInnerDocs(tokenize(source)))));
}

function layoutOf(tokens) {
  let layout = "";
  tokens.forEach((token, at) => {
    if (at > 0) layout += token.line === tokens[at - 1].endLine ? " " : "\n";
    layout += token.text;
  });
  return layout;
}

function unitsOf(tokens) {
  const units = [];
  let current = [];
  const flush = () => {
    if (!current.length) return;
    units.push({ key: current.map((token) => token.text).join(" "), layout: layoutOf(current) });
    current = [];
  };
  for (const token of tokens) {
    if (token.kind === "comment") {
      flush();
      current.push(token);
      flush();
      continue;
    }
    if (token.kind === "punct" && token.text === "}") flush();
    current.push(token);
    if (token.kind === "punct" && (token.text === ";" || token.text === "{" || token.text === "}")) flush();
  }
  flush();
  return units;
}

function namesOf(tokens) {
  const fns = [];
  const tests = [];
  let pendingTest = false;
  for (let at = 0; at < tokens.length; at++) {
    const token = tokens[at];
    if (token.text === "#" && tokens[at + 1]?.text === "[") {
      let depth = 0;
      let end = at + 1;
      for (; end < tokens.length; end++) {
        if (tokens[end].text === "[") depth++;
        if (tokens[end].text === "]") depth--;
        if (depth === 0) break;
      }
      const attribute = tokens
        .slice(at + 2, end)
        .map((part) => part.text)
        .join("");
      if (TEST_ATTRIBUTE.test(attribute)) pendingTest = true;
      at = end;
      continue;
    }
    if (token.kind === "ident" && token.text === "fn" && tokens[at + 1]?.kind === "ident") {
      fns.push(tokens[at + 1].text);
      if (pendingTest) tests.push(tokens[at + 1].text);
      pendingTest = false;
      continue;
    }
    if (token.text === ";" || token.text === "{" || token.text === "}") pendingTest = false;
  }
  return { fns, tests };
}

export function analyse(source) {
  const tokens = normalise(source);
  const lines = new Set();
  for (const token of tokens) for (let at = token.line; at <= token.endLine; at++) lines.add(at);
  return { units: unitsOf(tokens), lineCount: lines.size, ...namesOf(tokens) };
}

export function countOf(items) {
  const counts = new Map();
  for (const item of items) counts.set(item, (counts.get(item) ?? 0) + 1);
  return counts;
}

export function compareCounts(oldCounts, newCounts) {
  const onlyOld = [];
  const onlyNew = [];
  for (const [item, count] of oldCounts) {
    const extra = count - (newCounts.get(item) ?? 0);
    if (extra > 0) onlyOld.push([item, extra]);
  }
  for (const [item, count] of newCounts) {
    const extra = count - (oldCounts.get(item) ?? 0);
    if (extra > 0) onlyNew.push([item, extra]);
  }
  const byItem = (left, right) => (left[0] < right[0] ? -1 : left[0] > right[0] ? 1 : 0);
  return { onlyOld: onlyOld.sort(byItem), onlyNew: onlyNew.sort(byItem) };
}

export function rewrapped(oldUnits, newUnits) {
  const layouts = (units) => {
    const byKey = new Map();
    for (const { key, layout } of units) {
      if (!byKey.has(key)) byKey.set(key, []);
      byKey.get(key).push(layout);
    }
    return byKey;
  };
  const oldByKey = layouts(oldUnits);
  const newByKey = layouts(newUnits);
  const found = [];
  for (const [key, oldLayouts] of [...oldByKey].sort((left, right) => (left[0] < right[0] ? -1 : 1))) {
    const newLayouts = newByKey.get(key);
    if (!newLayouts) continue;
    const oldCount = countOf(oldLayouts);
    const newCount = countOf(newLayouts);
    const matched = Math.min(oldLayouts.length, newLayouts.length);
    let same = 0;
    for (const [layout, count] of oldCount) same += Math.min(count, newCount.get(layout) ?? 0);
    if (matched > same) found.push({ key, count: matched - same });
  }
  return found;
}
