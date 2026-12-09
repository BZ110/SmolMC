# CLAUDE.md

Before doing anything, read:

1. `AGENTS.md`: binding project rules (protocol 777, milestone gating, reporting format).
2. `docs/SESSION_STATE.md`: live work state (goal, done, in flight, next steps, how to resume).

Rules for every session:

- Update `docs/SESSION_STATE.md` after every merge, test run or plan change. Append test numbers to its Numbers log.
- Another AI agent (ChatGPT/Codex) also commits and pushes to this checkout. Run `git log --oneline -10`, `git status` and `git config --get core.worktree` (must print nothing) first. Commit merged work promptly.
- Never run cargo in the main checkout while agents work in isolated copies under `/tmp/vl-work/`.
- Commit identity: author and committer must be `BZ110 <49293139+BZ110@users.noreply.github.com>` only. Set it per commit without changing git config:

  ```sh
  GIT_AUTHOR_NAME=BZ110 GIT_AUTHOR_EMAIL=49293139+BZ110@users.noreply.github.com \
  GIT_COMMITTER_NAME=BZ110 GIT_COMMITTER_EMAIL=49293139+BZ110@users.noreply.github.com \
  git -c user.name=BZ110 -c user.email=49293139+BZ110@users.noreply.github.com commit ...
  ```

  The user's private email must never appear in any commit, file or message.
