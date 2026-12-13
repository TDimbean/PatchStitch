# Project Handoff — PatchStitch

> **Agent protocol — read this if you have no handoff skill installed.**
> This repo uses `.handoff/` for session continuity between AI agents.
> 1. `todos.md` is your working task list. Read it and work from it. For
>    any `[>]` in-progress item, also read the log file it references.
> 2. Create your session log: `log/<YYYY-MM-DD>-<4 random a-z0-9 chars>.md`
>    (random chars, not a word — prevents collisions) with frontmatter
>    `session`, `agent`, `goal` (see existing logs).
> 3. Every time a todo changes state (started/done/blocked/dropped), update
>    `todos.md` AND append one line to your session log:
>    `HH:MM <kind> <T-id if any> — <short note>`.
> 4. Record durable decisions (with the why), gotchas, and dead ends in
>    `memory.md`, dated.
> 5. Before stopping: append a `## Handoff summary` (done / in flight /
>    next / open questions) to your session log and update the Status section below.
> 6. NEVER write secrets, tokens, or credentials into these files.

## Status

- **Last updated:** 2026-12-13 · session 2026-12-13-644c · Unsloth agent
- **Canonical migration handoff:** `Constitution/HANDOFF.md` (owner-prepared). This file is the working session front page; it does not replace the migration plan. `.handoff/` did not exist before this session and was initialized per AGENTS.md.
- **Current state:** egui/eframe 0.33.3 migration COMPLETE and owner-accepted; baseline 43 pass/1 pre-existing fail via gnu route (scratch-nasm in unsloth-tmp/bin). Corrective assignment (T-007) COMPLETE: build isolation (`target/agent-testing` + `scripts/agent-gate.sh` with ordinary-exe snapshot and bounded capability probe), CLI exit-code contract (0/1/2/3, `probe` subcommand, no GUI fallthrough), bounded-exec test helpers, junction/symlink-aware guard unit tests, regression suites (agent_cli 6, harness_bounded 3), GUI_Testing.md §7 + AGENTS.md permanent rules. Gate run 3: PASS.
- 2026-12-13 (644c): T-010 icon replacement COMPLETE — owner-attached patch artwork in all 4 assets; Windows exe icon via .ico (build.rs), Win/Linux window icon via 256 png; 1024 upscaled (no native master); cargo check PASS.
- 2026-12-13 (644c): T-009 rename COMPLETE — AtlasChonker -> PatchStitch in filenames + code (build.rs, src/main.rs); legacy name remains only in markdown docs per owner directive; cargo check PASS; graphify graph refreshed (601 nodes/1181 edges/35 communities).
- **Next steps:**
  1. T-008 — Resume PS-002 harness implementation from the accepted migration checkpoint, per Constitution/GUI_Testing.md §4–5; verify through `bash scripts/agent-gate.sh` (never ad-hoc blocking GUI commands).
  2. Optional owner action: install nasm permanently (scratch route in `unsloth-tmp/bin` currently works; not blocking).
  3. Owner housekeeping: stray `noop` skill at host `~/.agents/skills/noop` (accidental creation during a tooling fumble; sandbox cannot reach host home). Safe to delete.
  4. Known limitations preserved: baseline ai_integrity manifest failure (tolerated-only by gate), GNU-only verification route.
