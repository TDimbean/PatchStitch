# PatchStitch — Product and Engineering Specification

**Revision:** 2.0 — owner requirements and layout-algorithm revision, 2026-12-12  
**Status:** Normative target behavior; not a claim that the current implementation meets this specification.  
**Former names:** AtlasChonker, Material Atlas Studio  
**Platforms:** Windows 10/11 x64; Linux x86_64 (X11 and Wayland)  
**Language:** Rust (native desktop application; retain the existing egui/eframe architecture)  
**License goal:** MIT for PatchStitch's own code, subject to third-party license compatibility and distribution review.

This document supersedes `material_atlas_studio_spec_v1.2.md` and `Constitution/PatchStitch_Spec.md` as the product specification. The older documents are historical engineering references only. The Constitution, Agents_Law and Concepts_Dictionary govern project conduct and vocabulary; GUI_Testing.md governs testing. Preserve compatible working code, fixtures, output contracts and safeguards. Where legacy tests assert superseded behavior, update them with explicit rationale rather than weakening unrelated coverage.

**Reading convention:** MUST / SHALL are requirements; SHOULD is a preference. Explicitly marked provisional decisions are implementation proposals, not owner-confirmed choices. They must be recorded and resolved before shipping behavior that depends on them (Section 15).

## 0. Product summary and non-negotiable principles

PatchStitch assembles individual material textures into a compact, shared texture atlas. The user supplies patches, their relative priorities and maximum output dimensions. The application calculates a best-found draft layout, permits manual editing, optionally bakes missing PBR maps, and uses ImageMagick to produce the requested atlases.

There are four named stages: **INPUT → LAYOUT → BAKING → OUTPUT**. BAKING is conditional; a fully supplied job has three active stages.

1. Albedo is required as an input for every patch, whether or not an Albedo atlas is exported. Roughness, Height, Normal and Metallic are optional independent inputs.
2. One continuously autosaved workspace per user/profile. Closing or force-closing must not require recreating the session. No normal Save As / multi-project workflow.
3. Maximum atlas width and height are upper bounds, not required dimensions. Do not upscale solely to fill them. Determine the actual output extent from the layout.
4. The automatic layout uses deterministic computational geometry in Rust, never a reasoning model, image generation model, cloud service or external solver.
5. Equal priority means an approximately equal target pixel area, not equal widths/heights or equal scale factors. Smaller priority numbers are more important: 0–255 inclusive, default 1. No lower-priority patch may receive more area than a higher-priority patch in an automatically generated layout.
6. Include every patch exactly once. Preserve all source content, including transparent borders, and preserve aspect ratios. No deliberate crop, stretch, repeat or silent letterboxing.
7. Automatic placements are axis aligned and may rotate non-square patches by 90 degrees. Standard manual placements use quarter turns; per-patch Arbitrary mode permits free position and rotation.
8. No invalid layout may be confirmed or exported. Preserve invalid drafts so the user can repair them. Use an independent geometry validator, not merely the optimizer's own assertions.
9. Supplied maps take precedence over derived maps. Bake only missing requested PBR channels. Generated PBR maps are estimates, not measured physical material properties.
10. All exported map channels use the same confirmed geometry, actual canvas, and source-to-atlas transform. Preserve alpha and correctly transform tangent-space normals.
11. Point (nearest neighbor) is the default output sampling algorithm. Offer verified alternatives. ImageMagick is the final composition backend; Rust retains responsibility for layout, correctness, validation, process orchestration and export metadata.
12. The user's source files, unrelated data and previous successful outputs are never modified or deleted by ordinary operations. No partial job may be reported as a successful export.
13. Offline layout and fully supplied export with an available compatible ImageMagick executable must not require a PBR provider, AI model or internet connection.
14. Report bounded-search results as best found, not globally optimal unless proven. Never silently relax hard constraints to claim success.

## 1. Intended user workflow

| Stage | User actions | Gate to advance |
| --- | --- | --- |
| INPUT | Add/drop Albedo images, attach optional maps, edit names and priorities, set maximum dimensions, choose desired maps. | Valid Albedo inputs and limits; selected supplied map ratios valid. Missing optional sources may proceed to layout. |
| LAYOUT | Generate Layout; inspect interactive Albedo preview; select, rotate, move, rescale, use Workbench and Arbitrary mode. | Explicit Confirm Layout; all patches placed and valid, none on Workbench. |
| BAKING | If requested maps are missing, use a verified compatible provider to generate them; monitor progress, cancel or retry. | All requested missing channels successfully baked and validated, or resolved by returning to INPUT. Skip entirely when no requested channels are missing. |
| OUTPUT | Select one or more output map checkboxes, sampling algorithm, atlas name and explicit output directory; Generate; inspect results. | Valid confirmed layout, all selected channels available, compatible ImageMagick and writable output directory. Success only after staged validation and commit. |

Launch restores the active workspace, including the current stage, rather than starting empty each time. Back navigation preserves work; edits invalidate only dependent results. The application never silently replaces a manually edited layout with an optimizer result. Regeneration is explicit; preserve undo where compatible and warn before replacing a draft.

Map selection must be available before baking so the application can plan required channels; it is also editable in OUTPUT. If a changed selection requires new baking, route back to BAKING or INPUT rather than skipping missing work. If the user deselects missing channels, recompute requirements. Albedo remains a mandatory input even if its output checkbox is off.

## 2. Functional requirements

### 2.1 Single-state persistence and project settings

| ID | Requirement |
| --- | --- |
| PRJ-01 | One durable active workspace per user/profile. Discover an existing state file and keep writing to that same path. Normal launch restores it; initialize only when no state exists. |
| PRJ-02 | Autosave all accepted state changes without a manual Save action; retain stable patch IDs and relevant undo/redo behavior. |
| PRJ-03 | User specifies positive maximum width and height in pixels. Offer common/custom sizes and swap dimensions; no mandatory power of two or fixed square shape. |
| PRJ-04 | Validate resource limits, checked pixel arithmetic, memory and disk budgets before heavy processing. |
| PRJ-05 | Require a user-chosen writable output directory. Remember the choice in state; do not silently select Desktop or home. |
| PRJ-06 | Persist selected output channels (any nonempty subset of five), output name, filter and external tool choices. |
| PRJ-07 | New Project explicitly resets the single workspace, clears only owned baked-map cache content, and retains user preferences/tool installs and source/output files. |
| PRJ-08 | Use versioned state and safe migration from legacy `.atlasproj` data. Do not silently overwrite legacy files or choose among multiple old projects without explicit user selection. |
| PRJ-09 | Missing/moved sources remain attached as recoverable references with relink actions; content changes invalidate affected results. |
| PRJ-10 | Save the full draft/confirmed layout, maximum and actual extent, search metadata, selection, Workbench and relevant view state. |
| PRJ-11 | Restore an invalid or unconfirmed draft exactly as last durably committed, without automatic correction or regeneration. |
| PRJ-12 | Record bake/cache provenance, job status and output records; a running job on restart becomes interrupted, not successful. |

#### Persistence contract

Persist input paths and fingerprints, metadata, priorities, source IDs/counters, output options, layout geometry and per-patch mode, Workbench membership, selected stage, UI selection, meaningful zoom/pan, confirmation revision, relevant history and recoverable job metadata. Transient pointer positions or intermediate drag frames need not be individually durable, but each accepted edit must be committed promptly. Coalescing is acceptable only if no completed edit is falsely advertised as saved. Show a clear save failure and retry if persistence cannot complete.

Use versioned, validated serialization and the existing staged replacement machinery where suitable. Write a temporary file on the same filesystem, flush durable data, replace the prior state atomically using platform-correct semantics, and retain a recoverable valid revision. Recover corrupted/incomplete writes without silently replacing all data with an empty state. Distinguish the last durable revision from a pending in-memory revision; no guarantee can be made for an edit that has not yet been committed or for hardware failure outside the application's control.

