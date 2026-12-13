# PatchStitch — active handoff

Updated 2026-12-12 from the supplied prior handoff, README and owner's revised requirements. This is a migration plan, not an implementation session or a claim that the checkout has been inspected. Former names: AtlasChonker and Material Atlas Studio. Original handoff preserved at `history/legacy-material-atlas-studio-handoff.md` relative to this file. Product law: `Constitution/Spec.md`; terminology: `Constitution/Concepts_Dictionary.md`; harness law: `Constitution/GUI_Testing.md`.

## Current state

**CHECKPOINT / awaiting first migration assignment.** Legacy work stopped at an existing checkpoint commit (hash not supplied); prior agent reported no work running. No new code, scripts, installations, MCP registration or tests have been performed by the author of this handoff. Reconcile this record against the actual repository, current Git status, dependencies, tests and tool exposure before proceeding. No commit/push authorized by this document. Keep existing uncommitted changes if any. If `.handoff/todos.md` or logs already exist, merge task status rather than replacing them.

## Legacy implementation inventory (reported, not re-verified)

| Area | Existing implementation described by prior documents |
| --- | --- |
| UI | Native eframe editor, optional PBR slots, file picker/drop, `.atlasproj` save/reopen, undo/redo, layout preview, background generation/cancel |
| Layout | Deterministic edge-only/shelf search, independent scanline validator, aspect ratio validation, layout metrics and preview |
| Output | Rust shared geometry composition, PNG atlases + numbered layout + schema-checked JSON manifest; staged atomic output-folder replacement |
| Source handling | PNG/JPEG/BMP/WebP/TIFF/still AVIF; fingerprints, relink, alpha behavior, metadata warnings; existing resampling including Nearest/Lanczos3/Bicubic |
| PBR | Patched headless AwesomeBump helper and Win/Linux build scripts under `pbr/`; missing selected channels only, supplied map precedence, helper protocol |
| AI | Optional Kandinsky ImageSR (Albedo upscaling, not layout reasoning), private Python worker, CUDA readiness probe, alpha restoration; pinned weights and runtime artifacts, private uv cache, verified downloads |
| Persistence | Existing staged replacement for state and user settings; old multi-file project save/reopen and remembered output directory; target is now one autosaved workspace |

Reported module map (verify names before editing): `src/model.rs`, `src/layout.rs`, `src/export.rs`, `src/pbr.rs`, `src/resample.rs`, `src/resource.rs`, `src/schema.rs`, `src/settings.rs`, `src/persist.rs`, `src/sha256.rs`, `src/ai_integrity.rs`, `src/main.rs`; `ai/dependencies.lock.json`, `schema/material-atlas-studio-v1.schema.json`, `material_atlas_studio_spec_v1.2.md`. Legacy README and spec remain useful sources but are not the new behavioral authority.

## Historical verification baseline — preserve failures honestly

| Check | Last reported result |
| --- | --- |
| `cargo fmt --all -- --check` | Pass |
| `.research/cargo-with-msvc.ps1 clippy-strict` | Pass |
| Windows serial full suite | **43 passed, 1 failed** |
| Failure | `export::tests::ai_albedo_is_used_for_missing_pbr_after_worker_shutdown`, intermittent real AwesomeBump access violation `0xc0000005`, at then-current `src/export.rs:1512`; also observed with `RUST_TEST_THREADS=1` |
| Runtime archive extraction | Focused rerun passed; pinned Windows uv and Python archives hash-checked/extracted/launched |
| Managed AI runtime | `uv sync` stopped incomplete; torch and Kandinsky absent in prior `.research/runtime-assets/venv`; real CUDA inference and full Hugging Face model downloads not verified |
| Windows release | Existing `target/release/material-atlas-studio.exe` predates latest runtime/wheel changes; rebuild before distribution |
| Linux | Build, runtime and packaging not verified |
| GUI MCP / Graphify | Not established for PatchStitch by supplied documents |

The prior agent reported no CUDA GPU in its environment, not that the owner's current machine lacks a CUDA GPU. Recheck capability only when relevant and authorized. Do not misclassify the intermittent helper crash as a known harmless failure; it is an open reliability issue.

### Historical Windows gate

Reported Rust 1.98 pinned in `rust-toolchain.toml`, NASM, MSVC and Windows SDK; verify checkout and available tooling. Prior wrapper `.research/cargo-with-msvc.ps1` provides MSVC/SDK/NASM environment. `.research/` and `target/` reportedly ignored. Verify that local artifacts exist rather than reinstalling or searching global paths.

| Setting | Historical value relative to workspace |
| --- | --- |
| `RUST_TEST_THREADS` | `1` |
| `ATLAS_AI_FAKE_PYTHON` | `.research/ai-fake/venv/Scripts/python.exe` |
| `ATLAS_PBR_HELPER` | `.research/helper-build/awesomebump/awesomebump.exe` |
| `ATLAS_AI_TEST_RUNTIME_ARCHIVES` (optional) | `.research/runtime-assets` |

