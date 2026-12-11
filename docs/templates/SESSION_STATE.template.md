# Local Agent Session State (Template)

Copy this file to `.agent-state/SESSION_STATE.md` to initialize private local
agent coordination state on a fresh clone:

```sh
mkdir -p .agent-state
cp docs/templates/SESSION_STATE.template.md .agent-state/SESSION_STATE.md
```

`.agent-state/` is Git-ignored and must never be committed. Keep live session
IDs, temporary worktree paths, local resource limits, and active agent
coordination here. Record durable architectural decisions, milestone reports,
validation verdicts, and test snapshots in the public `docs/` tree instead.

## Current goal

- Active scope / mode (`EXPAND/AUDIT`, `IMPLEMENT`, or `HANDOFF/STOP`):
- Base commit (`git rev-parse --short HEAD`):

## Active work and isolated copies

| Slice / Task | Copy Path (`$VL_WORK_DIR/...`) | Status | Notes |
| --- | --- | --- | --- |

## Local resource and build constraints

- Build concurrency (`CARGO_BUILD_JOBS`):
- Test concurrency (`--test-threads`):
- Lock file / build gate path (local only):

## Next steps

1. Verify `git config --get core.worktree` prints nothing.
2. Check `git log --oneline -10` and `git status --short`.
3. Resume the active queue from `docs/vanilla-likeness/HANDOFF.md` and `OUTSTANDING.md`.

## Local run notes

- Append temporary run logs and intermediate observations here before promoting
  verified findings to public engineering docs.