Protect against concurrent writers with a single-instance lock or explicit second-instance rejection. Workers carry workspace identity, dependency revision and cancellation identity. Stale results must not mutate a newer workspace. New Project is a confirmed reset of the same workspace, not a second project file. Stop owned jobs first, validate the cleanup target (Section 8), invalidate the old revision, and retain the prior workspace if reset cannot be completed safely.

### 2.2 INPUT — patches and source images

| ID | Requirement |
| --- | --- |
| MAT-01 | One required Albedo and up to four independently attached PBR maps per patch. Drag/drop and file picker for individual slots and bulk Albedo imports. |
| MAT-02 | Accept alpha and opaque images. Preserve full source bounds, including transparent borders. |
| MAT-03 | Stable monotonic integer ID, unique user-facing name, optional description, priority integer 0–255 (default 1), per-map metadata and settings. |
| MAT-04 | Rename, reorder, change priority, add/replace/clear optional channels, remove patch, relink moved sources; replacing an image preserves the patch ID. |
| MAT-05 | Display thumbnails, original oriented dimensions, aspect ratio, format, alpha, file state, source provenance and missing-channel status. |
| MAT-06 | Apply EXIF orientation where supported before measuring dimensions or processing pixels. Reject corrupt/unsupported images and unsafe decode sizes with actionable errors. |
| MAT-07 | Validate each attached PBR source's exact aspect ratio against Albedo. Different native resolutions are permitted. |
| MAT-08 | Supplied map wins. Only requested missing channels may be baked; retain unselected attachments without processing them. |
| MAT-09 | Source changes detected by fingerprints invalidate relevant bake/output results. Original files remain read-only. |
| MAT-10 | Expose relevant provider preset/detail settings only where needed; record effective parameters and per-channel provenance. |

Preserve the current supported PNG, JPEG, BMP, WebP, TIFF and still AVIF decoding where verified. Keep existing format fixtures, including AVIF alpha and high-bit-depth cases; document unsupported variants instead of inventing compatibility. Validate both target platforms. Reject decompression bombs and arithmetic overflow.

Albedo defines the canonical unrotated dimensions and aspect ratio. Use checked integer products for exact source-map ratio comparison:

```text
map_width × albedo_height == map_height × albedo_width
```

A 512×256 Albedo and 2048×1024 Height are compatible; 512×512 Albedo and 1024×1023 Normal are not. Never crop, stretch or rotate a supplied source to conceal an input mismatch. Flag mismatches immediately; block the job when that channel is selected. An unselected invalid attachment may be retained and visibly flagged. The source-ratio rule is distinct from the final raster rounding allowance in Section 4.

For each patch and selected channel:

```text
if channel == Albedo: use required supplied Albedo
else if channel has a supplied source: use it
else if valid compatible baked result exists: use that result
else: require baking with a compatible provider, or resolve the missing input
```

Unselected channels are neither baked nor exported. Do not overwrite or replace a supplied map with an estimated result, even if a provider generates it as an internal dependency.

## 3. GUI / UX and interactive layout editor

Use a responsive native egui/eframe layout, with visible stage navigation and a clear current-stage action. Main controls remain reachable at 1280×720 and scale at high DPI. Keep the existing visual assets and usable controls unless incompatible with the revised workflow. No external browser is required.

- INPUT: patch list, Albedo and PBR slots, inspector, maximum dimensions, output channel selection, Generate Layout.
- LAYOUT: central interactive Albedo canvas, visibly distinct Workbench, patch inspector, transform controls, actual/max dimensions, diagnostics, Confirm Layout. Show the maximum available envelope even if the actual export is smaller, so the user can expand within it manually.
- BAKING: missing-channel queue, provider readiness and parameters, per-patch/channel progress, cancel/retry and Back to INPUT. No visible external helper terminal/window for managed work.
- OUTPUT: channel checkboxes, explicit destination picker/editable path, atlas name, filter selection with Point default, output preview, Generate, cancel and open-folder action.

### 3.1 Interactive behavior

1. Clicking a patch in the list or canvas selects the same stable ID. Show source name, priority, dimensions, scale, transform, target/actual area and placement mode.
2. Rotate a standard selected patch by 90-degree increments (0/90/180/270), move it on the grid, and uniformly resize it. Preserve full source content.
3. Move a patch from atlas to Workbench, freeing its space; reinsert into empty atlas space. Workbench is not an output layer. Its contents and draft geometry survive restart.
4. Toggle **Arbitrary mode** on an individual patch to bypass standard grid snapping and quarter-turn restrictions. Support free position and finite arbitrary angle, using the same actual geometry in preview and export. Preserve aspect ratio. Returning to standard mode must show invalidity or offer explicit snapping; never silently alter unrelated placements.
5. Show overlap, out-of-bounds, grid, aspect and priority diagnostics. Invalid intermediate edits may be autosaved. No patch may disappear silently.
6. Confirm Layout is disabled while any patch is on Workbench, missing, duplicated, invalid, or subject to a disallowed overlap. Confirmation records a durable layout revision.
7. Support zoom/pan, Fit, 1:1, selection highlight, clear focus/keyboard navigation and accessible names. Undo/redo must update and autosave the same model. Preview must show transformed Albedo (not just colored ID boxes); optional ID view remains useful.
8. Show compactness and unused-area overlays, low-resolution warnings, actual output extent, priority target versus allocation, and search diagnostics. Do not imply that maximum-canvas underfill is a defect.

Provisional policy pending D1/D3/D4: integer-pixel standard placement with optional snap-to-edge guides, no overlap for any footprint, and warnings rather than automatic rejection for manual priority inversion. Automatic layouts always enforce hard priority ordering. Manual gaps are allowed; use the explicitly defined grid once agreed. Do not mistake the historical edge-only scanline invariant for a confirmed current grid rule.

### 3.2 Error and progress UX

Errors state what failed, the affected patch/channel/path, whether recovery is possible and a direct action. Examples: missing/relinked source, mismatched source aspect, no valid layout found within budget, invalid draft with Workbench count, missing compatible PBR provider, ImageMagick not ready, unwritable output, or failed autosave. Report actual progress per phase and patch/channel where measurable; cancellation remains reachable. Use background work and a bounded rolling diagnostic log. No default telemetry or user-image upload.

## 4. Geometry and validation contract

### 4.1 Maximum versus actual canvas

`max_width` and `max_height` are independently enforced upper limits. Actual output width and height are the smallest top-left-origin integer canvas enclosing the confirmed placed footprints, excluding Workbench. For automatic layouts translate the global minimum placed x/y to zero; then compute the enclosing bounds. Manual placement uses its displayed atlas coordinate origin and may intentionally leave top/left space; crop only unused right/bottom extent, never shift an explicitly placed patch or crop artwork without user action. Show the exact resulting dimensions before confirmation.

No automatic padding to the maximum or power-of-two dimensions. All selected atlas PNGs and the ID layout image have the same actual dimensions. Unassigned pixels are transparent, with no material ID. Transparent source borders still count as allocated geometry.

### 4.2 Aspect ratio and rounding

For an axis-aligned rectangle, use integer pixel edges, positive extents and half-open bounds `[x, x+w) × [y, y+h)`. Uniformly scale the source dimensions (swap for quarter-turn orientation) and round unavoidable fractional raster dimensions. Preserve exact rational ratio when feasible:

```text
actual_w × oriented_source_h == actual_h × oriented_source_w
```

Retain the legacy bounded raster tolerance as a provisional engineering default: each rounded dimension within 0.5 px of its ideal uniform-scale dimension AND relative aspect-ratio error at most 0.0025 (0.25%). Record scale and deviation; test adversarial ratios. If this tolerance cannot be met, search a different legal size or fail. Never silently relax it. This is not permission for independent X/Y stretching.

For arbitrary rotation, store the unrotated scaled rectangle and its actual affine transform about a documented pivot; its oriented corners define its footprint. Rounding the enclosing raster extent does not redefine the underlying aspect ratio. Use a single deterministic pixel-center and edge convention for preview, validator, sampling and manifest. Include enough room for the declared raster support so edges are not clipped.

