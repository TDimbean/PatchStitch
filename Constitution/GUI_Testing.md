# PatchStitch — Testing law and harness migration plan

Status: proposed infrastructure; no adapter, MCP registration or scripts have been verified in this repository yet. The supplied handoff identifies eframe/Rust. Use the actual pinned dependencies and existing code before selecting APIs.

## 1. Strategy: use egui's own testing support first

PatchStitch owns its application code. Prefer direct application-level input, rendering and state verification over desktop-level automation. Two complementary test layers:

- **Deterministic tests:** Rust unit/integration tests for layout, persistence, pixel operations and external-worker protocols. If compatible with pinned egui, `egui_kittest` gives event-driven widget testing using AccessKit and optional rendered screenshots with wgpu/snapshot features. It can exercise the same UI code without relying on the user's desktop. Use the matching version, not an unconditional latest dependency upgrade.
- **Live isolated GUI:** egui/eframe introduced an inspection feature in 0.35 with `egui_inspection` and `egui_mcp`. Compatible builds can expose widget trees, input events, screenshots and resizing from inside the application. This is the preferred candidate for the equivalent of SculptR's native backend. Screenshot availability can depend on the window rendering when occluded/minimized; measure this on Windows and Linux. Do not promise background screenshots before proving them. If native inspection is unavailable at the pinned version, assess a small feature-gated adapter using existing egui input/render APIs versus a narrowly justified upgrade. No broad renderer rewrite for the harness.

Reference material (research candidates, not a tested local setup):

- egui release notes (0.35 inspection introduction): https://github.com/emilk/egui/releases
- Inspection protocol and limitations: https://github.com/emilk/egui/tree/main/crates/egui_inspection
- MCP implementation: https://github.com/rerun-io/kittest_inspector
- egui_kittest: https://docs.rs/egui_kittest/latest/egui_kittest/
- ImageMagick transform and filter reference: https://imagemagick.org/command-line-options/

## 2. Security and isolation (binding)

- No desktop screenshot or computer use for orientation, normal app screenshots or UI interaction. Do not capture other windows or real user data. If a host supplies unrelated screenshots, ignore them. No global pointer/keyboard injection. Native file dialogs and OS drag/drop may need separate authorized tests; do not claim these passed merely by preparing fixtures.
- Test-only Cargo feature, proposed `agent-testing`; default/release production builds exclude the control endpoint and test prep functions. Add a negative production-build check. Test instrumentation cannot run against the user's live state.
- Use a guarded launcher with a dedicated runtime root outside real app data, canonical root/session markers, random session identity, verified PID + creation/start identity, fixed approved binary and fixture configuration. Redirect app state/settings/cache/output and subprocess scratch to the session. Use private fixtures and read-only sources. Avoid broad global HOME/TEMP changes; inject explicit app profile/data paths instead when practical. No real PBR/model installations or downloads during routine test launch.
- Upstream egui inspection uses a TCP endpoint; never bind to LAN/all interfaces. Loopback alone is not authentication. Choose a per-session endpoint, verify ownership and restrict access to the authorized test instance; if the upstream endpoint cannot satisfy required isolation on the host, use a constrained private IPC/adapter instead. Do not expose arbitrary host/port attach, arbitrary save paths, arbitrary eval/shell/file access or raw worker execution to Qwen. Do not reuse the production app. Prefer a reviewed wrapper exposing only fixed session-scoped operations; if upstream server is used directly, audit its full tool schema (including attach and screenshot path options) and restrict before enabling unattended use.
- No secrets in command output, screenshots or evidence. No generic filesystem deletion/process killing. Start/stop/cleanup only through audited session manager, revalidate identity at each stage. Reject roots, ancestors, external paths, symlinks/junctions/reparse points, missing markers and ambiguous ownership. Test refusal cases without touching real user files. Do not trust a stale heartbeat as process health; fail closed and retain evidence.
- Use bounded timeouts, worker limits and a single owned test instance by default. Launch only approved test binary/profile; gracefully stop and terminate only verified owned processes when necessary. Keep production installs and normal user state untouched. Capture evidence before teardown. Stop if restrictions cannot be satisfied; don't use fallback mechanisms to evade approval.

