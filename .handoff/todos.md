# Todos

<!-- Format: - [STATUS] T-NNN Title — context. Statuses: [ ]=pending,
     [>]=in progress, [x]=done, [~]=dropped (reason required).
     Blocked items keep their mark; note the blocker in the context
     ("— blocked by T-NNN"). Move [x]/[~] items to ## Done at save. -->

## Active

- [~] T-002 Reproduce verification baseline — superseded by T-005/T-006 (toolchain found; new blockers below).
- [ ] T-003 Owner decision: egui inspection route for PS-002 (0.35 upgrade vs custom adapter at 0.33.3); egui_kittest 0.33.3 dev-dependency approval.
- [ ] T-004 PS-002 GUI harness implementation — depends on T-002, T-003.
- [ ] T-008 Resume PS-002 from last verified checkpoint after T-007 (migration accepted; next: harness implementation per Constitution/GUI_Testing.md).

## Done

- [x] T-010 Icon replacement — 2026-12-13 (644c). Owner-attached patch artwork into all 4 assets (.ico verbatim, 256 png frame, 1024 upscaled, preview sheet); cargo check PASS. Caveat: 1024 is upscaled, no native master.
- [x] T-009 AtlasChonker -> PatchStitch rename — 2026-12-13 (644c). 4 assets git mv'd, build.rs + src/main.rs refs updated; legacy name retained only in markdown docs; cargo check PASS; graph refreshed (601 nodes/35 communities).
- [x] T-007 Corrective assignment — 2026-12-13 (ar9u). Root cause: feature-less exe ignored `--agent-session` and launched GUI under unbounded blocking shell. Fixes: dedicated `target/agent-testing` CARGO_TARGET_DIR + `scripts/agent-gate.sh` (snapshot, bounded probe, full regression gate); CLI exit-code contract 0/1/2/3 + `probe` subcommand; junction-aware reparse guard; bounded-exec helpers (`tests/common/mod.rs`); regression suites (`tests/agent_cli.rs` 6 tests, `tests/harness_bounded.rs` 3 tests, 8 agent unit guards); GUI_Testing.md §7 + AGENTS.md rules. Gate run 3: PASS (baseline 43/1 tolerated-only).
- [x] T-005 nasm — resolved 2026-12-13 (q8m4 scratch-nasm route in `unsloth-tmp/bin`; owner install still optional/future).
- [x] T-006 Baseline — 43 pass / 1 pre-existing fail (`ai_integrity::tests::checked_in_manifest_is_complete_and_rejects_missing_hashes`) via gnu route; re-verified in gate run 3. GNU-only limitation recorded.

- [x] T-001 PS-001 investigation and preparation report — 2026-12-13. Repo/dependency/code-boundary reconciliation complete; report in session log 2026-12-13-k7q2.md. Baseline reproduction portion blocked (see T-002).