### 4.3 Independent validation

Validate exactly one placement per required stable ID; no missing or duplicate patches; Workbench empty on confirmation; finite positive scale and dimensions; full footprint within maximum limits; actual extent consistent with placement; standard grid/rotation rules; aspect/quantization limits; and no disallowed overlaps. Edge touching is permitted. Source alpha cannot hide geometry overlap.

Use checked integer sweep/interval geometry for standard rectangles and robust oriented-rectangle intersection (e.g. separating-axis tests plus explicit edge-touch convention) for arbitrary placements. Bounding-box intersections alone are insufficient to reject disjoint rotated patches. Avoid allocating a max-width × max-height occupancy image for the optimizer/validator; a bounded raster oracle may be used for small test fixtures. Independently validate the transformed raster/coverage policy for export.

The old strict `edge_only` validator (all occupied scanlines are left-anchored prefixes; holes forbidden) may remain as a candidate strategy or diagnostic. It is not a universal requirement of the new editable layout. Compactness, low internal waste and edge adjacency are goals; do not reject useful standard arrangements solely for legacy edge-only slack pending D1. No inserted gutters by default.

### 4.4 Shared geometry and UVs

Use one authoritative placement model for every map, with top-left pixel and UV origin, clockwise angle convention and half-open raster bounds. For standard rectangles, normalize integer edges by actual output dimensions; for arbitrary placements, record source-to-atlas affine transform, oriented corners and bounding rectangle. A bounding rectangle's UV bounds alone do not describe an arbitrary rotation. Use actual output dimensions, not maximum limits, as UV denominators. Never reconstruct integer geometry from rounded UV decimals.

## 5. Automatic layout algorithm — normative objectives and reference design

This is PatchStitch's core feature. The optimizer consumes only patch metadata (Albedo dimensions, stable IDs, priorities), maximum width/height and deterministic search configuration. It never consults image content, alpha coverage, PBR files, a model or a reasoning API to choose geometry. It must remain a pure, independently testable Rust component.

### 5.1 Required result

Use the available space intelligently, preserve useful texture detail, distribute area fairly, account for relative priorities and find compact arrangements. Do not stretch textures or artificially enlarge them merely to fill the maximum canvas. When sources already fit, prefer retaining their native resolution when compatible with the priority and packing rules. A smaller output is a valid result, not a failure.

Equal priority implies approximately equal target area where feasible. Aspect ratio, native-size limitations and actual packing geometry can make exact equality impossible; explain deviations. Higher-priority patches must never have less allocated area than lower-priority ones in an automatic result. Equality across different priorities is allowed when constraints require it.

### 5.2 Initial area budget and equal baseline

For N > 0 patches, let w_i and h_i be each original oriented Albedo's dimensions, p_i its priority, and S_i its full pixel area (including alpha borders).

```text
S_i       = w_i × h_i
C         = max_width × max_height
B         = min(C, sum(S_i))
baseline  = B / N
```

Use checked integer arithmetic for areas and reject zero dimensions. Baseline is a target, not a reserved square or guaranteed final size. B is an upper area budget; it does not prove that the patches fit the two independent axis limits.

Examples (equal priority):
- Four 512×512 sources and 2048×2048 maximum: B = 1,048,576, baseline = 262,144, four 512×512 patches in a 1024×1024 output. Do not upscale.
- Four 2048×2048 sources and 2048×2048 maximum: B = 4,194,304, baseline = 1,048,576, four 1024×1024 patches in a 2048×2048 output.
- A single 512×512 source and a 1920×1080 maximum: actual 512×512, not 1920×1080.
- Equal-area baseline of 262,144 for 1:1 versus 2:1 yields ideal dimensions 512×512 versus approximately 724.08×362.04. Aspect-preserving integer rounding and placement refine the sizes.

### 5.3 Relative priority weighting (proposed reference default, D7)

The entire priority distribution determines allocation; a priority is not a fixed pixel size or a percentage of the atlas. Use a positive monotone weight, valid at zero. The recommended initial curve is:

```text
weight_i    = 1 / sqrt(p_i + 1)
raw_target_i = B × weight_i / sum(weight_j)
```

| Priority | Weight (approx.) | Relative weight vs priority 1 |
| ---: | ---: | ---: |
| 0 | 1.0000 | 141% |
| 1 | 0.7071 | 100% |
| 2 | 0.5774 | 82% |
| 3 | 0.5000 | 71% |
| 7 | 0.3536 | 50% |
| 15 | 0.2500 | 35% |
| 63 | 0.1250 | 18% |
| 255 | 0.0625 | 9% |

If every priority is identical (including all 0 or all 255), raw targets are equal. Increasing one patch's numeric priority should reduce its ideal relative allocation, all else being equal. Normalize over the whole set; do not round the weights to the displayed values. The chosen curve is tunable after golden-fixture review, not an owner-mandated mathematical formula.

### 5.4 Native-resolution constraints and feasible target redistribution (D8)

Default reference policy: no automatic enlargement beyond native Albedo dimensions, even if some other patch has much more resolution. A source may be downscaled when packing, fairness or hard priority ordering requires it. This per-patch ceiling is stricter than the aggregate no-fill-upscale rule and is provisional; the optimizer must never enlarge solely to consume the maximum budget. Manual deliberate enlargement may be supported with a visible quality warning.

Compute a continuous upper area cap U_i from the largest legal uniform scale for each of the two allowed orientations, constrained by max width, max height and scale <= 1. This accounts for a thin source whose native area fits B but whose length exceeds a limit.

To respect hard ordering under caps, use an effective cap E_i equal to the minimum of U_i and all U_j for strictly higher-priority patches (if none, E_i = U_i). A small important patch therefore constrains how large a less important patch may be. This is intentional under the proposed no-upscale policy. Explain limiting IDs in diagnostics, not merely a generic underfill warning.

```text
B_feasible = min(B, sum(E_i))
target_i   = min(E_i, lambda × weight_i)
```

Choose the common nonnegative lambda such that the sum of targets equals B_feasible (within numerical precision). A deterministic capped proportional redistribution / water-filling search suffices. If all caps are reached, stop; do not invent extra pixels. This redistributes unused budget rather than leaving raw targets unexamined. Equal-priority patches may differ only where useful source size or packing limits intervene. Keep the raw baseline, weighted target and capped target distinct for diagnostics.

The continuous target is not a proof of feasibility. For extremely thin or tiny patches, integer minimum-size constraints can make a proposed target unattainable. Determine legal raster sizes separately and search for a valid result. If no valid configuration is found, report the reason and the search limit. Do not drop a patch or silently waive priority.

For example, a 128×128 patch at priority 0 and a 2048×2048 patch at priority 1 cannot both keep full resolution, obey priority ordering and avoid upscaling. Under D8, reduce the lower-priority patch as necessary, show the limitation, and let the user change inputs/priority or make an explicit manual edit. Do not secretly upscale the small patch.

### 5.5 From target area to ideal dimensions

Let r = w_i / h_i. For a chosen target area t > 0:

```text
ideal_width  = sqrt(t × r)
ideal_height = sqrt(t / r)
```

For 90-degree orientation swap these ideal dimensions. Equivalently select a single uniform linear scale sqrt(t / S_i). Search legal integer dimensions around these targets using Section 4.2, and other scale levels if needed. Do not independently adjust one axis to fill a row. Check realized integer area after rounding; continuous target ordering alone is not enough.

### 5.6 Candidate generation and refinement

A deterministic multi-pass approach is recommended, not a mandated algorithm or new dependency. Reuse the existing shelf search and validator where applicable.