## 3. Minimal implementation (proposed, not files claimed present)

Prefer reusing reviewed session manager / MCP orchestration concepts from SculptR; inspect the actual source first and port only platform-neutral safeguards. The user has not supplied its code here. Use Rust for app adapter and deterministic tests. Python is acceptable for the small orchestration layer if it saves work (pinned private environment, no global installation); a Rust MCP wrapper is also valid if simpler. Do not build both.

Suggested repository locations:

```text
tests/
  fixtures/                       # small reproducible source maps and fake workers
  agent_harness/                  # version-controlled supervisor, protocol tests, MCP wrapper
  ...                             # normal Rust tests remain tracked
unsloth-tmp/                      # ignored scratch; verify ignore rule
  gui-evidence/<session-id>/       # durable evidence, not cleanup target
.agent/harness.toml               # proposed project-specific config, no credentials
```

A launcher should build/launch only the approved test target with the testing feature and isolated profile. Configuration names are suggestions, not existing APIs. Avoid adding generic command execution to MCP. Build/test commands stay in normal authorized Cargo tools. Use an external reviewed tool installation for privileged session lifecycle if practical; changes to its enforcement boundaries require owner review. Keep only a single canonical copy of the running server, with a known build identity.

### MCP capability contract (proposed logical operations)

| Category | Operations |
| --- | --- |
| Session | start, status, capabilities, stop; stale-session error with guarded recovery |
| Observation | screenshot as image content, bounded crop/zoom, widget tree/semantic lookup, diagnostics, restricted runtime state |
| Interaction | click, move, drag, scroll, key, type, resize; real UI event path, no action handler shortcut |
| Fixtures | prepare known input images, fake worker configuration and isolated output destination; explicitly label prep |
| Waiting | bounded conditions (stage, revision durable, worker status, window/frame availability) |
| Evidence | list/read owned evidence only; original images retained, no arbitrary host paths |

Use actual tool names/schema when installed; never guess. Report unsupported operations. Prefer accessible widget names/roles and stable IDs for controls and explicit coordinate units for the canvas. egui logical points and framebuffer pixels may differ due to DPI: record both sizes and pixels-per-point; test coordinate conversion at 100% and high DPI. Preserve original screenshots; process crops inside the harness against only owned image data. Limit image size, crop bounds and magnification; no arbitrary image processing. Capture after UI settle/render revision. For custom canvas, expose read-only layout geometry and selected IDs in addition to the widget tree. Compare screenshot state with persisted and runtime assertions. Prep must never substitute for the behavior being tested.

A standalone JSON-RPC or Rust test verifies implementation only; verify the registered Unsloth MCP schema and real calls after server edits. Reconnect/new chat only through supported host workflow; record owner action. No duplicate child server as a substitute for a denied registered operation.

## 4. Fixture and regression design

Generate tiny deterministic images with Rust's existing image code where possible; optional Python generator is justified only if needed. Include distinguishable asymmetric non-square patterns, transparent regions, portrait/landscape/square, map values with known channel and normal directions, equal and differing priorities, missing channels, unicode/space paths. Use fake PBR helper and optionally fake ImageMagick process for failure/cancel/protocol tests; also run a separate actual ImageMagick pixel-oracle test when installed. Never download large models merely for a UI test. For geometry/pixel assertions prefer actual decoded images and independent validator rather than screenshot comparisons alone. For large resource tests use bounded sizes and track peak usage.

## 5. Initial acceptance campaign

