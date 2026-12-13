# Project Memory

<!-- Session-borne knowledge only; stable conventions belong in AGENTS.md.
     One dated bullet per entry. Decisions need a WHY. -->

## Decisions

- 2026-12-13 (644c): Icon art now owner-attached stitched-patch design. `PatchStitch_1024.png` is a LANCZOS 4x upscale of the ico 256 frame - attached .ico tops out at 256, no native 1024 master. If owner supplies 1024+ master later, regenerate ico + 256 + preview from it.
- 2026-12-13 (644c): Legacy name "AtlasChonker" fully replaced by "PatchStitch" in filenames and code (assets, build.rs icon refs, src/main.rs include_bytes). WHY: owner directive - single product name; legacy name intentionally preserved only in markdown docs (Constitution/*). Graph refreshed after rename.

- 2026-12-13 (proposed, pending owner): Keep egui/eframe pinned at 0.33.3 for PS-001; no upgrade merely to obtain testing capability. PS-002 route choice deferred to owner: native `egui_inspection`/`egui_mcp` requires egui 0.35 (crosses two breaking releases: 0.33 Plugin trait, 0.34 Ui/Context + skrifa fonts); otherwise feature-gated adapter at 0.33.3 per GUI_Testing.md §1.

- 2026-12-13 (ar9u): Agent CLI exit-code contract (GUI_Testing.md §7): 0 ok, 1 operation failure, 2 usage, 3 agent interface not compiled in. `--agent-session probe` is the cheap capability probe; feature builds use CARGO_TARGET_DIR=target/agent-testing; full gate = `scripts/agent-gate.sh`. WHY: blocked-testing incident (feature-less exe silently launched GUI under unbounded shell wait; feature-build errors returned exit 0).
- 2026-12-13 (ar9u): Durable testing infrastructure: `tests/common/mod.rs` (run_bounded/spawn_no_wait/kill_owned/pid_alive), `tests/agent_cli.rs` (skips without PS_NORMAL_BIN/PS_AGENT_BIN/PS_RUN_GUI_SMOKE env), `tests/harness_bounded.rs`. Guard tests never touch real system paths; protected-dir behavior uses disposable `Windows`-named fixtures under TEMP.

## Gotchas

- 2026-12-13 (q8m4): Rust toolchain NOW on host at C:/Users/r00st/.cargo (absent per k7q2). msvc toolchain unusable for linking: no MSVC linker/Windows SDK; git-bash /usr/bin/link.exe (coreutils) shadows. WORKING build route: `RUSTUP_TOOLCHAIN=1.98.0-x86_64-pc-windows-gnu` + PATH incl. `C:/msys64/mingw64/bin` (dlltool; rustup-bundled self-contained dlltool.exe fails CreateProcess on this host). Remaining blocker: nasm absent, required by rav1d 1.1.0 asm (avif-decode 3.0 forces default features on x86_64).
- 2026-12-13 (q8m4): Terminal safety filter blocks `powershell` commands and chained commands containing `rm -r`/heredoc writes; use native file tools + single plain `rm file`.
- 2026-12-13 (ar9u): `cargo test --features agent-testing` overwrites target/debug with the feature build — snapshot any "ordinary build" artifact before feature builds run (gate: target/ordinary-snapshot).
- 2026-12-13 (ar9u): This session's terminal is sandboxed (HOME maps to workspace; host ~/.agents unreachable). Windows C builds via cc-rs fail SILENTLY (exit 1, no stderr) when msys64 mingw64/bin is missing from PATH or shadowed: cc1.exe cannot load libmpfr-6.dll. Prepend toolchain dirs to PATH (scripts/agent-gate.sh does this) and echo `gcc --version` in gate output for visibility.
- 2026-12-13 (ar9u): mklink /J (junctions) AND fs::symlink_dir both succeed unprivileged on this host - junction/symlink teardown-refusal tests genuinely exercise, not skip.
- 2026-12-13 (ar9u): Stray placeholder skill `noop` exists at host ~/.agents/skills/noop (accidental create_skill call); sandbox cannot delete it; owner should remove.
- 2026-12-13 (q8m4): Graphify MCP ENABLED ("StitchPatch Graphify") and serves this repo's graph; k7q2 note about disabled MCP is stale.

- 2026-12-13: `ATLAS_AI_FAKE_PYTHON` honored only under `#[cfg(test)]` (`src/ai.rs::is_fake_test_python`); non-test harness build cannot use fake worker without an `agent-testing` feature. Fake-worker tests silently return when env var absent.
- 2026-12-13: Settings (`%APPDATA%/MaterialAtlasStudio/settings.json`) and AI managed root (`%LOCALAPPDATA%/MaterialAtlasStudio/ai`; XDG on Linux) resolved from env vars at call time — per-process env override at launch isolates them without code changes. `Project::default()` output_dir falls back to Desktop/home; tests must set it explicitly.
- 2026-12-13: `rfd::FileDialog` calls are synchronous inside `update()` (save/open/browse). Native dialogs block UI thread; not drivable by egui-level input; separate authorized tests only.
- 2026-12-13: No `accesskit` in Cargo.lock; egui a11y not enabled in current app deps. `egui_kittest` 0.33.3 exists (docs.rs), matches pinned egui exactly; pulls own accesskit harness deps.
- 2026-12-13: `.gitignore` lacks `unsloth-tmp/` (proposed evidence dir, GUI_Testing.md §3) — add when PS-002 creates it.
- 2026-12-13: `Constitution/HANDOFF.md` references `history/legacy-material-atlas-studio-handoff.md`; file does not exist (missing, not ignored).
- 2026-12-13: Graph built via CLI `graphify update .` (557 nodes/1105 edges/28 communities). `graphify-out/` NOT gitignored — untracked in git status. MCP server still disabled; CLI-only access.
- 2026-12-13: Host has no Rust toolchain on PATH (`where cargo rustc rustup` → nothing). Graphify CLI exists only inside Unsloth studio venv; Graphify MCP registered but DISABLED; no `graphify-out/` graph built.

## Dead ends

- 2026-12-13: Reproducing historical 43-pass/1-fail baseline locally — blocked, no compiler. 44 inline `#[test]` occurrences in src/ match historical count (43+1), but that is counting, not execution.

## Pointers

- Canonical migration plan: `Constitution/HANDOFF.md`. Law: `Constitution/{Constitution,Agents_Law,GUI_Testing}.md`, `Constitution/Spec.MD` (§5 layout normative).
- Historical Windows gate env (wrapper `.research/cargo-with-msvc.ps1` absent): RUST_TEST_THREADS=1, ATLAS_AI_FAKE_PYTHON, ATLAS_PBR_HELPER, ATLAS_AI_TEST_RUNTIME_ARCHIVES.