1. Preflight inputs, legal size ranges, priorities, axis limits, minimum-size and overflow conditions. Sort stable IDs deterministically; use a fixed recorded seed if exploring alternate orders.
2. Compute baseline, normalized weighted targets and feasible caps. Generate legal integer sizes and both orientations for non-square patches.
3. Construct a fast valid candidate when possible using shelf/row, skyline or guillotine packing. Try a bounded series of common scale levels, varied patch order, orientation choices and alternative row/column splits. A bounded MaxRects-style free-rectangle strategy is another useful candidate generator. Avoid factorial exhaustive search for large collections.
4. Explore multiple promising candidates rather than locking to the first successful placement. Refine via rotations, swaps, uniform size adjustments, local repacking, free-rectangle placement or a bounded beam. Preserve hard priority ordering after every accepted final candidate.
5. Normalize automatic origin, compute enclosing actual extent and exact geometric occupied area. Independently reject invalid candidates before scoring.
6. Return the best validated candidate found within the search budget. Fast/Balanced/Thorough or equivalent may change search work, not correctness. Cancel promptly and retain the previous draft; do not silently confirm a partial search result.

A legal candidate is not guaranteed by any heuristic. Distinguish mathematically impossible input (only when proven) from no candidate found within the chosen budget. Provide progress, candidate count and a reproducible seed; no global-optimality claim without proof.

### 5.7 Hard candidate filters

- Every input patch exactly once, no Workbench, positive legal size, no crop or deliberate anisotropic scaling.
- Standard grid only; quarter-turn orientation (0 or 90 suffices for packing non-square footprints), bounds and no overlap.
- Strict priority ordering using allocated pre-rotation geometric area A_i: if p_i < p_j then A_i >= A_j, including different aspect ratios. Compare realized integer areas, not opaque pixels or original source area. Efficient validation may compare the minimum area of each higher-priority group with the maximum of lower groups.
- No automatic source enlargement under D8. All placements must satisfy the independent validator, not just scoring heuristics.
- Actual canvas within both limits. No requirement to occupy the maximum canvas, or to make the output a square.

### 5.8 Candidate quality and reproducible scoring (proposed reference default, D7)

Optimize three competing qualities rather than maximum-canvas coverage:

```text
retention       = sum(A_i) / B_feasible
allocation_error = mean_i(abs(ln(A_i / target_i)))
allocation_fit  = exp(-allocation_error)
compactness     = sum(A_i) / (actual_width × actual_height)
```

All accepted candidates have positive areas. Handle degenerate/infeasible continuous targets explicitly; do not evaluate log(0). For numerical stability clamp harmless floating error, not actual rule violations. The retention metric measures useful allocated area under the feasible budget; compactness measures geometric occupancy of the **actual** output, never alpha coverage or maximum-canvas occupancy.

A suggested initial score (maximize):

```text
score = 0.60 × retention
      + 0.30 × allocation_fit
      + 0.10 × compactness
```

These coefficients are engineering starting values for regression fixtures, not owner-approved weights. Prefer a candidate that is no worse on all three metrics and strictly better on at least one (Pareto dominance). For ties within a documented stable numerical comparison tolerance, prefer more retained area, better allocation fit, more compact bounding extent, then aspect closer to the allowed envelope and fewer unnecessary rotations; finally stable ID/placement ordering. Scores must not depend on timing or hash-map iteration. If a different scoring strategy is adopted, document its tradeoffs and pass the same acceptance fixtures.

Do not pick a postage-stamp layout merely because it has no gaps; do not prefer a larger but artificially upscaled layout merely because it fills the envelope. Favor equal allocation for equivalent priorities while accounting for source limitations. Internal unused space is undesirable; reduce it when that does not cause disproportionate quality/fairness loss. Never apply the old coverage-first rule as a universal ranking policy.

### 5.9 Result contract and diagnostics

The solver returns a candidate layout, not a confirmed export. Suggested fields (adapt existing domain types, no gratuitous rewrite):

- Maximum and actual dimensions; seed, algorithm/version, search budget, candidates evaluated, score and metric values.
- B, equal baseline, B_feasible, total allocated area, actual geometric coverage and unused area; no misleading maximum-canvas percentage labelled as packing efficiency.
- Per patch: stable ID, priority, source dimensions, raw and capped target areas, realized integer placement, allocated area, scale, rotation, quantization deviation and relevant warnings.
- No-overlap/priority/geometry validation result and limiting constraints.
- Record whether optimality is proven (normally false). Manual edits preserve source/priority metadata but are separately labelled from optimizer results.

### 5.10 Golden layout fixtures

| Case | Expected outcome |
| --- | --- |
| Four 512×512 squares, limit 2048×2048, same priority | 4 native-sized patches, compact 1024×1024, no enlargement. |
| Four 2048×2048 squares, same limit/priority | 4 equal 1024×1024 allocations, 2048×2048. |
| One 2:1 and three 1:1, comparable sufficiently large sources | Preserve ratios; target equal areas; examine rotation/order alternatives; no hard-coded square allocations. |
| Equal priorities all 0 or all 255 | Equal target weights, no zero division, deterministic result. |
| Mixed 0,1,7,255 | Nonincreasing realized area as numeric priority increases; sensible relative weights, no missing patches. |
| 128×128 priority 0, 2048×2048 priority 1 | No inversion or implicit upscale under D8; limiting-source warning. |
| Native total under budget, but thin source exceeds one axis | Consider quarter turn and downscale where necessary; never exceed either max axis. |
| Single small source, rectangular envelope | Native compact output (or legal downscale if needed); no artificial right/bottom padding. |
| Mixed transparent/opaque sources | Use complete source dimensions, not visible-alpha bounds. |
| Same inputs and seed repeated | Same best-found geometry and reproducible score semantics. |
| Adversarial thin ratios, enormous dims, too many patches | Checked failure or valid bounded result; no overlap, overflow, crop or distorted fallback. |
| Legacy shelf candidate versus improved candidate | Evaluate new scoring and hard rules; do not blindly prefer old maximum-canvas coverage. |

Use additional user-approved real atlas collections as golden fixtures where available. Tests should assert invariants and objective quality, not freeze arbitrary arrangement coordinates unless a particular golden arrangement is the intended regression contract.

## 6. BAKING — conditional generation of missing PBR maps

### 6.1 When the stage runs

Compute the missing set over `(patch_id, selected_channel)` pairs, excluding Albedo and already supplied or validly cached results. If the set is empty, skip BAKING without launching, probing unnecessarily, or installing a PBR provider. If nonempty, show the queue and require a compatible ready provider (AwesomeBump-derived helper initially; other verified PBR tools/models may be supported later). If no provider is available, show exactly which slots need attention. The user can install/select a compatible provider, return to INPUT to attach the missing sources, or change the requested output channels. Do not silently fill missing maps with flat values or a different algorithm.

The stage is separate from atlas generation: it generates individual patch PBR maps, not atlas PNGs. The user may cancel and close the app. A cancelled, interrupted or failed bake is not completion; successful validated results may be reused on retry. OUTPUT must remain blocked for unresolved selected missing channels.

### 6.2 Resolution and provenance

Owner wording: generate missing maps at the original “ATLAS versions dimensions.” Provisional interpretation (D2): use the original decoded, EXIF-oriented Albedo dimensions, before layout-dependent scaling and rotation. Preserve native aspect ratio and full image. If the owner means the dimensions allocated in the confirmed layout, resolve that before locking the worker contract and cache identity. Do not mix the two interpretations.

Under the provisional source-resolution policy:
- Supply the unrotated original Albedo to the worker in the agreed input encoding. Do not use a screenshot, composite atlas, final rotated patch or previously resampled preview as input.
- Require each generated selected map to have the expected source dimensions and semantics; reject wrong-sized or invalid outputs rather than silently accepting them.
- Restore original Albedo alpha for generated maps. For RGB-based processing, prepare transparent border colors without introducing artificial black matte artifacts, and reapply the alpha mask.
- Apply output scaling, pixel rotation and normal-vector rotation later, once, in OUTPUT. A geometry-only edit need not rebake a source-resolution cache entry; a geometry-dependent provider or alternative owner-approved resolution changes that rule.
- Store source fingerprint, patch ID, channel, provider ID/version, effective preset/parameters, resolution, normal convention, output fingerprint and cache identity. Generated maps are explicitly estimates.

