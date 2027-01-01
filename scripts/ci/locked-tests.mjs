const TRAILER = /^Locked-tests:[ \t]*(\S.*)$/gim;
const WRITER_ENV = "IQLEB_TEST_WRITER";

export function lockedPaths(message) {
  return [...String(message).matchAll(TRAILER)].flatMap((match) => match[1].split(",")).map((file) => file.trim()).filter(Boolean);
}

function branchCommits(git, base) {
  const range = base ? `${base}..HEAD` : "origin/main..HEAD";
  let raw;
  try {
    raw = git(["log", "--no-merges", "--topo-order", "--reverse", "--format=%H%x00%B%x01", range]);
  } catch (error) {
    if (base) throw error;
    return [];
  }
  return raw.split("\x01").map((entry) => entry.replace(/^\s+/, "")).filter(Boolean).map((entry) => {
    const [sha, message] = entry.split("\0");
    return { sha, locked: lockedPaths(message) };
  });
}

function changedIn(git, sha) {
  return git(["diff-tree", "--no-commit-id", "--name-only", "-r", "-z", sha]).split("\0").filter(Boolean);
}

export function lockedOffenders(git, base, env = process.env) {
  const commits = branchCommits(git, base);
  const locked = new Map();
  const found = [];
  for (const commit of commits) {
    if (base) {
      for (const file of changedIn(git, commit.sha)) {
        if (locked.has(file) && !commit.locked.includes(file)) found.push(`${file}: changed in ${commit.sha.slice(0, 12)} after the test writer locked it in ${locked.get(file).slice(0, 12)}`);
      }
    }
    for (const file of commit.locked) if (!locked.has(file)) locked.set(file, commit.sha);
  }
  if (base || env[WRITER_ENV] === "1" || locked.size === 0) return found;
  const staged = (args) => git(["diff", "--cached", "--name-only", "-z", ...args]).split("\0").filter(Boolean);
  let mergeHead = null;
  try {
    mergeHead = git(["rev-parse", "-q", "--verify", "MERGE_HEAD"]).trim();
  } catch {}
  const other = mergeHead ? new Set(staged([mergeHead])) : null;
  for (const file of staged([]).filter((name) => !other || other.has(name))) {
    if (locked.has(file)) found.push(`${file}: the test writer locked it in ${locked.get(file).slice(0, 12)}; the builder does not edit it (a test-writer session sets ${WRITER_ENV}=1)`);
  }
  return found;
}
