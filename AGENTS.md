# AGENTS — PatchStitch

## Required Agent Skills

Use the following installed skills throughout development:

- **Caveman:** Concise communication and progress reporting without sacrificing technical correctness, evidence or necessary documentation.
- **Ponytail:** Prefer simple, maintainable implementations. Avoid speculative abstractions, unnecessary dependencies and infrastructure without demonstrated value.
- **Better Handoff:** Maintain accurate task state, session records, outstanding decisions and resumable development context.
- **Graphify:** Navigate project architecture and relationships through the registered PatchStitch Graphify MCP server.

Discover installed skills through the host's supported skill catalog and load them through the supported skill-reading mechanism.

Do not search the user's home directory for skill files, reinstall existing skills, modify global skill instructions or assume a skill is available without verifying its presence.

Project constitutional documents remain authoritative over conflicting skill instructions.

## Immediate tool-use rules

These rules apply before orientation, including before reading other laws or handoffs.

- Work in the configured PatchStitch workspace (the repository containing `Cargo.toml`). Use relative paths. If workspace access fails, report it; do not search the host or rediscover known paths.
- Read/search/edit files through the native workspace tools when exposed. Use one simple authorized command only when execution is necessary. No unnecessary `cd`, compound shell commands, substitutions, redirects or Python for routine file reads.
- Do not look at the desktop, take a desktop screenshot, enumerate unrelated windows or use Computer Use to get your bearings. Ignore unrelated desktop context automatically supplied by the host. For application UI, use the authorized app-specific test adapter/MCP when available; availability of Computer Use does not authorize its use.
- Inspect actual tool descriptions and schemas. Prefer task-specific MCP to shell equivalents. Missing tools are not permission grants. Never route a denied, pending, timed-out or scanner-blocked operation through another tool, subprocess or encoded payload to evade the decision. No Full Access requests for convenience.
- Before issuing each tool call, silently verify that the actual arguments match these rules. Record observable approval requests and security refusals immediately, including unknown outcomes.
- Never assume an existing executable was built with the `agent-testing` feature; verify with the bounded capability probe (`--agent-session probe`, see `scripts/agent-gate.sh` and Constitution/GUI_Testing.md §7) before session work.
- Never run potentially persistent processes (GUI sessions, hanging checks) through unbounded blocking shell commands. Use the bounded helpers in `tests/common/mod.rs` (explicit timeouts, captured output, owned-pid cleanup only).
- Never chain destructive filesystem tests against real system locations; guard behavior is unit-tested against disposable fixtures. A timeout is a diagnostic result: inspect output and process state, adapt, do not blindly retry.

### Root Directory

These rules apply from the first tool call, including orientation, resumed assignments and context recovery.

The configured working directory is the PatchStitch repository root.

### Workspace access

- Use native workspace file-reading, directory-listing, search and editing tools wherever available.
- Use relative workspace paths.
- Read known files directly without first searching for them.
- Use bounded file reads and targeted searches rather than recursively dumping the repository.
- Do not rediscover the working directory, username, home directory or known installation paths.
- Do not use absolute host paths for ordinary workspace operations.

### Architecture discovery

- Use the PatchStitch Graphify MCP for architectural questions, relationships, dependency traversal and locating relevant implementation areas.
- Read the actual source files to verify relevant implementation details.
- Use Graphify CLI operations primarily for graph construction, maintenance and other capabilities unavailable through the MCP.
- Refresh the graph after meaningful structural changes and verify its freshness.

### Execution

- Reserve Terminal for builds, tests, formatters, static analysis, Git operations and genuine command execution.
- Reserve Python for tasks that genuinely require programmatic processing.
- Do not use Terminal or Python merely to read, list or edit files when suitable native tools are available.
- Do not construct compound shell commands unnecessarily.
- For substantial reusable diagnostic logic, prefer readable project-local scripts.

### Permissions

- Verify that the actual tool call complies with these rules before submitting it.
- A permission refusal is not authorization to retry through another execution mechanism.
- If the required native capability is unavailable or refuses an operation, report the limitation and use another route only when explicitly authorized by the host or owner.
- Record observed and owner-reported approval requests accurately.

### Desktop access

The host desktop is not part of the project workspace.

Do not inspect the desktop, enumerate unrelated windows or capture the physical screen for orientation.

All PatchStitch application interaction and observation shall use the registered PatchStitch GUI testing harness wherever supported.

The availability of Computer Use does not constitute a reason to invoke it.

## Authority and orientation

Read and obey:

1. `Constitution/Constitution.md`
2. `Constitution/Agents_Law.md`
3. `Constitution/Concepts_Dictionary.md`
4. `Constitution/Spec.md` - authoritative product and engineering specification, including the mandatory layout-generation constraints, optimization objectives, workflow and acceptance criteria.
5. `Constitution/GUI_Testing.md` for testing, harness implementation and integration.
6. Any other relevant binding system law, plus `.handoff/HANDOFF.md` (canonical active handoff).

`Constitution/Spec.MD` supersedes all previous product specifications,
including `material_atlas_studio_spec_v1.2.md.emeal.bak` and
`Constitution/PatchStitch_Spec.md`.

Historical specifications remain engineering references only.

For any work affecting layout generation, allocation, geometry,
validation, preview or atlas dimensions, read Section 5 of Spec.MD
before implementation. Preserve its hard constraints and verify the
relevant golden fixtures and mathematical invariants.

Do not silently reintroduce superseded requirements through legacy
code, tests, documentation or default settings.

