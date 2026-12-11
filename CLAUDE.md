# CLAUDE.md

Before doing anything, read:

1. `AGENTS.md`: binding project rules (protocol 777, milestone gating, reporting format).
2. `.agent-state/SESSION_STATE.md` (local, Git-ignored): live work state (goal, active copies, next steps, how to resume). On a fresh clone where `.agent-state/` does not yet exist, initialize it from `docs/templates/SESSION_STATE.template.md` and read `docs/SESSION_STATE.md` plus `docs/vanilla-likeness/HANDOFF.md` for the public engineering baseline.

Rules for every session:

- Keep live operational state (active sessions, temporary copies, local build locks, and in-flight notes) in `.agent-state/SESSION_STATE.md`, never in tracked files.
- Update public engineering records (`docs/SESSION_STATE.md`, `docs/vanilla-likeness/HANDOFF.md`, `docs/vanilla-likeness/VALIDATION.md`, and area docs) only with verified engineering milestones, test numbers, and source-backed findings.
- Multiple contributors or automated sessions may commit to this repository. Run `git log --oneline -10`, `git status`, and `git config --get core.worktree` (must print nothing) first.
- Never run `cargo` in the main checkout while workers build in isolated copies under `${VL_WORK_DIR:-/tmp/vl-work}/`.
- Run `python3 scripts/check_repo_hygiene.py --staged` before committing to ensure no personal paths, credentials, session IDs, or private operational files are staged.
- Commit identity: author and committer must be `BZ110 <49293139+BZ110@users.noreply.github.com>` only. Set it per commit without changing git config:

  ```sh
  GIT_AUTHOR_NAME=BZ110 GIT_AUTHOR_EMAIL=49293139+BZ110@users.noreply.github.com \
  GIT_COMMITTER_NAME=BZ110 GIT_COMMITTER_EMAIL=49293139+BZ110@users.noreply.github.com \
  git -c user.name=BZ110 -c user.email=49293139+BZ110@users.noreply.github.com commit ...
  ```

  Personal email addresses must never appear in any commit, file, or message.
