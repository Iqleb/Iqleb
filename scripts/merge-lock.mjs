#!/usr/bin/env node
import { spawnSync } from "node:child_process";
import { parseArgs } from "node:util";
import { pathToFileURL } from "node:url";
import { writeAccess } from "./ci/write-access.mjs";

const REPO = "Iqleb/Iqleb";
const LOCK_ISSUE = 6607;
const MINUTE_MS = 60_000;
const MAX_MINUTES = 180;
const PLACE_MINUTES = 20;
const RENEW_MARGIN_MS = 5 * MINUTE_MS;
const POLL_MS = 30_000;
const SETTLE_MS = 2_000;
const MAX_FAILED_POLLS = 10;
const MAX_UNSEEN_PLACES = 3;
const LOCK_LINE = /^MERGE-LOCK session:([\w.:-]+) expires:(\S+)\s*$/;
const USAGE = `usage: node scripts/merge-lock.mjs take [--wait] [--minutes <1-${MAX_MINUTES}, default 120>] | release | status
take --wait stays in line until this session holds the lock; --minutes then counts from that moment.
Exit 0 when done, 1 when GitHub fails, 2 on a usage error, 4 when take finds another session's lock first.`;

function ghApi(method, path, body) {
  const result = spawnSync("gh", ["api", "-X", method, path, ...(body ? ["--input", "-"] : [])], {
    input: body ? JSON.stringify(body) : "",
    encoding: "utf8",
    timeout: 20_000,
  });
  if (result.status !== 0) throw new Error(result.stderr || result.error?.message || "gh api failed");
  return result.stdout.trim() ? JSON.parse(result.stdout) : null;
}

export function readLocks({ api = ghApi, now = Date.now } = {}) {
  const since = new Date(now() - MAX_MINUTES * MINUTE_MS).toISOString();
  const mayLock = writeAccess(api, REPO);
  return api("GET", `repos/${REPO}/issues/${LOCK_ISSUE}/comments?per_page=100&since=${since}`)
    .flatMap(({ id, body, user }) => {
      const [, session, expires] = LOCK_LINE.exec((body ?? "").split("\n", 1)[0]) ?? [];
      return Date.parse(expires) > now() && mayLock(user?.login) ? [{ id, session, expires }] : [];
    })
    .sort((left, right) => left.id - right.id);
}

const pause = (ms) => Atomics.wait(new Int32Array(new SharedArrayBuffer(4)), 0, 0, ms);
const describe = (locks) => locks.map((lock, index) => `${index + 1}. ${lock.session} until ${lock.expires}`).join("\n") || "merge lock free";

function waitForLock(session, minutes, { api, now, print, sleep }) {
  const body = (length) => ({ body: `MERGE-LOCK session:${session} expires:${new Date(now() + length * MINUTE_MS).toISOString()}` });
  const comment = (id) => `repos/${REPO}/issues/comments/${id}`;
  const renewable = (lock) => Date.parse(lock.expires) - now() > RENEW_MARGIN_MS;
  let held = false;
  let unseen = 0;
  for (let failed = 0; ; ) {
    try {
      const locks = readLocks({ api, now });
      const own = locks.find((lock) => lock.session === session);
      const first = own !== undefined && locks[0].id === own.id;
      if (held && first) {
        print(describe(locks));
        return 0;
      }
      held = false;
      if (own) unseen = 0;
      if (!own || !renewable(own)) {
        if (unseen >= MAX_UNSEEN_PLACES) {
          print(`${unseen} places were posted on #${LOCK_ISSUE} and none can be read back`);
          return 1;
        }
        if (own) api("DELETE", comment(own.id));
        api("POST", `repos/${REPO}/issues/${LOCK_ISSUE}/comments`, body(PLACE_MINUTES));
        unseen += 1;
        sleep(SETTLE_MS);
        continue;
      }
      if (first) {
        api("PATCH", comment(own.id), body(minutes));
        held = true;
        continue;
      }
      if (Date.parse(own.expires) - now() < (PLACE_MINUTES / 2) * MINUTE_MS) api("PATCH", comment(own.id), body(PLACE_MINUTES));
      print(describe(locks));
      failed = 0;
    } catch (error) {
      if (++failed >= MAX_FAILED_POLLS) throw error;
      print(error.message.trim());
    }
    sleep(POLL_MS);
  }
}

export function main([command, ...rest], { api = ghApi, now = Date.now, env = process.env, print = console.log, sleep = pause } = {}) {
  let minutes;
  let wait = false;
  try {
    const { values } = parseArgs({ args: rest, options: { minutes: { type: "string", default: "120" }, wait: { type: "boolean", default: false } } });
    minutes = Number(values.minutes);
    wait = values.wait;
  } catch {
    minutes = 0;
  }
  const session = env.CLAUDE_CODE_SESSION_ID || env.CODEX_SESSION_ID;
  if (!["take", "release", "status"].includes(command) || !session || !(minutes >= 1 && minutes <= MAX_MINUTES) || (wait && command !== "take")) {
    print(session ? USAGE : "CLAUDE_CODE_SESSION_ID or CODEX_SESSION_ID is needed");
    return 2;
  }
  try {
    if (wait) return waitForLock(session, minutes, { api, now, print, sleep });
    let locks = readLocks({ api, now });
    const own = locks.filter((lock) => lock.session === session);
    if (command === "release") {
      for (const { id } of own) api("DELETE", `repos/${REPO}/issues/comments/${id}`);
      locks = locks.filter((lock) => lock.session !== session);
    }
    if (command === "take" && !own.length) {
      const expires = new Date(now() + minutes * MINUTE_MS).toISOString();
      api("POST", `repos/${REPO}/issues/${LOCK_ISSUE}/comments`, { body: `MERGE-LOCK session:${session} expires:${expires}` });
      locks = readLocks({ api, now });
    }
    print(describe(locks));
    return command === "take" && locks[0]?.session !== session ? 4 : 0;
  } catch (error) {
    print(error.message.trim());
    return 1;
  }
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  process.exitCode = main(process.argv.slice(2));
}
