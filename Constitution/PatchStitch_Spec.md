# PatchStitch — Product and Engineering Specification

Status: owner requirements dated 2026-12-12, expressed as target behavior, not an implementation report. PatchStitch replaces the names AtlasChonker and Material Atlas Studio in user-facing identity. Existing source and legacy specifications are to be reconciled, not discarded. Preserve compatible features unless explicitly superseded. Open decisions at the end must not be silently promoted to owner-approved requirements.

## 1. Product and workflow

Native Rust desktop application for Windows and Linux; retain eframe unless a justified and authorized change is needed. It assembles material textures into a shared atlas geometry within user-specified output limits. Four named stages: **INPUT → LAYOUT → BAKING → OUTPUT**. Baking is conditional, so a fully supplied job has three active stages. Use clear progress, Back navigation, actionable validation and cancel controls. Do not silently reset earlier user edits.

Input changes invalidate only dependent results. Layout changes invalidate confirmation and any derived results that depend on the geometry. Output choices may alter required baking channels; re-evaluate prerequisites before export. Keep valid unaffected source and cached results. Never present stale results as current. A failed stage leaves the durable state recoverable.

## 2. Single continuously saved state

- There shall be one active workspace per user/profile. Normal launch discovers and loads the existing state at its established persistent path, or initializes one if absent. Subsequent saves reuse the same state file; no Save As / multi-project workflow is required. Reuse platform user-data conventions and existing `persist.rs` where appropriate.
- Autosave every accepted change: imports, map assignment/removal/relinking, priorities, dimensions, draft/confirmed geometry, Workbench, selected stage, UI selection and relevant view state, tool choices, output folder, selected channels, sampling and recoverable job metadata. Preserve undo/redo behavior where compatible; do not silently discard existing history on upgrade. During drags/text input, coalesce transient events; a completed edit must become durable promptly and the UI must not advertise it as saved before the commit succeeds.
- Use versioned, validated state, atomic replacement and appropriate durable flush/backup semantics per OS. On corruption, recover the last valid revision or expose the failure without silently replacing it with empty state. Reuse source fingerprints and stable IDs. Handle missing/moved sources with relink, not deletion. Never auto-select an arbitrary legacy project if multiple are found; offer an explicit one-time import/recovery choice if needed. Legacy `.atlasproj` migration must preserve data and not overwrite the original file.
- Force-close/restart must restore the last durable revision, including an unconfirmed invalid draft and Workbench contents. A job that was running is recovered as interrupted, not magically still running or successful. Resume/retry only valid work; keep previous completed output. Test interrupted writes, cancelled jobs and actual process termination of an owned test instance.
- Protect against concurrent writers (one writer or explicit second-instance rejection). New Project is an explicit, confirmed reset of the same workspace; safely invalidate old job revisions and clear only owned baked-map cache content. Keep user preferences/tool installs, source images and final outputs. No background job from the old revision may write into the new one.

## 3. INPUT

Each patch has a stable ID and required Albedo source (alpha permitted), independently optional Roughness, Height, Normal and Metallic maps. Provide drag-and-drop and file selection for import and for assigning specific channels. Let the user replace/remove optional channels and relink missing files. Show useful previews, dimensions, alpha, file state, and clear errors. Priority is an integer 0–255 inclusive, default 1; reject or visibly normalize invalid values, never wrap overflow.

Preserve existing supported formats and aspect validation unless owner approves a change. Different resolutions with matching aspect ratios are acceptable. Avoid modifying originals, including metadata and alpha. Warn about source changes, low effective resolution, upscaling and sampling limitations. Missing optional sources are allowed in the draft; before proceeding to output, every requested channel must be supplied or derivable by a verified provider. Do not invent a missing-map success or silently fill it with a constant.

The user specifies positive atlas limits; validate dimensions and checked resource estimates before allocation. Desired output channels can be selected before output; always require Albedo per patch even when the Albedo atlas is not requested.

## 4. LAYOUT

### Automatic generation

Generate Layout computes a deterministic draft entirely through Rust algorithms. No reasoning model, AI API, image generator or external optimizer decides placement. Retain the existing deterministic solver and independent validator where useful; inspect the legacy edge-only rules before changing geometry. Optimize occupied geometric area/coverage subject to hard constraints, preserving aspect ratios and allowing quarter-turns. Prefer deterministic tie-breaking (stable IDs/seed) and bounded time with best-found score; no claim of global optimality without proof.

Priority rule from the owner's atlas workflow: for generated layouts, a lower-priority patch (larger numeric value) must never be allocated more area than a higher-priority patch (smaller numeric value). Equal-priority patches may differ in area. Use actual allocated pre-rotation area rather than source pixels or nontransparent pixel count. Check across all pairs, including differing aspect ratios. If constraints cannot all be met, explain why instead of returning a fabricated valid layout. Priority 0 is valid and must not cause division by zero.