### 6.3 AwesomeBump and provider contract

Retain the existing versioned Rust `PbrGenerator`/worker boundary where present. AwesomeBump's ordinary GUI executable is not necessarily a compatible unattended worker. The historical project already reports a patched headless C++/Qt/OpenGL bridge; reconcile its actual protocol and state rather than restart the feasibility work unnecessarily. The prior handoff reports an intermittent Windows access violation; this remains a real integration blocker until reproduced and resolved or explicitly isolated.

- Prefer a separately built, pinned, audited helper with a narrow versioned JSON-lines or equivalent IPC protocol. Inputs: specific Albedo path, dimensions, missing-channel allowlist, parameters, owned output/staging directory and job identity. Outputs: machine-readable progress, result files, status and diagnostics.
- Initialize only when required; process affected patches serially by default. Allow internal dependencies but never replace user-supplied maps.
- Test actual capability, readiness, channel semantics and hidden/offscreen behavior. Show Ready only when the required protocol and practical self-test pass.
- On cancellation or shutdown, request graceful exit, wait a bounded period, terminate only the owned child/process tree if needed and release GL/GPU resources. No broad name-based process killing or lingering daemon.
- Use guarded staging and validate each result before committing it to the owned bake cache. Reject partial/corrupt results; preserve already valid results. On restart identify interrupted jobs without assuming a worker is alive or valid.
- Support Windows and Linux X11/Wayland with actual tests, not only compilation. Preserve fake-worker protocol tests separately from hardware integration tests.
- A failure of this integration blocks missing-map synthesis, not layout or fully supplied export.

AwesomeBump estimates PBR-like maps; it cannot measure physical material properties from Albedo alone. Preserve effective parameters and labels. The historical source notes conflicting GPL/LGPL license indications; MIT remains the goal for PatchStitch's own code, but helper distribution and compatibility require a release review. Do not assume process separation alone resolves licensing. Preserve third-party source revisions, modifications, notices and corresponding-source obligations where applicable.

## 7. OUTPUT — ImageMagick final generation

### 7.1 Preflight and sampling

Require a confirmed, durably persisted valid layout revision, at least one selected output channel, all selected channel sources available, an explicitly chosen writable output directory, and a verified compatible ImageMagick executable. The atlas name must be nonempty; sanitize only its filename representation. Persist these options. Do not recompute or silently change confirmed geometry at export.

Before Generate, offer a clearly labelled sampling algorithm for scaling and rotation:
- **Point (nearest neighbor)**, default; intended to preserve exact source samples for pixel-art/texture workflows.
- Bicubic and Lanczos3 or other tested alternatives, with an explicit mapping to the selected backend's filter/distortion behavior. Do not claim two differently named backend filters are identical without verification.

Quarter-turn rotation should be an exact pixel permutation when possible rather than introducing unnecessary interpolation. Arbitrary rotation uses the chosen sampling policy and an explicit transparent background, output extent and placement offset. Preserve the pivot and pixel-center convention. Do not allow implicit virtual canvas offsets to shift a patch. The selected algorithm must actually affect generated results, not just UI or metadata.

### 7.2 Rust and ImageMagick responsibilities

Rust owns the state, geometry, preflight, validation, source decode/metadata where needed, job planning, map-specific color/alpha and normal-vector corrections, child lifecycle, output verification and manifest. ImageMagick is the final composition backend for all selected atlas maps. Existing Rust composition can remain an independent reference/oracle or preview backend, not a silently substituted final backend.

Probe the configured executable/version and supported operations on both platforms. Use direct argument arrays and checked paths, not interpolated shell commands. Support paths with spaces and Unicode; guard against input strings being interpreted as options or unexpected ImageMagick pseudo-formats. Restrict delegates, resource limits and process execution to necessary functionality. No untrusted scripts or shell expansion from filenames or descriptions.

Build each selected channel into the same actual transparent canvas with explicit geometry and composition semantics. Staging and intermediates are allowed in owned scratch; source files remain immutable. Avoid allocating or retaining five full-resolution image buffers simultaneously when unnecessary. Use validated original sources and baked maps only; independently transform each map to shared placement geometry. A difference in original map resolution is not an excuse to stretch it.

### 7.3 Map semantics, alpha and normal rotation

| Map | Filename | Representation |
| --- | --- | --- |
| Albedo | `<atlas-name>-albedo.png` | sRGB color, source alpha |
| Height | `<atlas-name>-height.png` | Linear scalar (R=G=B), per-channel alpha |
| Roughness | `<atlas-name>-rough.png` | Linear scalar (R=G=B), per-channel alpha |
| Normal | `<atlas-name>-normal.png` | Linear encoded tangent-space vector, per-channel alpha |
| Metallic | `<atlas-name>-metal.png` | Linear scalar (R=G=B), per-channel alpha |

Preserve existing RGBA8 PNG output contract unless a separately approved format migration is made. For supplied maps preserve each map's own alpha; for derived maps use Albedo alpha. Treat opaque images as alpha 255. Warn about divergent supplied alpha masks, but never silently overwrite them. Unassigned pixels are transparent, not assigned to a patch ID. Do not trim source transparency.

Use appropriate color handling: Albedo is color, the other maps are data; do not apply sRGB transfer functions to scalar or encoded normal channels. Handle embedded ICC profiles where verified, otherwise warn. For filtered alpha, prevent edge halos with appropriate premultiplication/unpremultiplication and tested sampling semantics. Point should preserve exact source samples where the requested operation permits.

When a normal-map patch rotates, rotating RGB pixels alone is not sufficient. Decode tangent-space vectors, apply the corresponding XY transform using the documented image/normal coordinate conventions, preserve Z as appropriate, renormalize where necessary, and encode to the selected output convention. Support quarter turns and arbitrary angles. Point identity/zero-turn operations should not gratuitously alter valid encoded normals. Retain the existing OpenGL +Y versus DirectX -Y convention support where present; test the sign and orientation against asymmetric golden fixtures rather than assume a handedness. A derived normal baked in unrotated source space receives the same transform as a supplied normal; do not rotate a vector twice.

Preserve seamless-aware filtering for marked tileable sources if supported by the selected backend; use periodic/wrap-aware sampling where necessary. A filter cannot turn a nonseamless source into a seamless one. Warn when a filter, arbitrary rotation or optional enhancement can break seamlessness. Do not silently alter artwork to repair seams.

### 7.4 Export contract and atomicity

For example, name `environment`, with Albedo, Normal and Roughness selected, produces:

```text
environment-albedo.png
environment-normal.png
environment-rough.png
environment-layout.png
environment-atlas.json
```

The numbered layout PNG and JSON manifest are retained from the existing product contract. Do not emit unselected map PNGs. All output maps and layout image share exact actual dimensions. Layout PNG shows solid-color patch footprints and readable stable IDs within them when space permits; for tiny patches record the ID in JSON and do not paint across neighbors.

Preserve the existing named-output-folder convention and explicit Overwrite / Create numbered folder / Cancel behavior for a collision, unless the owner approves a different output structure. Stage on the destination filesystem, validate complete outputs (including manifest schema), and publish only as a complete set. Keep the prior successful output recoverable; on failure or cancel, remove only owned staging artifacts and restore the old set if necessary. Test recovery from forced process termination during commit. Never report success based solely on a zero exit code.

## 8. External tools, installations and filesystem ownership

The user may choose a managed installation directory for ImageMagick, PBR helpers and supported models, or select an existing compatible executable/model bundle. Use separate controls for executable paths versus model files; AwesomeBump and ImageMagick are utilities, not necessarily AI model weights. Existing ImageMagick may be reused without installing another copy. Existing generic AwesomeBump requires compatibility validation with the actual worker protocol. Existing model weights still require PatchStitch's own isolated pinned runtime.

Settings must show detected version, readiness, errors, install/verify/repair options as applicable, disk cost and cancellation. Do not automatically download or install tools without user consent. Pin and hash-check managed artifacts before execution; stage downloads as `.part`, reject hash/size mismatches, and use reviewed dependency locks. No floating latest code, global PATH modification, global pip install, unrelated cache mutation or unverified remote code execution. Never uninstall/delete user-managed executables or external model bundles.