Use required absolute values for subprocess configuration if the verified wrapper requires them; prefer workspace-relative paths for routine native file operations. Historical test: `.research/cargo-with-msvc.ps1 test --locked --offline`; strict Clippy: same wrapper with `clippy-strict`; release: same wrapper with `build --release --locked --offline`. Follow actual wrapper syntax and current host authorization. Linux should use the pinned toolchain and native build prerequisites. Do not assume Windows commands ran on Linux or vice versa.

## Revised product direction (not implemented by this handoff)

- Native Windows/Linux Rust app named PatchStitch. Retain the useful existing implementation; no wholesale rewrite.
- Single automatically discovered, continuously autosaved workspace, one active project, explicit New Project/reset; recover draft/UI state and interrupted jobs. No required manual save or multiple project workflow.
- INPUT: required Albedo, optional Roughness/Height/Normal/Metallic, priority 0–255 (lower wins, default 1), drag/picker, atlas dimension limits.
- LAYOUT: code-only deterministic packing with priority area constraint, true Albedo preview/editor, quarter turns, moving/resizing, Workbench, per-patch arbitrary position/rotation. Persist each accepted edit. Confirm only a valid complete layout.
- BAKING: only missing requested PBR maps, external compatible provider, skip if fully supplied, cancel/recover, block if missing and no provider. Resolution clarification D2 outstanding.
- OUTPUT: user-selected destination and channels, Point default with alternative scale/rotation filters, ImageMagick final assembly from shared confirmed geometry. Retain atomic output and manifests where compatible.
- User-managed or app-managed external tools/weights, private AI runtime, safe owned bake-cache reset on explicit New Project. Never erase selected parent directories or original images.

Open decisions D1–D6 in the spec include exact grid rule, bake dimensions, arbitrary overlap, manual priority enforcement, normal/UV semantics and migration/upscaling UX. Owner decisions should be recorded there before finalizing affected behavior. Do not assume these block harness inventory or unrelated foundational work.

## Proposed task queue (sequence, not automatically authorized work)

| ID | Status | Assignment / exit gate |
| --- | --- | --- |
| PS-001 | NEXT | Reconcile repo and tools, inspect actual eframe/egui versions and code boundaries, reproduce baseline where practical; identify exact minimal GUI backend and Graphify setup. No product changes yet. |
| PS-002 | TODO | Prove owned-app UI observation/input using framework-native testing, implement guarded session supervisor + minimal MCP wrapper if needed; verify crop/zoom, resize, accessibility, safety, evidence, production exclusion and actual Unsloth integration. No general desktop control. |
| PS-003 | TODO | Single-state autosave/migration, durable recovery, New Project and isolated profiles. Force-close/restart acceptance. |
| PS-004 | TODO | INPUT and deterministic layout/priority constraints; reconcile grid rule D1. Independent validator and solver tests. |
| PS-005 | TODO | Interactive LAYOUT and Workbench; arbitrary mode, validation, confirmed revision; actual UI evidence. |
| PS-006 | TODO | Conditional BAKING; resolve D2, fix AwesomeBump crash, fake worker + real integration, cancellation/cache/provenance, tool selection. |
| PS-007 | TODO | OUTPUT through ImageMagick; preserve alpha/geometry, normal handling, selected map checks, Point/other filters, atomic export and real pixel tests. |
| PS-008 | TODO | Managed runtime/tool installation and optional existing Kandinsky role; verify full uv sync, package imports, device readiness, integrity/downloads/uninstall/cache clearing as applicable. |
| PS-009 | TODO | Full cross-platform release gates, Windows/Linux packaging/license notices, end-to-end four-stage acceptance, update README to describe implemented behavior. |

Exact next action when owner authorizes PS-001: read `AGENTS.md` and the Constitution docs, inspect exposed tools, open `Cargo.toml`/`Cargo.lock`/toolchain and the legacy spec if present; find the app update/render boundary and state/config paths; report current versions, what can be reused, baseline tests actually run, blockers and exact proposed setup. Prefer Graphify if available for unfamiliar code. Do not install tools, upgrade crates, download models or create new infrastructure merely to orient. After PS-001, owner can approve a bounded PS-002 implementation.

## Evidence and permission history

No new runtime evidence, tool authorization events or owned sessions exist from this document preparation; host-side visibility for past work was not provided. Preserve historical evidence when present; don't claim previous approval counts. New work shall log observed/owner-reported/unknown permission events, exact next action, test evidence, owned session state and cleanup outcomes as defined in Agents_Law.md. Use `.handoff/` for durable records and an ignored dedicated evidence directory for screenshots/logs, never scattered root artifacts.