### Interactive editor

The preview displays transformed Albedo on the actual atlas canvas, with alpha, patch boundaries, stable selection and useful zoom/pan. It is an editor, not just a static ID map. A user can select a single patch, rotate in 90-degree increments, move it to the Workbench, reinsert into empty atlas space, move and rescale it (preserve aspect ratio by default), and individually toggle Arbitrary mode to allow free position and rotation. Standard grid edits snap and show validity. Invalid draft edits may be kept so they can be corrected; never silently drop a patch. Workbench contents remain visible and recoverable. Preview and export share the same authoritative transform geometry, not separate approximations.

### Confirmation

Confirm Layout is enabled only with a valid draft: exactly one placement per required patch, nothing on the Workbench, finite positive geometry, entirely inside limits, every standard patch respecting grid rules and quarter-turn rotation, no disallowed overlaps. Pending decision D3: use the conservative no-overlap rule for all footprints, including arbitrary patches, until owner clarifies whether overlaps involving arbitrary patches are intentional. Transparent pixels do not excuse overlap. Edge touching is allowed. Use independent validation of standard rectangles and rotated geometry (not merely bounding-box overlap for arbitrary patches). For manual changes that violate priority ordering, warn and expose affected IDs pending D4; do not quietly change user geometry. Persist the confirmation revision; downstream work consumes that revision only.

## 5. BAKING

- Determine missing selected PBR channels per patch. Supplied maps take precedence. No provider is needed for fully supplied jobs. If selected channels are missing and no compatible verified provider is installed, block advancement and explain which patches/channels must be supplied, deselected or made derivable. Do not silently skip missing requested content.
- Use the existing patched AwesomeBump worker protocol when compatible; other PBR providers are optional future integrations. A generic AwesomeBump GUI executable is not assumed to implement that worker protocol. Probe compatibility and provider capabilities; do not label it ready until verified. Keep estimates/provenance visible.
- Generate per-patch derived textures at the required original dimensions (owner phrase: “original ATLAS versions dimensions”; see D2). Provisional interpretation for planning: original Albedo dimensions, with later scale/rotation during output. If the owner means allocated layout dimensions, the cache and invalidation design must reflect that; resolve D2 before finalizing bake behavior. No full-atlas baking in place of per-patch maps.
- Sequential or resource-bounded workers, explicit progress (patch/channel), cancellation, clean owned-child teardown, validated map dimensions and alpha. Derived maps inherit Albedo alpha; supplied maps retain their own alpha. Commit a baked result only after complete validation; failed/partial outputs remain uncommitted. Resume a cancelled/interrupted job using only verified cached results; otherwise retry. To finish the workflow, all selected missing channels must be resolved by successful bake or returning to INPUT to supply them/change channel selection.
- Cache identity includes patch source fingerprint, channel, provider/version, effective parameters and bake resolution; include any additional dependent geometry or upscaling revision. Do not reuse stale results after input/parameter changes. Support a user-chosen bake-cache location, with owned subdirectory and marker; see section 7.

Existing optional Kandinsky ImageSR integration is distinct from PBR estimation; it performs Albedo upscaling. Preserve its code and integrity mechanisms while reconciling its role with the new sampling/bake rules. It is not required for layout, fully supplied exports, or missing PBR unless an explicit provider workflow requires it. Do not expand or remove it without review.

## 6. OUTPUT

The user must choose a writable destination directory and select one or more of five atlas channels using checkboxes (Albedo, Roughness, Height, Normal, Metallic). Default selection behavior is an open UX choice; persist it. Before Generate, show the selected scaling/rotation sampling algorithm: **Point (nearest neighbor)** by default; offer tested alternatives. Make filter mapping explicit; exact quarter-turns should avoid avoidable resampling. Use the same selected sampling policy for scaling and arbitrary rotation; test actual results, not just command flags.

Rust owns geometry, validation, job management and manifests. ImageMagick is the final composition backend (new requirement; existing Rust composition may serve as reference/oracle or preview). Probe compatible executable/version and supported operations. Invoke direct argument arrays, not shell interpolation. Use explicit dimensions, transparent canvas/background, coordinate transforms, virtual canvas offsets, alpha and composition semantics. Apply identical placement geometry to all channels; correct tangent-space normal components for rotated textures and normalize when filtering requires it (confirm convention against existing fixtures, see D5). Preserve data-map color semantics; do not treat roughness/metal/height/normal as sRGB color images. Do not use alpha blending to conceal invalid overlap. Include gaps as transparent. Validate actual PNG dimensions, alpha, geometry and channel availability; use reference fixtures for point/filtered transforms, including rotated non-square patches. Source files remain read-only.