The Constitution governs within the repository, subject always to host permissions. The latest owner-approved product requirements in the spec supersede conflicting legacy workflow requirements. Old source and `README.md` are evidence of implementation, not proof of compliance. Read `material_atlas_studio_spec_v1.2.md` if present when reconciling earlier requirements. Preserve compatible behavior. Do not silently decide open product questions or claim intended features exist.

## Startup and continuity

- If this file is already injected by the host, do not redundantly reread it. Load available `caveman` (full) and handoff skills via the supported skill reader. Do not search or modify global skills. If unavailable, use terse exact communication and the local handoff protocol.
- Read the canonical handoff, reconcile repository status and relevant changes, and use existing `.handoff/todos.md` and session logs if present. If absent, initialize them in the workspace only when undertaking work. Record exact next action and checkpoints before long operations and after material progress. Do not repeat completed work without evidence of need.
- Discover tools through the exposed session list or supported discovery. Expected **future** integrations: PatchStitch Graphify MCP and an isolated PatchStitch GUI testing MCP. They are not yet confirmed registered. Do not guess tool names, executable paths, ports or dependency versions. Record availability and harmless live probes.
- For an assignment involving UI, first read `Constitution/GUI_Testing.md`. Use a healthy owned test session if appropriate. Only guarded session operations may recover or clean up stale records. Never target a real user's app instance.
- Save real implementation progress and handoff state before context limits. At completion report COMPLETE, PARTIAL, BLOCKED, CHECKPOINT or CANCELLED; acceptance results, blockers, actual permission events, evidence and owned-session state. Continue while actionable work remains and authorized; stop when criteria are met.

## Tool routing

| Operation | Preferred authorized route |
| --- | --- |
| Unfamiliar code or relationships | Graphify MCP, then narrow source reads |
| Known file, law, test output, handoff | Native workspace reader |
| Code edits | Native workspace editor |
| Graph maintenance | Documented CLI from repository root |
| Build, tests, benchmarks | Cargo / existing project wrapper through authorized terminal |
| UI interaction, widget tree, screenshot, crop/zoom, resize | Registered app-specific GUI adapter/MCP; egui tests where appropriate |
| Image/atlas pixel assertions | Rust integration tests or authorized project-local fixture verifier |
| Session lifecycle and retained evidence | Guarded harness operations |
| Agent-testing builds, capability probe, full regression gate | `scripts/agent-gate.sh` (dedicated `target/agent-testing` dir; exit codes per GUI_Testing.md §7) |
| Native OS dialog or desktop integration | Separate explicitly authorized test only if indispensable |
| Host settings, global tools, dependency installs, network downloads | Owner authorization and host permissions; not routine orientation |

## Graphify

Use Graphify first for unfamiliar indexed code and architecture, when relevant and available. Use actual exposed MCP query/node/neighbor/path tools, not guessed prefixes. The graph is a navigation aid; verify source and runtime truth. Expected graph path: `graphify-out/graph.json`, not yet verified here. When MCP is not available, use an authorized documented CLI if present or scoped native search. Direct reads of known files, governing docs and handoffs require no graph query. Do not install Graphify or scan global Python environments automatically.

After changing indexed code, refresh the graph with the established project command (typically `graphify update .`, verify once from the repository root). Verify freshness with a scoped MCP query; if maintenance is unavailable, record it. Do not repeatedly rebuild a healthy graph. Do not edit global skills to change local policy.

## Development and verification

PatchStitch is a native Rust/eframe texture atlas editor, not Blender. Preserve a deterministic Rust layout core; no reasoning model or AI service in layout calculation. External PBR tooling and ImageMagick are separate bounded workers. Use checked allocation, reproducible seeds and platform-correct paths. Prefer the existing modules, tests and persistence over speculative rewrites. The migration is incremental; consult the spec for new invariants and the handoff for known failures.

Inspect `Cargo.toml`, `Cargo.lock`, `rust-toolchain.toml` and the existing wrappers before choosing commands. Typical checks, each as a separate invocation, are `cargo fmt --all -- --check`, `cargo test --locked`, `cargo clippy --all-targets -- -D warnings`, and `cargo build --locked`. The historical Windows offline/MSVC gate is in the handoff; use its wrapper when necessary and authorized. Do not install dependencies or silently change toolchains to make a test green. Windows and Linux are first-class targets; state which actually ran.

Visual changes require genuine interaction, comparable screenshots and relevant state assertions, where supported. Fixture preparation is not proof of the UI operation. Never report a baseline failure as a pass. Diagnose product, harness, environment and permission failures separately. For unresolved technical failures, inspect evidence and consult relevant official sources when practical and authorized before retrying. Use bounded retries, no endless loops.

## Repository artifact hygiene

Keep the root clean. Use existing ignored scratch conventions (`.research/` is historical; verify before relying on its contents). Designate `unsloth-tmp/` for new diagnostic scratch and retained test evidence only after checking ignore rules. Store persistent regression tests, harness code and laws under version control; do not ignore the entire tests tree. Preserve active evidence and source textures. Do not delete old artifacts solely because they are old or ignored. Destructive cleanup outside a verified owned session requires a precise owner-approved manifest, path validation and no reparse/symlink traversal. Never use broad recursive cleanup of TEMP, home, repo root or user-selected directories.

## Git and scope

Do the requested task first; nearby improvements must be small, justified and consistent with law. No unrelated refactor, dependency upgrade, live install, tool redesign or destructive migration without appropriate authorization. No commit/push unless requested. For a commit/push-only request, stage the requested scope, avoid secrets/ignored scratch, use the user's message or a timestamp, and skip extra tests or elaborate diff analysis unless requested. This never waives safety or permission requirements.