1. Inventory manifest/lockfile, renderer, persistence boundary, job lifecycle, file dialogs and existing tests. Verify actual Graphify and workspace tool availability. Reproduce historical baseline; no product fixes during inventory.
2. Prove compatible framework-native GUI tools in a disposable app/session. Observe widget tree and real screenshot. Perform a harmless actual UI click, resize and crop/zoom. Verify coordinates, state, focus, physical pointer unchanged and no unrelated content. Measure background/occluded behavior; if unavailable use headless snapshots for supported verification, not desktop capture. Verify production has no control endpoint.
3. Prove guarded session ownership, negative cleanup cases, cancellation, stale/dead session handling and evidence survival. Exercise MCP stdio and actual registered Unsloth calls (owner registration may be necessary). Record every approval, including unknown outcomes.
4. First **product baseline** acceptance test: import disposable patches using supported UI or labeled fixture prep; exercise a control that actually exists in the current editor (e.g. Optimize layout), compare screenshots and verify computed placements/state. Export only if the existing path and dependencies are safe and ready. Do not require unimplemented new editor features in this infrastructure test.
5. After autosave/editor changes, extend acceptance: edit priority, generate layout, rotate/move to Workbench, save invalid draft, terminate owned process, relaunch same isolated profile, compare durable state and screenshots, return patch, confirm, generate selected fully supplied maps, assert pixels. Later add missing-PBR cancellation/fake and real-worker tests. Do not label fixture assignments as tested drag/drop or file chooser.

## 6. Handoff and permissions

Each test record states requirement, build revision, platform, isolation, inputs, actual UI path, expected/observed results, evidence, status and teardown. Use PASS/FAIL/NOT_RUN with cause (product/harness/environment/permission); partial routes are not proof of the required behavior. Maintain session logs, exact resumption point and permission history across context resets. A known failure is not a pass. No broad infrastructure redesign or unrelated features; freeze once the current harness gates pass.

## 7. Operational rules (binding; enforced through infrastructure)

Established 2026-12-13 after a blocked testing incident: an ordinary (feature-less) build silently ignored `--agent-session` and launched the real GUI under an unbounded blocking shell command; the feature build printed CLI errors but still exited 0. Root causes and permanent rules:

1. **Never assume an existing executable carries the required features.** Every feature-bearing artifact is built into a dedicated target directory (`target/agent-testing` via `CARGO_TARGET_DIR`) by `scripts/agent-gate.sh`, and each session run starts with the cheap bounded capability probe `--agent-session probe` (JSON contract on stdout, exit 0 only on a conforming build). The gate itself probes the ordinary build too and requires rejection.
2. **Never run a potentially persistent process through an unbounded blocking shell command.** Use the bounded execution helpers in `tests/common/mod.rs` (`run_bounded`, `spawn_no_wait`, `kill_owned`, `wait_until`): explicit per-operation timeouts, captured stdout/stderr, reliable exit codes, and cleanup that kills only the pid the test spawned (process tree on Windows). Compilation and other legitimate long workloads keep their own generous bounds; short CLI timeouts are never applied to them.
3. **Agent CLI exit codes are contractual:** `0` success, `1` operation failure (rejected path, missing/foreign marker, spawn/kill failure), `2` usage error, `3` agent interface not compiled in. An invocation containing `--agent-session` is handled or rejected before any GUI initialization; it never falls through to the regular GUI, and CLI-only operations never start a window.
4. **Never chain destructive filesystem tests against real system locations.** The system-directory guard (`is_unsafe_target` / `validate_session_dir` / `teardown`, incl. symlink and Windows junction rejection) is exercised by unit tests against disposable temp fixtures that mimic protected layouts. Real cleanup runs only against marked, disposable session directories. If a guard regresses, at most temp scratch is at risk.
5. **A timeout is a diagnostic result, not a reason to abandon work or to retry blindly.** Inspect captured output and process state, identify the cause (product, harness, environment, permission), and adapt the strategy. Record every observed refusal/approval event.
6. **Separate intentionally persistent GUI sessions from short-lived CLI operations.** Persistent sessions use `start` (nonblocking spawn + ownership marker) → `status` polling as readiness → `stop` (graceful, then forced, owned pid only) → `clean` (marked-directory teardown). Short-lived operations (`probe`, `status`, `clean`) must never initialize the GUI.

A deliberate hang-termination test (`tests/harness_bounded.rs`) proves timeout cleanup leaves an unrelated concurrently-running process untouched; the GUI smoke test proves ordinary startup still works with fully isolated env and owned-pid disposal.