The user may choose a directory for generated per-patch PBR textures. It is a parent for a uniquely identified **PatchStitch-owned bake-cache subdirectory**, not permission to erase its arbitrary contents. New Project wipes only the prior workspace's owned generated PBR cache, after stopping owned workers; it retains installed tools/models, original textures and final exported atlases. If no custom parent is selected, use platform-standard app cache/data storage. Persist ownership and cache location; disclose the reset consequence in UI.

Require canonical containment, ownership markers, link/junction/reparse checks, safe nonoverlapping paths (source, output, state, install, cache), and explicit rejection of unsafe roots. Never recursively clear home, drive root, system TEMP, a user-selected parent itself or any unrelated folder. Protect against path substitution during cleanup. If ownership cannot be proven or cleanup fails, stop and show a recoverable error. Tests must include an outside sentinel, symlinks/junctions where supported, missing markers, stale workers and similarly named directories.

## 9. Optional existing Kandinsky ImageSR integration

The inherited code reportedly includes an optional isolated Kandinsky ImageSR 2.0 worker and managed runtime. It is an Albedo enhancement/upscaling feature, **not** a PBR generator and never a layout solver. Preserve compatible existing code, pins and integrity mechanisms while reconciling its product role. Do not remove it or make it a new required feature without review. D6 covers whether/how it remains exposed in the new workflow.

If retained in the user-facing workflow:
- It must be separately explicit, optional and disabled by default; do not invoke it because an automatic layout has unused area. Point output sampling remains the default. Fully supplied output must work without the AI runtime.
- Support the existing verified local BF16/GGUF bundle contract and guided managed install where compatible; check required VAE/configuration assets, expected file sizes/hashes and actual device readiness. A transformer file alone may not constitute a complete model.
- Use private pinned Python/PyTorch/CUDA dependencies via the existing uv/lockfile approach; no global installation. Verify downloaded archives, wheels and weights against reviewed hashes, do not fabricate pins, and verify Windows and Linux separately. No `trust_remote_code` or unreviewed downloaded executable model scripts.
- Process only explicitly selected Albedo enhancement work; keep original source untouched, restore alpha accurately, show model/parameters and provenance, and warn that enhancement can invent detail, shift colors and break seamlessness. Never apply Albedo AI enhancement to supplied PBR maps by default.
- Sequence GPU-heavy workers; release Kandinsky before AwesomeBump if both are involved. A worker runs only for an active job and exits on completion/cancel/failure. Test actual GPU inference before Ready or supported claims. Do not silently fall back to unbounded CPU inference.
- Clearly define whether an enhanced Albedo is merely an export source or also an explicitly selected bake source; any change to the bake source invalidates dependent cache entries. Until D2/D6 are resolved, retain the original Albedo as the default baking source.
- On failure show retry, explicit non-AI alternative or cancel; never present mixed/unverified output as successful.

Historical model revisions, original upstream URLs and installer feasibility details are retained in the legacy spec and repository lock files as research references, not verified current dependency facts. The prior agent reported incomplete `uv sync`, no real CUDA inference and no end-to-end model-download verification; these remain gates. No dependency upgrade/download merely because a new spec exists.

## 10. Processing pipeline, revision management and job state machine

```text
Restore single durable workspace
    ↓
INPUT → validate sources, priorities, max dimensions and selected channel plan
    ↓ Generate Layout
LAYOUT → pure Rust candidate search → interactive draft → independent validation
    ↓ Confirm Layout (persist exact geometry and revision)
    ├─ no missing selected maps ─────────────────────────┐
    └─ missing selected maps → BAKING → validated cache ──┤
                                                         ↓
OUTPUT → choose destination, requested channels and sampling
       → validate confirmed revision, maps and ImageMagick
       → prepare/transform individual patches
       → ImageMagick compose shared actual canvas per channel
       → write layout PNG + manifest → validate → atomic commit
```

Changing input geometry, patch membership, Albedo dimensions, priority or maximum dimensions may invalidate confirmation and optimizer metrics. Keep the existing draft visible, mark it stale, and require explicit regeneration or revalidation/reconfirmation as appropriate. Changes to source pixels with unchanged geometry invalidate dependent image/bake/output data without discarding unrelated manual edits. Map selection changes invalidate the required-channel plan; output-only folder/filter changes do not force layout regeneration or source-resolution rebaking. Geometry-dependent providers invalidate their dependent results when geometry changes.

Use separate asynchronous jobs for layout search, baking, and output. Each job records its stage, immutable input revision, progress, result status and cancellation identity. Standard lifecycle: Idle → Preflight → Running → ValidatingResult → Committing → Completed, with Failed / Cancelling / Cancelled / Interrupted alternatives. UI remains responsive. Reject stale asynchronous results after state edits, reset or cancellation. Recovered partial jobs are never automatically marked Completed; verify retained results before resuming/retrying.

## 11. Agent-readable JSON and coordinates

Retain the existing JSON manifest and schema-validation architecture, versioning incompatible changes explicitly. A consumer must be able to reproduce the mapping between each source patch and final output without visual inference.

Required information:
- Schema/version, application version, atlas name, maximum and actual dimensions (distinct), selected output files and encodings, layout-image filename.
- Coordinate system: top-left pixel and UV origins, half-open pixel bounds, clockwise angle convention, pixel-center/pivot convention.
- Layout kind (automatic or manually edited), confirmed revision, optimizer seed/version and best-found metrics, used/unused geometric area, transparent/unassigned geometry representation. For rotated patches use oriented polygons or an equivalent precise representation; an axis-aligned unused-rectangle list alone may not describe the complement.
- Every patch's stable ID, name, editable description (default empty), priority, original per-channel source dimensions, optional fingerprints, pre-rotation allocated dimensions and area, placement mode, scale, rotation, raster bounds, oriented corners, UV bounds and authoritative source-to-atlas transform.
- Effective sampling/filter backend and version; per selected channel source/provenance (`user_supplied`, `awesomebump_estimate` or versioned equivalent provider provenance), effective parameters, normal convention and optional AI information only when actually used.
- Warnings, aspect quantization, alpha divergence and relevant resource/quality diagnostics.

Example (illustrative, not a complete schema): a single 512×512 Albedo patch under a 2048×2048 limit, only Albedo selected, exports a 512×512 atlas, with `max_size_px={width:2048,height:2048}`, `atlas_size_px={width:512,height:512}`, patch bounds `{x:0,y:0,width:512,height:512}`, UV bounds `(0,0)-(1,1)`, and geometric used area 262,144, unused area 0. No PBR helper is recorded as used.

Preserve relative export paths and Unicode names; do not leak absolute local source paths by default. Treat descriptions and imported metadata as data, not executable instructions. IDs persist across edits, reorders, autosave and restart. Editing exported JSON does not change application state automatically. Validate the manifest against the checked-in JSON Schema before commit. Update schema and compatibility tests together, and document migration for existing consumers.

## 12. Sampling limitations and resource constraints

Zero-gutter atlas images are not automatically mipmap-safe. Filtering and GPU mipmap generation can sample adjacent materials or unused transparent areas. Keep zero inserted gutters by default; show an actionable warning and optional half-texel UV insets for axis-aligned bounds where meaningful. Do not promise that half-texel inset solves mipmap bleed. For arbitrary transforms, provide authoritative UV mapping and document filtering limitations. A distinct mip-safe export mode, GPU compression or packed ORM format is future scope, not a hidden default.