Keep compatible existing behavior: staged output folder, explicit overwrite/numbered folder/cancel when applicable, prior-output recovery on failure, optional numbered layout image and schema-validated manifest (preserve existing contract unless versioned migration is justified). Record patch IDs, transforms, UVs where meaningful, sampling, channel sources/provenance, warnings and versions. Do not overwrite an existing successful atlas set until the complete new set validates. Show success only after commit; cancelled jobs do not publish partial results. The output folder is never the bake cache.

## 7. External tool management and filesystem ownership

Settings let the user choose a managed installation root for ImageMagick, PBR helpers and supported models, or select an existing compatible executable/bundle instead. Paths are platform-native and validated, including spaces/non-ASCII. Existing ImageMagick CLI and AwesomeBump helper executables are distinct from AI model files; select the appropriate artifact type, verify it, and display readiness/errors. No redundant install if a compatible existing tool is selected. Managed AI workers still use a private pinned environment, even with externally supplied weights. Preserve existing uv/hash/lockfile mechanisms; no global pip changes. Downloads are cancellable, integrity-checked and license-aware. No download or installation without owner/user consent and applicable host permission. Never uninstall external user-managed tools.

A selected bake directory is a **parent** for PatchStitch-owned derived content, not a grant to erase the directory. Use a uniquely named managed child and ownership markers; check canonical path containment, symlinks/junctions/reparse points, overlap with source/output/installation/state directories and active workers. New Project wipes only the previous owned bake content after stopping its jobs; refuse unsafe or ambiguous paths, report failure and preserve unrelated data. Never clear a drive root, user folder, arbitrary output folder, shared install or general TEMP. Preserve previous final output. Document cleanup consequences before reset.

## 8. Required acceptance coverage

| Area | Evidence required |
| --- | --- |
| State | Create/edit/force-close/reopen; restore exact committed stage, draft, workbench, priorities, options and path; interrupted write and old job tests; migration/relink |
| Input | Drag/drop and picker (or separately classified OS integration); optional channels, alpha, aspect mismatch, 0/1/255, invalid values, missing file |
| Solver | Determinism, different ratios/priorities, quarter-turns, area ordering, bounds, impossible layouts, independent validator, performance at representative counts |
| Editor | Real UI selection/move/rotate/scale/workbench/return/arbitrary, overlap/bounds rejection, confirmation gate, invalid draft survives restart |
| Bake | Fully supplied bypass; missing provider block; fake deterministic worker; real helper integration; cancellation/retry/cache invalidation; correct dimensions after D2 |
| Output | Point default; alternatives; selected channels only; exact known pixel fixtures, alpha and normal rotation; ImageMagick probe; atomic failure/cancel; paths with spaces and Unicode |
| Safety | Source hashes unchanged; owned-cache reset leaves sentinel outside untouched; missing/mismatched owner and links refused; no production test listener |
| Platforms | Windows and Linux build, test and actual launch; real workers and release packaging verified independently; report unavailable hardware |

## 9. Owner review decisions (not yet confirmed)

| ID | Question / provisional approach |
| --- | --- |
| D1 | Exact grid rule and legacy edge-only constraints: inspect the old specification and solver. Do not equate any integer pixel placement with the intended grid without evidence. Provisional: standard grid follows reconciled legacy/new snapping rule; arbitrary bypasses snapping only. |
| D2 | Bake dimensions: original Albedo source dimensions versus dimensions allocated to that patch in the confirmed atlas. Provisional source dimensions for planning, owner confirmation before final bake contract. |
| D3 | Overlap in arbitrary mode: wording may allow arbitrary patches to overlap. Conservative provisional policy is no overlapping footprints for any patch. If overlap is desired, define z-order, blend and cross-map behavior explicitly. |
| D4 | Priority after manual editing: hard invariant for auto layout; provisional warning for manual priority inversion. Confirm if manual confirmation must enforce priority too. |
| D5 | Normal-map tangent convention, image origin, UV reporting for arbitrary rotations and supported non-Point filters: inspect existing tests/manifest and define a consistent, verified contract before shipping. |
| D6 | Existing project-file migration and optional Kandinsky UX: preserve originals/implementation; decide whether any legacy import UI or optional upscaling remains exposed once new workflow lands. |

These questions do not block repository orientation, harness setup, core autosave work or unrelated deterministic tests. Do not implement irreversible choices under an unconfirmed interpretation. Update this spec with owner decisions rather than hiding them in handoff prose.
