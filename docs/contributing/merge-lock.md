# The merge lock

A merge into `main` makes every other session that is in its full check start that check again. The merge lock lets the session that is checking go first. All other work goes on as usual: editing, committing, pushing a branch and opening a PR never look at the lock.

`merge-batch.mjs merge` and `revert` take and release it themselves.

```sh
node scripts/merge-lock.mjs take [--wait] [--minutes <1-180>]
node scripts/merge-lock.mjs status
node scripts/merge-lock.mjs release
```

| Exit | Meaning |
| --- | --- |
| 0 | Done |
| 1 | GitHub fails, or `take --wait` cannot read back the place it posted |
| 2 | Usage error, or no session id |
| 4 | `take` without `--wait`: another session's lock is first in line |

Each command prints the line, with the session and the end time of each lock, or `merge lock free`.

## Taking and releasing it

- Run `take --wait` before a long check that ends in a merge into `main`, and `release` after the merge or when you give up. To give up while `take --wait` still runs, stop it first, or it joins the line again. A short change with no long check needs no lock.
- Take the lock before the long check, not after it: `main` moves while a session waits, and the check must cover the `main` that the PR is merged into.
- Run `take --wait` as a background command with `node scripts/watch-command.mjs --hard-cap 21600 --name merge-lock -- node scripts/merge-lock.mjs take --wait`.
- A holder that runs `take --wait` again gets the new minutes from now. Do this only for a check that is still running.

## How it works

The lock is a comment on one issue, whose number is `LOCK_ISSUE` in `scripts/merge-lock.mjs`. The oldest live one holds the lock and the others are in line.

- A lock lasts 120 minutes, or `--minutes <1-180>`, and then ends by itself.
- `take` without `--wait` exits 4 when this session is only in line. Its place then ends 120 minutes, or `--minutes`, after it joined. When this session already has a live lock or place, `take` without `--wait` changes nothing.
- `take --wait` stays in line and ends when this session holds the lock. `--minutes` counts from then. While it waits, its place lasts 20 minutes and is renewed, so a live session keeps its place and a dead one drops out.
- `take --wait` does not renew a place or lock with under 5 minutes left. It posts it again at the end of the line, so that two sessions never hold the lock.

Every command knows the session by `CLAUDE_CODE_SESSION_ID` or `CODEX_SESSION_ID`. Whether Codex sets the second one to the id its hooks get is not tested; if not, set it by hand, or release the lock before the merge.

A lock counts only from an account with write access to the repository, which `GET repos/<repo>/collaborators/<login>/permission` answers. When that lookup fails, `take`, `release` and `status` exit 1, so that a held lock never looks free; `take --wait` tries again, and exits 1 after 10 failed attempts in a row.

## What the hook refuses

While another session holds the lock, a hook in Claude Code and Codex (`scripts/agent-hooks/guard-merge.mjs`) refuses:

- `gh pr merge`
- `gh api` on `pulls/<n>/merge`
- a GitHub merge tool
- a `git push` that names `main`

The refusal names that session and the time its lock ends. Go on with other work, and merge after that.

With no lock held it refuses nothing. When GitHub cannot be read, the hook lets the command through.

The hook reads the command as text, without the text of a heredoc. It also refuses a command that only quotes one of these at the start of a line or after a `;`, `|`, `&`, `(` or ` -- `: write the text to a file instead.

## What it does not cover

The lock is a courtesy between agent sessions, not a security control. It does not see:

- a merge made on the GitHub website or in a plain terminal;
- a merge inside another script, a heredoc or another program such as `curl`;
- a `git push` from `main` that does not name the branch;
- a session whose checkout is older than the lock.

A protected `main` with GitHub's merge queue can replace it.