- Keep native Rust editor lightweight, offline by default; lazy thumbnail decode and bounded caches.
- Use checked pixel counts and fallible allocations; RGBA8 uncompressed atlas memory is actual_width × actual_height × 4 bytes per map, plus source, preview, child process and encoder overhead. Before layout, use maximum dimensions for a conservative estimate; after layout, show actual estimates.
- Bound solver candidate count/work, background CPU workers, file/decode sizes, subprocess timeouts, staging disk use and retained preview buffers. Keep GPU workers sequential by default. Never freeze the UI for optimization or inference.
- Use an independently testable pure layout core, not a full-resolution pixel occupancy array. ImageMagick output process resource limits must also be verified, not assumed.
- On startup recover interrupted state and identify only proven-owned stale staging artifacts. No general TEMP cleanup or arbitrary process termination.
- Benchmark realistic collections (including dozens/hundreds of patches); report measured results on identified hardware, not invented speed guarantees.

## 13. Technical architecture and testability

Retain existing code boundaries wherever practical. Historical README reports `src/model.rs`, `src/layout.rs`, `src/export.rs`, `src/pbr.rs`, `src/resample.rs`, `src/resource.rs`, `src/schema.rs`, `src/settings.rs`, `src/persist.rs`, `src/sha256.rs`, `src/ai_integrity.rs` and `src/main.rs`. Verify actual checkout and dependencies before selecting changes.

| Boundary | Responsibility |
| --- | --- |
| State / persistence | Single durable workspace, migration, revision tracking, stable IDs |
| Input / source validation | Decode and metadata, exact aspect ratios, fingerprints, relink |
| Layout optimizer | Pure deterministic metadata-to-draft geometry, allocation and scoring |
| Independent validator | Legal placements, bounds, overlap, mode, rounding and priority rules |
| Editor / controller | Stage navigation, user-driven edits, autosave, shared geometry preview |
| PBR provider adapter | Missing-only bake requests, worker lifecycle, validation and cache |
| Optional AI adapter | Explicit isolated Albedo enhancement, integrity and worker lifecycle |
| Raster pipeline | Shared transform and map semantics; existing Rust reference/preview where useful |
| ImageMagick adapter | Verified executable, bounded direct arguments, final selected-channel composition |
| Exporter | Layout PNG, schema-checked manifest, atomic output and recovery |

Keep `Cargo.lock`, pinned toolchain and appropriate existing Windows MSVC/NASM wrappers; verify Linux dependencies separately. Prefer compatible existing Rust libraries for GUI, decoding, serialization, concurrency, checksums and property testing over gratuitous rewrites or upgrades. No requirement to restructure the project into multiple crates. Preserve existing icon artwork, notices and build behavior where verified.

All layout, validation, bake planning and export interfaces should be testable independently of the GUI. Use `Constitution/GUI_Testing.md` for the agent-accessible harness contract. First assess pinned egui/eframe compatibility with existing inspection/testing facilities. Prefer a feature-gated in-application test adapter with semantic widget queries, application-only screenshots/crop/zoom, input simulation, read-only state and owned isolated sessions, where supported. Do not inspect the user's desktop or use unrestricted OS input to get bearings. Do not claim MCP availability until live discovery and safe probes prove it.

Test-only interfaces, fake workers, fixture preparation and isolated config/output/cache locations must not affect real user state or production builds. Fixtures may arrange preconditions but cannot substitute for proving the actual UI action. Keep meaningful test/harness source version-controlled, scratch/evidence in guarded ignored locations. Verify Windows and Linux actual UI and release behavior separately.

## 14. Acceptance tests and definition of done

All applicable old format, alpha, persistence, mixed-map, normal, cancellation, integrity and atomicity tests remain valuable. Replace conflicting fixed-canvas, always-Albedo-output, priority>=1, edge-only-global, old baking-order and coverage-first assertions with explicit revised assertions, not a blanket deletion of legacy tests.

| ID | Scenario | Required result |
| --- | --- | --- |
| AC-01 | Albedo-only selected, no PBR or AI installed, compatible ImageMagick | Offline export of exactly selected map + layout PNG + JSON, no helper launch. |
| AC-02 | Any nonempty subset of five, including Albedo unchecked | Only selected maps exported; Albedo input remains mandatory. |
| AC-03 | PNG/JPEG/BMP/AVIF and existing supported WebP/TIFF | Decode, correct dimensions/EXIF, alpha, thumbnails; platform capability accurately reported. |
| AC-04 | Change names, priorities, order, attachments and dimensions; force-close | Restore last durable state and stable IDs, including selected stage and relevant view state. |
| AC-05 | Four native 512×512 squares under 2048×2048 | Exact compact 1024×1024, no upscale; equal area. |
| AC-06 | Single 512×512 under 1920×1080; single larger square | Small native output; larger source legally reduced to fit both limits; no forced padding. |
| AC-07 | Quarter-turn and arbitrary rotations, asymmetric fixtures | Correct pixels, source footprint, UV transform and vector rotation for supplied and derived normals. |
| AC-08 | Uniform scaling, quantization and transparent margins | No cropping/stretch; correct alpha; bounded rounding; explicit manual enlargement warning if allowed. |
| AC-09 | Random/adversarial optimizer candidates | Independent bounds/nonoverlap/ratio/ordering checks; no overflow or missing patch; reproducible seed. |
| AC-10 | Equal and mixed priorities 0–255 | Equal raw target weights for equal priorities; no priority inversion in auto results; cap limitations explained. |
| AC-11 | Low effective resolution, thin ratios and mixed source dimensions | Meaningful quality warnings; no artificial upscaling under default policy or distorted fallback. |
| AC-12 | JSON validation | Correct max and actual dims, exact shared transforms, map files/provenance and unassigned geometry. |
| AC-13 | Interactive preview and export | Confirmed Albedo layout, ID view, actual atlases and manifest agree on geometry. |
| AC-14 | Missing/corrupt source, invalid path, excessive dimensions | Actionable errors; no partial success, source untouched. |
| AC-15 | Cancel layout, bake, output; force-close active job | Durable state recoverable; owned worker shutdown/recovery; previous output intact. |
| AC-16 | Fully supplied job | BAKING skipped completely, no provider dependency. |
| AC-17 | Tampered/incomplete managed dependency artifacts | Reject before execution/use; safe owned partial cleanup. |
| AC-18 | Select existing ImageMagick/helper/model and custom install root | Compatible artifact reused; incompatible rejected; external assets not modified. |
| AC-19 | Real PBR/optional AI completes, fails or cancels | No owned worker remains running improperly; GPU resources released; genuine readiness only. |
| AC-20 | Supplied divergent alpha and derived map alpha | Supplied mask preserved; derived inherits Albedo; divergence warning. |
| AC-21 | Seamless source, Point and filtered sampling | Pixel/edge fixtures establish actual filter behavior; no unannounced seam modification. |
| AC-22 | Windows/Linux X11/Wayland, high DPI | Real launch, drag/drop, picker, preview and settings; separately verify native dialogs and hardware cases. |
| AC-23 | Unicode and spaces in filenames and tool paths | Safe arguments and correct output filenames, no shell expansion or option injection. |
| AC-24 | Repeat same inputs, settings, seed and tool versions | Deterministic geometry, manifest semantics and deterministic standard pixels within backend limits. |
| AC-25 | Overwrite existing output; simulate export/commit failure | Old set recoverable, no mixed-generation success. |
| AC-26 | Missing requested PBR with no compatible provider | Block and identify missing slots; allow install, input changes or deselection. |
| AC-27 | Real headless AwesomeBump helper | Windows and Linux missing-channel-only valid maps, correct dimensions, no visible helper GUI, crash/cancel handled. |
| AC-28 | Provider outputs wrong channel/dimensions; stale cache | Reject or invalidate; never substitute for supplied maps or mark ready falsely. |
| AC-29 | Compact packing with unavoidable gaps | Valid compact output when permitted by grid rule; gaps transparent; not rejected solely for old edge-only invariant. |
| AC-30 | 1001:1000 source resized to approximately 128×128 | Valid if actual uniform-scale rounding and stated aspect tolerance hold; deviation recorded. |
| AC-31 | Candidate fills maximum more but has poor fairness or unnecessary upscale | Reject hard violations; evaluate retained detail, allocation fit and actual compactness, not old max-coverage-only score. |
| AC-32 | Albedo 512×512, supplied Normal 1024×1024 | Exact source ratio accepted; independently transformed to shared patch dimensions; no bake for Normal. |
| AC-33 | Albedo 512×256, supplied Height 2048×1024, rotated patch | Both retain full content, identical placed geometry. |
| AC-34 | Selected Normal 1024×768 with Albedo 512×512 | Inline ratio error and blocked export. |
| AC-35 | Normal 1024×1023 with Albedo 512×512 | Exact ratio mismatch, no layout-tolerance loophole. |
| AC-36 | Supplied Normal and missing Roughness selected | Request only Roughness; preserve Normal; source-space bake resolution per resolved D2. |
| AC-37 | Compatible external ImageMagick, all requested channels supplied | Export offline without AwesomeBump/Kandinsky; no unnecessary install. |
| AC-38 | Provider emits a redundant supplied channel internally | Discard redundant estimate; supplied map wins. |
| AC-39 | Unselected supplied invalid map | Visible slot error; other valid selected outputs unaffected. |
| AC-40 | Editor moves a patch onto Workbench, resizes/rotates another; force-close | Restore exact durable draft and Workbench; confirmation blocked until valid. |
| AC-41 | Arbitrary toggle, off-grid motion, bounds/overlap and return to grid | Per-patch mode behaves consistently; independent validation and matching output; no silent edits. |
| AC-42 | Input changes during async job, output-selection change after baking | Stale result rejected; only affected state invalidated; missing work replanned. |
| AC-43 | New Project with custom bake-cache parent | Only owned derived cache wiped; outside sentinel, sources, tools, state safeguards and prior final output preserved. |
| AC-44 | State corruption, interrupted atomic write, duplicate application instance | Recover valid revision, do not silently empty data; protect against concurrent writers. |
| AC-45 | Test-only adapter, mock worker and isolated launch | No user state touched; production build lacks test listener; actual UI evidence for interactions. |

### Quality gates

Use formatting, lint, locked unit/integration suites, deterministic layout fixtures, independent property tests, pixel/normal/alpha goldens, mock-worker protocol tests and real hardware gates. Record actual run conditions and distinguish product failures from environment limitations. Run both Windows and Linux verification before claiming cross-platform completion. Do not remove a failing test merely to make the gate green. Keep licensing, dependency integrity, packaging and actual release build checks.

### Product definition of done

A Windows or Linux user can restore their single workspace, import Albedo and optional PBR channels, set maximum dimensions and priorities, generate a compact deterministic draft without unnecessary upscaling, edit it and confirm a legal layout, conditionally bake only missing requested maps, and export any chosen subset of atlas PNGs through ImageMagick. All selected maps share actual output extent and geometry, with correct transparency, normals, metadata and sampling. The user can cancel or force-close and recover their last durable state; unsafe cache deletion, partial exports and stale job commits are prevented. Fully supplied offline exports do not depend on AI/PBR providers. Missing-map synthesis is not complete until its real provider integration is proven. UI behavior and mathematical invariants both require evidence.

## 15. Owner decisions and delivery sequence

The following provisional details are explicitly disclosed; do not elevate them to approved product requirements without review. They do not block orientation, harness setup, core state safety or independent algorithm experiments.

| ID | Open decision | Proposed default |
| --- | --- | --- |
| D1 | Exact standard grid and permissible internal gaps | Integer-pixel placement, snap-to-edge guides, compactness as objective; do not universally enforce legacy left-anchored scanline rule. Confirm before locking editor grid semantics. |
| D2 | “Original ATLAS versions dimensions” for baked PBR | Native unrotated Albedo source resolution, transformed at OUTPUT; confirm if allocated patch resolution was intended. |
| D3 | Whether Arbitrary patches may intentionally overlap | No footprint overlap for any mode. If allowed later, define z-order, blend and per-map semantics explicitly. |
| D4 | Priority after manual editing | Hard area ordering for automatic generation; warning on intentional manual inversion. |
| D5 | Normal-map conventions and arbitrary transform/filter semantics | Preserve verified existing convention and prove with asymmetric golden fixtures; explicit pixel/UV origin and pivot. |
| D6 | Legacy project migration and optional Kandinsky UX | Safe one-time import/recovery only; preserve existing AI code, keep it optional and resolve its role before shipping. |
| D7 | Relative weighting and candidate-score curve | `1/sqrt(priority+1)` and 60/30/10 retention/fairness/compactness reference score, tuned against owner-approved examples. |
| D8 | Mixed source resolutions and deliberate upscaling | Default native Albedo ceiling per patch; allow only explicit manual enlargement if approved, with warning. Never upscale merely to fill the maximum. |
| D9 | Output checkbox defaults and optional extra outputs | Preserve sensible existing selections on migration; all five independently selectable, at least one required; retain layout PNG and JSON. |

### Incremental delivery

Follow the active handoff and reconcile actual repository state before work. The initial migration sequence remains:

| Task | Scope |
| --- | --- |
| PS-001 | Repository orientation, baseline and dependency/GUI harness compatibility |
| PS-002 | Guarded, isolated application test harness and MCP integration |
| PS-003 | Single-state autosave, recovery, migration and revision model |
| PS-004 | INPUT and revised deterministic compact priority-based layout algorithm |
| PS-005 | Interactive LAYOUT, Workbench, Arbitrary mode and independent confirmation |
| PS-006 | Conditional source-map BAKING and AwesomeBump stability |
| PS-007 | Verified ImageMagick OUTPUT, map semantics and sampling |
| PS-008 | External tool management, owned cache and optional AI integration reconciliation |
| PS-009 | Cross-platform actual verification, release packaging, license review and documentation |

Do not treat the inherited implementation as empty. The prior handoff reported an existing Rust editor, deterministic shelf optimizer, independent scanline validator, project save/reopen, fingerprints, PBR slots, output manifest/schema, atomic export and optional helper infrastructure. It also reported 43 passing and 1 intermittently failing Windows serial test, incomplete AI runtime, no real CUDA verification and unverified Linux/release packaging. These are historical observations, not current test results. Preserve evidence and resolve or accurately classify blockers.

### Superseded legacy assumptions

The previous fixed output size, mandatory Albedo output checkbox, manual multi-project save/reopen, priority minimum 1, equal-coverage-only priority scoring, universally required edge-only scanline layout, post-resize/rotation PBR baking, Lanczos3 default and Rust-only final composition no longer govern. Do not reintroduce them through old test expectations, UI defaults, schema examples or worker code. Keep compatible old engineering techniques, not contradictory product behavior.

Deliberately postponed: new reasoning/AI layout dependencies, cloud services, unrelated UI framework rewrites, measured photogrammetric PBR reconstruction, arbitrary nonrectangular source masking/nesting, GPU compression, packed ORM, distributed inference and telemetry.

## 16. Historical engineering references

The uploaded `material_atlas_studio_spec_v1.2(1).md` and legacy `material_atlas_studio_spec_v1.2.md` contain prior design research, test cases, worker protocols and upstream links. Use them as historical engineering evidence only. Recheck exact dependency versions, licenses and API support against the checkout and official upstream documentation when implementing or releasing; these references are not fresh compatibility verification.

- Existing repository `README.md`, prior handoff, `Cargo.toml`, `Cargo.lock`, `rust-toolchain.toml`, schemas, `pbr/` worker and `ai/` runtime/lock manifests.
- egui/eframe: https://github.com/emilk/egui
- ImageMagick: https://imagemagick.org/
- AwesomeBump: https://github.com/kmkolasinski/AwesomeBump
- Kandinsky ImageSR: https://github.com/kandinskylab/kandinsky-image-sr
- Rust image codecs: https://docs.rs/image/
- Native file dialogs: https://docs.rs/rfd/

**Authority reminder:** This `Constitution/Spec.MD` is the current product target. The legacy specification, old README, historical handoff and existing source code cannot silently override it. Update any stale document references to this exact path; record owner-approved changes here and reconcile dependent tests and handoff.
