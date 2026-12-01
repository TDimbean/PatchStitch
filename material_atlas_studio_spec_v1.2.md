# Material Atlas Studio - Product and Engineering Specification

**Status:** Workshop revision (v1.2; per-material supplied maps and missing-only AwesomeBump generation; bridge requires feasibility spike)  
**Prepared:** 2026-12-01  
**Working title:** Material Atlas Studio  
**Primary platforms:** Windows 10/11 (x64) and Linux (x86_64; X11 and Wayland)  
**Primary language:** Rust  
**License goal:** Open-source-friendly dependencies; a specific application license must be selected before release.

## 0. Product summary

Build a lightweight, offline-first desktop application that assembles individual material images into a tightly packed texture atlas. The user chooses an output canvas size, selects between one and five PBR texture maps, imports materials with names and importance rankings, and presses **Generate**. The app searches for the best *top-left-anchored, edge-slack-only* arrangement: preserve original aspect ratios and complete source content, use adjacent rectangles with no internal voids, and leave unused canvas only at the right/bottom edges when it cannot be used without breaking those rules. It resizes and optionally rotates patches, produces selected PNG maps, and exports an agent-readable JSON manifest and an ID-labeled layout diagram.

The GUI, optimizer, image composition, validation, resampling, and export run in Rust. Each material accepts a **mandatory Albedo input plus optional individually supplied Height, Roughness, Normal, and Metallic inputs**. For every *selected* map, the app uses the user-supplied image if present; **AwesomeBump runs exclusively to synthesize missing selected non-Albedo maps from that material's Albedo**. This requires an isolated, user-managed or automatically installed C++/Qt/OpenGL integration helper because upstream AwesomeBump is not a Rust library or a documented headless CLI. Optional **Kandinsky ImageSR 2.0** runs in an isolated Python/PyTorch child process. Neither helper is launched unless its work is actually needed. Users never need to interact with a separate application window or terminal.

### 0.1 Non-negotiable principles

1. **Albedo is mandatory**; Height, Roughness, Normal, and Metallic are independently selectable.
2. **One mandatory Albedo plus up to four optional user-supplied PBR source images per material.** User-supplied maps take precedence and must never be replaced by AwesomeBump. Missing *selected* PBR maps are synthesized by AwesomeBump and explicitly marked as estimates; a photograph does not measure real PBR material properties.
3. **Never crop any source image. Never deliberately stretch one axis independently of the other.** Rotation is restricted to 0 or 90 degrees. Limited integer-raster quantization is described in Section 4.
4. **No padding between patches, no enclosed voids, and no internal blank strips.** Unassigned canvas pixels are allowed **only at the right-hand and/or lower boundaries** and only if a higher-coverage legal arrangement cannot be found without breaking aspect/geometry constraints.
5. **Importance 1 is highest priority**, and any positive integer is valid. Higher numbers mean less important.
6. **Exact pixel coordinates and UVs** must correspond to final exported images, not merely a preview.
7. **Offline, native and functional without either helper if every selected map has a supplied source**; Kandinsky is optional and independently removable. AwesomeBump is needed only if at least one selected non-Albedo source is absent for at least one material.
8. **Deterministic output** for identical project, settings, engine versions, and explicit optimizer seed (within deterministic backend limits).
9. **Never silently violate any hard rule** to fill more canvas; report residual edge area and only decline when even a legal layout is impossible or not found.
10. **Images with alpha preserve transparency per imported map**, including through resizing/rotation; generated missing maps inherit the material's Albedo alpha mask. Divergent alpha in two user-supplied maps is warned about, not silently discarded.
11. **All selected maps use the same validated patch geometry**. Different input resolutions with exactly matching source aspect ratios are allowed; differing aspect ratios within one material are validation errors. A failed PBR helper is never silently replaced by a different algorithm.
12. **No visible external GUI/terminal** for managed AwesomeBump or Kandinsky work; failures must be surfaced in the Rust UI.

## 1. Intended user workflow

1. Launch the application into an empty project.
2. Enter an **atlas name** and desired **pixel dimensions** (e.g., 2048x2048 or 1920x1080). No power-of-two requirement.
3. Enable map checkboxes. Albedo stays enabled and cannot be unchecked.
4. Add each material's mandatory Albedo by drag-and-drop, multi-file import, or file picker; optionally attach a separate source image to any of its four PBR map slots.
5. For each material, review its mandatory Albedo and optional PBR-map thumbnails, give it a unique name and integer importance >= 1, and inspect each source's native resolution and aspect ratio. The UI immediately flags any supplied PBR input whose aspect ratio differs from Albedo, even if its pixel resolution differs only by a small amount. Configure AwesomeBump parameters only for missing selected maps.
6. Pick **Built-in (recommended)** or **Kandinsky ImageSR 2.0** as the upscaling backend. The AI backend offers a one-time managed installation or selection of existing model files.
7. Choose an output directory. Default: the current user's Desktop if it exists and is writable; otherwise a writable home directory with a clear notice.
8. Inspect the proposed packing in a live layout preview, including its **used-area percentage** and visibly distinct unused right/bottom edge regions. Optionally change optimizer search quality or seed and run **Optimize layout** again.
9. Press **Generate**. The app first validates aspect-ratio compatibility of all selected supplied map inputs, then computes which *selected* channels are missing for each material. Only when at least one channel is missing does it verify or offer to install AwesomeBump. The UI shows validation, layout optimization, preparation, resizing/upscaling, conditional AwesomeBump generation, composition, export, and completion, with actionable errors.
10. Open the output folder, inspect the atlas and layout PNGs, and use the JSON manifest in a game project or by a coding/asset agent.
11. Save/reopen the editable project and regenerate later without re-entering the settings.

## 2. Functional requirements

### 2.1 Project and atlas settings

| ID | Requirement | Priority |
|---|---|---|
| PRJ-01 | Create, save, reopen, Save As, and reset projects; unsaved-change indicator. | Must |
| PRJ-02 | Atlas name is nonempty; sanitize only its filename representation, not the user-visible name. | Must |
| PRJ-03 | User can type any positive integer atlas width and height in pixels. Offer common presets, custom sizes, and swap-width-height. | Must |
| PRJ-04 | Reject dimensions that cannot be represented, allocated, or written within platform limits; estimate RAM/disk usage before generation. No arbitrary power-of-two restriction. | Must |
| PRJ-05 | Output folder picker with Desktop default, writable-path validation, open-folder action, and persistent last-used path. | Must |
| PRJ-06 | Map selection can be changed at any time before or after a previous generation; dependent controls and export list update immediately. | Must |
| PRJ-07 | Albedo always enabled; allow any of the other four maps in any combination (1 through 5 output maps). | Must |
| PRJ-08 | Persist algorithm settings, backend, source references, material IDs, and map-generation options in an editable `.atlasproj` project file. | Must |
| PRJ-09 | Project can be reopened when external images were moved: show missing sources and offer a relink action without changing IDs. | Must |
| PRJ-10 | Save the previously successful layout seed, coverage percentage, and optimization metrics. | Should |
| PRJ-11 | Use edge-slack-only packing by default; full-coverage is an ideal outcome, not a precondition. Do not expose a stretch-to-fill fallback. | Must |
| PRJ-12 | Persist AwesomeBump engine version, selected processing preset, and installed-helper reference (without embedding unsafe absolute paths in export JSON), only when needed by derived maps. | Must |
| PRJ-13 | Allow each material's four optional PBR slots to be supplied or left empty independently of atlas-wide selection. Preserve attachments when a map is temporarily deselected. | Must |
| PRJ-14 | Compute missing PBR work per `(material, selected_map)` pair; require AwesomeBump only when at least one selected non-Albedo slot is empty. | Must |

### 2.2 Materials and source images

| ID | Requirement | Priority |
|---|---|---|
| MAT-01 | Add a material from one mandatory **Albedo** image plus zero to four optional **Height/Roughness/Normal/Metallic** images, independently supplied in each map slot (PNG, JPEG/JPG, BMP, AVIF; also WebP/TIFF where supported). | Must |
| MAT-02 | Accept alpha and non-alpha images. Preserve alpha end-to-end where present. | Must |
| MAT-03 | Store name, stable integer ID, importance integer >= 1, optional human description, **per-map** source path/dimensions/aspect/hash/alpha, and per-map processing settings. | Must |
| MAT-04 | Material names are unique within a project (case-insensitive comparison). Show inline duplicate-name validation. | Must |
| MAT-05 | Assign monotonic IDs starting at 1 on addition; never reuse deleted IDs in the same project. Reordering does not change IDs. | Must |
| MAT-06 | Support multiple materials with the same importance; use material ID as stable tie-breaker. | Must |
| MAT-07 | For every attached map show thumbnail, original pixel dimensions, exact rational aspect ratio, format, transparency badge, and last-known file status; show **Supplied / Missing -> AwesomeBump / Not selected** status for each slot. | Must |
| MAT-08 | Allow rename, edit importance, attach/replace/clear any individual map source, remove material, reorder, and bulk-add Albedo images. Preserve material ID when replacing an image. | Must |
| MAT-09 | Respect EXIF orientation **for each source** when applicable before determining aspect ratio and pixel transforms. | Must |
| MAT-10 | Reject corrupt/decompression-bomb images, zero dimensions, and unsupported frame types with human-readable messages. | Must |
| MAT-11 | Provide per-material AwesomeBump presets/adjustments **only for missing selected channels**; record effective parameters and per-channel provenance. | Must |
| MAT-12 | Accept PBR source maps at different pixel resolutions from Albedo **when and only when their original aspect ratios exactly match** after EXIF orientation (e.g., 512x512 Albedo and 1024x1024 Normal). | Must |
| MAT-13 | On attaching or replacing a map, immediately compare its ratio to Albedo using checked integer cross-products; flag a mismatch with both resolutions/ratios and a Replace / Clear action. Block generation if a **selected** supplied map is mismatched. | Must |
| MAT-14 | Uniformly resample every attached selected map **independently** to the same final allocated patch size, with the same atlas rotation and no crop/distortion. Never rescale one supplied map to match another supplied map's source resolution as a prerequisite. | Must |
| MAT-15 | If an optional map is not supplied and not selected, neither generate nor process it. If supplied but not selected, retain its source in the project without exporting it. | Must |

Input image dimensions are those of each decoded, EXIF-oriented source, **not** of a transparent-content bounding box. Transparent borders are still part of the complete source and must never be automatically trimmed.

#### 2.2.1 Source-map aspect-ratio contract (strict)

- **Albedo defines the material's canonical unrotated aspect ratio** and is the only map consulted by the packing optimizer.
- Every other **attached** map must have the *identical rational aspect ratio* after orientation metadata is applied: `map_width * albedo_height == map_height * albedo_width` (checked `u128` products). Compare integers, never rounded decimal strings or an epsilon.
- **Valid:** Albedo `512x512`, Normal `1024x1024`; or Albedo `512x256`, Normal `2048x1024`. Resolution differences are normal and are removed by independently resizing every selected channel to the optimizer's final patch dimensions.
- **Invalid:** Albedo `512x512`, Normal `1024x768`; or Albedo `512x512`, Normal `1024x1023`. No cropping, padding, aspect stretching, or automatic 90-degree rotation is permitted to conceal an input mismatch.
- Report this as an inline error immediately when a file is attached/changed, with map name, original dimensions, expected ratio, actual ratio, and Replace/Clear actions. **Generation is blocked only if the mismatched input belongs to a currently selected map**; otherwise the invalid attachment remains visibly flagged and must be fixed before selecting that map.
- This **exact cross-map source check** is separate from Section 4.2's small *final integer-raster quantization tolerance*: packing tolerances never excuse conflicting source-map ratios.

#### 2.2.2 Per-material missing-map policy

For each selected map `m` on each material `i`:

```text
if m == Albedo:                   require supplied Albedo; never AwesomeBump
else if user supplied map(i, m):  use that file exactly as authoritative source
else:                             derive only map(i, m) from Albedo via AwesomeBump
```

A supplied source **always wins** over a generated result. Do not silently overwrite, blend, replace, or regenerate a user-provided map. The helper is installed/launched **only if at least one selected `(material, map)` is missing**. In a mixed project, it runs only for those missing channels; a helper may generate internal dependencies but must never override supplied atlas channel outputs.

### 2.3 Supported maps and map semantics

**Required filename suffixes (exact):**

| Map | Filename | v1.2 content | Color interpretation |
|---|---|---|---|
| Albedo | `<atlas-name>-albedo.png` | Imported visual texture, resized/rotated, optionally AI-enhanced; AwesomeBump is not permitted to alter this authoritative color map by default. | sRGB color, with alpha |
| Height | `<atlas-name>-height.png` | User-supplied Height if present; otherwise AwesomeBump estimate from final oriented Albedo. | Linear scalar data |
| Roughness | `<atlas-name>-rough.png` | User-supplied Roughness if present; otherwise AwesomeBump estimate from Albedo. | Linear scalar data |
| Normal | `<atlas-name>-normal.png` | User-supplied Normal if present; otherwise AwesomeBump-derived tangent-space normal. | Linear vector data |
| Metallic | `<atlas-name>-metal.png` | User-supplied Metallic if present; otherwise AwesomeBump estimate from Albedo. | Linear scalar data |

**Important:** AwesomeBump estimates PBR-like maps from Albedo only for channels the user has **not** supplied. It cannot reliably determine true metal content, microsurface roughness, or geometric height from color alone. Only those generated channels are identified in the UI/manifest as **AwesomeBump-derived estimates**; imported maps are labeled **user-supplied**, not inferred. Source-image rights remain the user's responsibility.

For consistency, v1.2 writes **8-bit RGBA PNG** for all selected maps:

- Albedo: RGB holds color; A holds the resized Albedo source alpha (255 for opaque inputs).
- Height, Roughness, Metallic: encode scalar value as R=G=B. For **supplied** maps preserve that map's own alpha; for **derived** maps use the resampled Albedo alpha.
- Normal: RGB stores a unit tangent-space vector encoded as `0.5 * (N + 1)`; for **supplied** normals preserve their source alpha; for **derived** normals use Albedo alpha. Default convention is OpenGL-style `+Y`/green-up with an explicit input-map convention and project output convention (convert using Rust as needed).
- Different per-channel alpha masks are permitted when the user explicitly supplies different masks; warn about differences, never quietly replace supplied alpha with Albedo alpha. Geometry still matches identically.
- The manifest records **per material and per selected map** original source dimensions (if supplied), output dimensions, `user_supplied` versus `awesomebump_estimate` provenance, normal convention, and the AwesomeBump version/preset only for derived channels.
- Later: optional 16-bit Height PNG and packed ORM/MRA exports. Deliberately excluded from initial release.

**Generation order:** validate all selected supplied source ratios -> finalize common per-material layout -> independently resample each *supplied selected* channel to its assigned rectangle and rotate as required -> apply correct tangent-space XY vector rotation and renormalization for imported Normal maps -> compute the missing-channel list -> **only if nonempty**, run AwesomeBump on the final oriented Albedo of affected materials -> validate generated channels and restore Albedo alpha -> composite all requested channels into identical per-material rectangles. Generated channels never determine patch geometry or override supplied channels.

If only Albedo is selected **or all other selected source maps are supplied for every material**, skip AwesomeBump entirely. If some selected channels are missing and the helper is not ready, offer guided install/repair or cancel; do not silently substitute a different generator. Supplied maps must remain intact regardless of the PBR helper's availability.

### 2.4 Atlas export

Given atlas name `environment` and maps Albedo, Normal, Roughness selected, export exactly:

```text
environment-albedo.png
environment-normal.png
environment-rough.png
environment-layout.png
environment-atlas.json
```

If all five maps are selected, add `environment-height.png` and `environment-metal.png`. Do not export unselected map PNGs. The layout PNG and JSON are always produced.

Each generated atlas has the **exact requested width and height**, identical patch bounds and rotation across maps, with alpha preserved for each supplied map and inherited from Albedo for derived maps, and *transparent unassigned pixels* at permitted right/bottom edges (not an invented material). The layout image has the same pixel dimensions and contains only solid-colored material rectangles and clearly contrasted numeric IDs centered **inside** them; unassigned edge pixels use a neutral transparent or checker-indicative background and are never given a material ID. Colors are generated deterministically by ID and are not material colors. If a patch is too small to fit legible text, report that accessibility limitation and preserve the authoritative ID in JSON; never paint a label across another patch.

A success is reported only after every requested file is written, validated, and committed. Export to a temporary directory on the same filesystem and move results into the target as one guarded operation. If replacing existing files, first prompt for **Overwrite / Create numbered folder / Cancel**; preserve the previous successful output on failure.

## 3. GUI / UX specification

### 3.1 Window composition

Use a responsive native desktop layout:

```text
+--------------------------------------------------------------------------+
| App menu / project name                         Save  Settings   Help      |
+----------------------+-----------------------------------+---------------+
| MATERIALS            | ATLAS PREVIEW                     | INSPECTOR     |
| [Add] [Drop files]   |                                   | Selected: ... |
| [img] Rock   #1      |  Zoom / Pan / Fit / UV Grid       | Name          |
| [img] Sand   #2      |                                   | Importance    |
| [img] Moss   #3      |  colored layout or map preview    | Source info   |
| ...                  |                                   | Map options   |
+----------------------+-----------------------------------+---------------+
| Canvas: [2048] x [2048]   Maps: [x]A [ ]H [x]R [x]N [ ]M              |
| Output: [~/Desktop                  ][Browse]   Upscaler: [Built-in v]  |
| [Optimize Layout] [Generate]   Status / phase / progress / cancel          |
+--------------------------------------------------------------------------+
```

On narrow windows, the inspector becomes a tab/slide-out panel and the materials list can collapse. Main controls must remain reachable at 1280x720; scale cleanly at 4K and 125%-200% DPI. No embedded web browser or external local server is required.

Each selected material inspector provides five clearly labeled source slots: **Albedo (required)**, **Height**, **Roughness**, **Normal**, and **Metallic**. Each slot supports Drop / Browse / Replace / Clear (except Albedo cannot be cleared without deleting or replacing the material), thumbnail, dimensions, and source state: `Supplied`, `Missing -> AwesomeBump` (if selected), or `Unused` (if unselected). A supplied-map aspect-ratio mismatch is highlighted on that slot and summarized in Generate preflight. Preset controls are shown only for channels that need derivation.

### 3.2 Interactions

- Drag-and-drop one or multiple Albedo images anywhere into the materials panel; highlight the drop zone on hover. Dragging a file into a specific map slot attaches it to **that material/channel** rather than creating a new material.
- File picker supports multi-select. Folder picker is native (Windows dialogs / Linux XDG portal); expose an editable output path as a fallback.
- Clicking a material highlights its rectangle in the preview; clicking a rectangle selects its material.
- Preview modes: **Layout (ID colors)**, **Albedo**, and each generated/estimated map. Before export, lightweight previews may use placeholders clearly labeled as previews.
- Zoom with scroll, pan with drag, fit-to-view, 1:1 pixel view, rectangle hover tooltip with name/ID/px bounds/UV/importance and scale factor.
- Preview updates when dimensions, materials, map choices, or importance change. Heavy layout optimization is debounced or explicitly triggered and never blocks interaction.
- Add Undo/Redo for material/project edits; do not treat large completed exports as undoable filesystem operations.
- Keyboard and accessibility: meaningful focus order, shortcut hints, high-contrast selection, readable errors, dark/light theme, tooltips, and no color-only status.
- Progress has distinct phases with per-material progress, plus cancel when safe. Logs can be expanded but stay unobtrusive.
- Show used-area percentage, right/bottom unused-area overlays, warnings for pixel-starved materials, upscale ratios, AI texture seam risk, zero-gutter mipmapping, and AwesomeBump helper status **only when at least one requested map is missing**.
- Store window placement, theme, last folders, and AI configuration in platform-standard user config directories.

### 3.3 Error UX

Errors must include: what failed, which material or path, whether work is recoverable, and a direct action. Examples:

- `Moss.png is not a supported/decodable AVIF file. Choose another image.`
- `Rock is missing. Relink the source image to continue.`
- `No edge-only layout preserving these ratios was found. Try Thorough search, increase the atlas size, or change the material set. No source was cropped or stretched.`
- `Stone / Normal: source is 1024x768 (4:3), but Albedo is 512x512 (1:1). Choose a matching-ratio Normal image or clear this slot. No cropping or stretching will be performed.`
- `Stone / Height is selected but not supplied. AwesomeBump must be installed to generate this missing map. Install helper, supply Height, or deselect Height.`
- `Kandinsky could not start: CUDA driver/runtime mismatch. Retry with Built-in resize or repair AI installation.`
- `Output folder is read-only. Choose another folder.`

Log developer-level details to a local rolling log with paths redacted in any opt-in diagnostic export. No telemetry or image upload by default.

## 4. Geometry and feasibility: hard constraints

### 4.1 Default contract: edge-only slack, not strict full coverage

A complete no-crop/no-stretch rectangular tiling is not always possible with arbitrary source ratios and fixed atlas size. For example, a single 1:1 image cannot fully cover a 1920x1080 canvas without distortion or cropping. **The correct result is a 1080x1080 square anchored at (0,0), leaving an 840x1080 unused region on the right, with 56.25% coverage.** This is a valid, successful atlas.

There is **one default packing mode**: `edge_only`. It demands:

1. Every material appears exactly once, in one axis-aligned, positive-area rectangle.
2. Every source image is sampled in full with a uniform geometric scale, then optionally rotated 90 degrees; no cropping, perspective transform, aspect stretching, tiling/repeating, or letterboxing inside a patch.
3. All assigned rectangles have integer-pixel edges, are inside the canvas, and never overlap.
4. Patches touch directly where adjacent: **zero interpatch gap/gutter/padding**.
5. **Every occupied scanline starts at x=0 and has no holes.** For each canvas pixel row `y`, the union of patch intersections must be a contiguous half-open horizontal interval `[0, used_width(y))`, or empty. Rows without any occupied pixels may occur only *after* all occupied rows, at the bottom. Thus every unused pixel is on the right of that row's packed content, or in a terminal unused bottom band; no internal voids are possible.
6. The optimizer must **maximize occupied area first**, among layouts that satisfy all hard geometric and aspect-ratio rules; **100% coverage is ideal, not mandatory**. If a higher-coverage valid candidate exists within the explored search set, it **must beat** any lower-coverage candidate, regardless of secondary importance/quality scores. Importance determines how pixel budget is distributed **among equal-coverage candidates**. Never claim unused area was proven unavoidable unless exhaustive search or a solver certificate proves it.
7. Unused edge area remains explicitly unassigned in the manifest and transparent in map exports; color/alpha inside a material patch remains sourced from the image and does not count as negative space.

The `edge_only` validator accepts full-coverage layouts as a special case. There is no separate "strict full coverage" switch in v1.2, and no automatic "stretch to fill" behavior. Clearly distinguish **impossible due to constraints** from **not found within search budget**.

### 4.2 Aspect-ratio fidelity and integer-pixel quantization

Treat oriented source aspect as the rational number `source_width / source_height` (or its reciprocal for a 90-degree rotation). The solver works in integers and strives for exact rational equality:

```text
output_width * oriented_source_height == output_height * oriented_source_width
```

However, arbitrary integer output dimensions may require rounding a uniformly scaled *continuous* rectangle to pixel boundaries. This unavoidable raster quantization is allowed only if both tests pass:

```text
abs(actual_width - ideal_width_at_selected_uniform_scale) <= 0.5 px
abs(actual_height - ideal_height_at_selected_uniform_scale) <= 0.5 px
abs((actual_width/actual_height) / source_aspect - 1) <= 0.0025
```

The app must choose and record the scale used to compute the ideal dimensions; it cannot exploit rounding to produce visibly stretched thin or tiny patches. The 0.25% tolerance is an implementation proposal for the workshop and must be tested with adversarial ratios. If a legal nonzero integer size is unavailable under the tolerance, **fail or keep searching** rather than relaxing it silently. A "strict exact rational" diagnostic/test mode may also exist. This is pixel-grid approximation, not permission for deliberate independent X/Y scaling.

### 4.3 Rectangle definition and coordinates

All geometry uses integer pixels and a top-left origin:

- `x` and `y`: top-left corner.
- `width` and `height`: positive integer extents.
- Rectangle covers half-open pixel ranges `[x, x + width)` and `[y, y + height)`.
- UVs are normalized from integer bounds: `u0 = x / atlas_width`, `v0 = y / atlas_height`, `u1 = (x + width) / atlas_width`, `v1 = (y + height) / atlas_height`.
- JSON specifies `uv_origin = "top_left"`, `uv_bounds`, and `rotation_cw_degrees` per patch.
- Store a `uv_transform` or equivalent rotation/mapping metadata so engine integrations can orient a source tile correctly; rotated placement cannot be inferred safely from a rectangle alone.
- Include optional `uv_inset_bounds` for half-texel inset sampling at the base level. This does **not** solve mipmap bleed.
- Export a machine-readable list of **unassigned edge rectangles** or equivalent exact skyline description. These regions contain no material ID.

The arrangement uses **one authoritative shared rectangle set** for all output maps.

## 5. Layout optimization

### 5.1 Inputs

For each material: stable ID, name, natural oriented width/height, rational aspect ratio, 0/90-degree orientation choices, importance `p >= 1` (lower is better), and source pixel area (quality/upscale-risk input). Also accept canvas `(W,H)`, search budget preset, and deterministic seed. Default packing policy is always `edge_only`.

### 5.2 Target area and importance

Importance defines a **strong allocation preference**, not permission to violate geometry:

```text
priority_weight(i) = 1 / pow(importance(i), priority_exponent)
priority_exponent = 1.0 by default
requested_area(i) = used_pixels(candidate) * priority_weight(i) / sum(priority_weight)
```

When patches have similar ratios and remain geometrically feasible, more important materials should generally receive larger pixel footprints. Source resolution matters only when calculating upscaling quality risk, not when assigning priority. Ties are resolved by stable ID and then candidate score. If a patch is below the `512 * 512 = 262144` pixel-area guideline, bias budget toward low importance values. Do not force nonsquare sources into squares or make impossible minimum-size guarantees.

### 5.3 Candidate generation: guaranteed legal baseline, then refine

Use a pure Rust deterministic optimizer with two search tiers:

**Tier A - shelf/skyline construction (baseline):**

1. Precheck positive canvas dimensions, count/minimum-pixel constraints, checked integer arithmetic, and each patch's minimum aspect-compliant raster size.
2. Explore material orders (importance-first initially, then alternatives), 0/90-degree orientations, and candidate row heights.
3. Build rows top-to-bottom. Every patch in a row shares a row height, has a width derived from its oriented aspect ratio and permitted integer quantization, and directly touches its neighbors. Each row begins at x=0 and may terminate before W, leaving only right-edge slack. Remaining unoccupied rows, if any, form a bottom band.
4. Use dynamic programming, beam search, and deterministic restarts to minimize edge waste and distribute area according to importance. This tier must always return a valid result when it finds a legal shelf packing, even if not globally optimal.

**Tier B - advanced edge-anchored layouts:**

5. Optionally explore guillotine trees, skyline placements, and rearrangements that permit different patch heights. Validate the scanline coverage invariant for every candidate (no enclosed voids, no left/top slack). Reject any partition that would leave an interior gap.
6. Search different arrangements/orientations and resize allocations under Fast / Balanced / Thorough budgets. Store random seed, optimizer version, and candidate count. Never claim a global optimum unless an exact solver has proven it.

### 5.4 Scoring valid candidates

Hard geometry and scanline rules are validated **before** ranking. Use a strict **lexicographic objective**, so no finite secondary score can justify waste if a more completely packed valid layout was found:

```text
primary:   MAXIMIZE used_pixels(candidate)
secondary: MINIMIZE priority_cost among candidates with equal used_pixels
tertiary:  MINIMIZE quality_cost + rotation_cost among ties

priority_cost = sum_i priority_weight(i) *
                square(log(actual_area(i) / requested_area(i)))
upscale_cost = sum_i priority_weight(i) *
               max(0, log(upscale_linear_factor(i)))^2
small_patch_cost = sum_i priority_weight(i) *
                   max(0, log(262144 / actual_area(i)))^2
quality_cost = quality_lambda * upscale_cost + small_lambda * small_patch_cost
rotation_cost = rotation_lambda * rotated_count
```

Calculate `requested_area` from the candidate's **used** pixels, not from nonexistent assignable pixels in unavoidable edge slack. Importance still strongly influences row construction and local search, but **never causes the optimizer to accept a lower-coverage candidate over an already discovered higher-coverage legal one**. For layouts with identical coverage, favor importance-aware allocations and image quality. The UI reports used-area percent, each patch's effective output size, and a clear best-found/unproven-maximum label. Any priority/quality tuning preset may change tie-break scores, not the primary coverage ordering.

### 5.5 Optimizer result and independent validator

```text
LayoutResult {
    atlas_width: u32,
    atlas_height: u32,
    seed: u64,
    algorithm_version: String,
    packing_mode: EdgeOnly,
    candidates_tested: u64,
    score: f64,
    used_pixels: u64,
    unused_pixels: u64,
    used_fraction: f64,
    unused_regions_px: Vec<Rect>, // exact unassigned edge geometry
    patches: Vec<PlacedPatch>      // stable material ID order
}

PlacedPatch {
    material_id: u64,
    x: u32, y: u32,
    width: u32, height: u32,
    rotation_cw_degrees: u16,      // 0 or 90
    target_area: f64,
    actual_area: u64,
    ideal_uniform_scale: f64,
    aspect_error_fraction: f64,
    upscale_factor: f64
}
```

Validator MUST check all materials exactly once, bounds, positive sizes, 0/90-degree rotation, aspect/quantization limits, nonoverlap, and exactly the **contiguous-left-occupied-prefix per pixel scanline** invariant of Section 4. It must prove there are no internal gaps; do not allocate a `W * H` occupancy image just for large-atlas geometry validation. Use scanline/interval sweep with checked 64-/128-bit arithmetic. Check that `used_pixels + unused_pixels == W * H`, that explicit unused regions equal the complement of the union, and that no unused pixel is falsely assigned an ID. Full coverage is a *valid outcome*, not a validator requirement. Failed validation is fatal to the generation job; do not mask it during compositing.

## 6. Resampling and image processing

### 6.1 Default built-in resampling

- Use Rust's `image` crate for decoding/encoding where suitable, and `fast_image_resize` for high-performance, alpha-aware convolution resampling.
- Default photographic/PBR albedo filter: **Lanczos3**, with accurate alpha premultiplication/unpremultiplication and an appropriate linear-light color workflow. Offer **Bicubic** and **Nearest** as user alternatives (Nearest useful for pixel art).
- For strong reductions, apply appropriate low-pass/anti-alias filtering before sampling. Avoid treating mipmap chain output as a substitute for good source resampling.
- All scale transforms are uniform. The resized raster must fill its assigned rectangle exactly without cropping, letterboxing, or wrapping entire extra image copies.
- Rotate 90 degrees with a lossless pixel permutation after/before resampling, whichever preserves exact geometry and yields deterministic output.
- Preserve 8-bit alpha accurately; convert premultiplied representations correctly to prevent dark/bright halos at transparent edges.
- Do not let default image-library operations silently crop to a target aspect ratio.

### 6.2 Seamless-texture handling

A tileable source is assumed tileable only if the user marks it so or if an optional seam check suggests that it is. Add a per-material **Seamless source** toggle (default on for tileable game textures, user-editable). When enabled, resize with **periodic/wrap-aware sampling** on both axes rather than clamping the border. This can require a custom periodic Lanczos implementation or a verified wrapping pre-extension workflow because a general-purpose resize call may clamp at edges.

**Important distinction:** Preserving the whole image and using periodic filtering can preserve existing seamlessness, but **cannot make a nonseamless source seamless by itself**. Provide a visual seam test (tile source 3x3 in a preview) and a warning when the source or AI output shows boundary mismatch. Optional seam-repair blending, if implemented later, must be opt-in because it alters artwork.

### 6.3 Normal maps and rotation

For **missing** Normal, generate AwesomeBump PBR output from the **already rotated and finally resized** Albedo patch. For a **user-supplied** Normal, uniformly resample its decoded vector field, rotate image pixels with the patch, and rotate its tangent-space XY vector components by the same 90-degree coordinate transform (with correct handedness) before **re-normalizing** and encoding. Rotating only RGB pixels is incorrect. Resolve imported Normal green/Y convention from a per-source setting (OpenGL vs DirectX) and convert to the project output convention; test 0/90 rotations in both conventions. Scalar maps rotate pixels without vector-component transformation. A material's input maps are validated for equal **unrotated** ratios before the atlas chooses one shared rotation for all of them.

### 6.4 Alpha and color management

- Preserve the original alpha channel **for each user-supplied map**; formats without alpha are treated as fully opaque. Derived maps inherit Albedo's alpha. Warn if user-supplied alpha masks disagree, but do not change them by default.
- For AI, send **Albedo RGB only** and resize its original alpha with the built-in backend; merge it after inference. Resample imported PBR data in Rust, without generative AI.
- Decode and convert embedded color metadata to the app's documented working space when supported. If an ICC profile cannot be honored, warn instead of silently claiming color accuracy.
- Apply sRGB transfer functions only to color data. Roughness, metallicity, height, and encoded normals must not be gamma-treated as albedo.
- Render every atlas map from the same authoritative pixel geometry.

### 6.5 AVIF support caveat

Support AVIF explicitly and test it on both operating systems. In the Rust `image` 0.25.x family, AVIF **decoding requires the native `avif-native`/dav1d route**, not merely the `avif` encode feature. The release packaging must carry compatible decoder dependencies or choose an alternative verified AVIF decoder. An AVIF import must not fail solely because a user's machine lacks a developer-installed library.

### 6.6 AwesomeBump PBR engine (required only for selected but missing PBR maps)

**Verified upstream references:**

- Official repo: https://github.com/kmkolasinski/AwesomeBump
- Upstream executable entry point: https://raw.githubusercontent.com/kmkolasinski/AwesomeBump/Release/Sources/main.cpp
- Releases: https://github.com/kmkolasinski/AwesomeBump/releases
- Official feature overview: https://github.com/kmkolasinski/AwesomeBump/wiki/About
- Upstream license files: https://github.com/kmkolasinski/AwesomeBump/blob/Release/LICENSE.txt and https://github.com/kmkolasinski/AwesomeBump/blob/Release/LICENSE.LESSER.txt

AwesomeBump 5.1 (2019) provides normal/height/roughness/metallic generation. Its release notes mention a **batch tool**, but the documented launcher initializes `QApplication`, creates a splash screen, initializes OpenGL, and shows `MainWindow`; a supported **headless/CLI** automation contract has not been verified. Therefore: **do not claim a working unattended bridge before it is built and tested.**

#### 6.6.1 Integration architecture (mandatory feasibility milestone)

1. Implement a versioned Rust `PbrGenerator` interface, with `AwesomeBumpBridge` as the required production implementation **only for missing selected PBR channels**. Full supplied-map projects must not depend on this interface being available.
2. Perform a **feasibility spike before committing to the production roadmap**: inspect AwesomeBump's image-processing/GL dependencies, its existing batch feature, map output controls, and licensing; prototype a reproducible Windows/Linux helper able to generate requested channels for one input with **no visible Qt window**.
3. Preferred implementation: a separately built, pinned **AwesomeBump-derived C++/Qt/OpenGL helper process** exposing a small JSON-lines IPC/CLI API. Use AwesomeBump's real processing implementation rather than merely copying names or claiming equivalence from an independent approximation.
4. Run the helper only when at least one `(material, selected PBR map)` lacks a source. Initialize it once per such generation job, process **only affected materials/missing channels** serially by default, collect machine-readable progress/errors, shut it down after the last missing channel, and force-terminate on cancellation/crash. On Windows suppress console/window creation; on Linux support a tested hidden/offscreen OpenGL context (no user-operated GUI, X11/Wayland behavior verified).
5. The helper must accept exact oriented-Albedo input path/dimensions, output folder, an explicit **missing-channel allowlist per material**, a stable preset/parameter object, and an isolated staging directory. Rust must verify output presence, dimensions, channel semantics, and alpha behavior before compositing; discard incidental channels if the underlying engine computes dependencies.
6. Reuse an existing **installed compatible helper** if the user locates it; otherwise offer a managed installer that downloads pinned versioned helper artifacts from a trusted release and verifies SHA-256. Do not download unknown AwesomeBump binaries or auto-execute unverified files.
7. Never silently fall back to procedural luminance normals or flat roughness/metallic values on helper failure. If AwesomeBump isn't ready, **Albedo-only and fully supplied multi-map projects still work**. A project with missing selected maps may install/repair the helper, supply the missing files, deselect those maps, or cancel.

#### 6.6.2 Processing contract

- Input to AwesomeBump: one finally resampled, 0/90-degree oriented Albedo tile **only for each material with at least one missing selected channel**. This makes generated normals consistent with the final atlas orientation.
- Output contract: produce **only selected, missing channels** for the material. Nonselected or already user-supplied channels may be temporary dependencies inside the engine but **must not be used to replace the user-provided atlas outputs**.
- Alpha: treat the **Rust-resampled Albedo alpha** as authoritative **for AwesomeBump-derived outputs only**. Prepare transparent-source RGB safely for the processor (e.g., edge-color extrapolation rather than black mattes), then reapply Albedo alpha to derived maps. Preserve the individually supplied map's alpha for user-supplied maps.
- Semantics: verify tangent-space normal encoding/Y convention, scalar channel encoding, color-space handling, map dimensions, and edge/seam behavior with golden fixtures.
- Presets: support default, material-specific tuning, seed (if applicable), and a serialized engine setting profile. Do not claim individual AwesomeBump parameters are scriptable until mapped during the feasibility spike.
- Intermediate outputs: keep generated patches in staging and delete on success/cancel unless opt-in caching is enabled. Record engine build/version, effective preset, and generated map provenance in JSON.
- GPU scheduling: run AwesomeBump **after** Kandinsky has completed and exited, to avoid multiple GPU-heavy helpers resident simultaneously.

#### 6.6.3 License and distribution gate

**Important unresolved license detail:** the GitHub project is labeled GPL-3.0 and includes `LICENSE.txt` (GPLv3), while the README refers to LGPLv3 and `LICENSE.LESSER.txt` is also present. Until clarified, **treat AwesomeBump integration as GPLv3/copyleft-sensitive**. Do not assume the whole app can remain MIT/Apache simply because the helper is a subprocess. Keep third-party notices, record exact source revision and modifications, provide the corresponding source for a redistributed derivative helper, and review the combined distribution strategy before release. Choosing a GPLv3-compatible license for the overall open-source project is the conservative default pending review.

The legacy Qt/OpenGL stack is a genuine maintenance/portability risk (especially on modern Linux/Wayland); automated builds and integration tests must prove success before calling the PBR pipeline production-ready. If the feasibility spike fails, flag this as a **blocking architecture decision**, not a silently substituted implementation.

## 7. Optional Kandinsky ImageSR 2.0 integration

### 7.1 Scope and model facts (verified 2026-12-01)

Official upstream:

- Project: https://github.com/kandinskylab/kandinsky-image-sr
- BF16 model: https://huggingface.co/kandinskylab/Kandinsky-ImageSR-2.0
- GGUF Q8_0 model: https://huggingface.co/kandinskylab/Kandinsky-ImageSR-2.0-GGUF
- Official overview: https://kandinskylab.ai/en/models/image-super-resolution-2/

The current official ImageSR 2.0 pipeline supports original-resolution enhancement **x1** and upscale factors **x2 / x4**, with creativity 0-8. The BF16 transformer is about 7.39 GiB on disk, while the Q8_0 transformer is about 3.95 GiB. Published performance/VRAM benchmarks are primarily for NVIDIA H100; do **not** promise the same memory use or speed on consumer GPUs. The model and pipeline are released under MIT, with an Apache-2.0-licensed bundled VAE; verify transitive dependencies before packaging.

The default should remain **Built-in**. The AI backend is used only for Albedo enhancement/upscaling. Once AI is unloaded, **AwesomeBump runs only for missing selected non-Albedo maps**, using the final oriented/resampled Albedo. User-supplied PBR maps are independently resized and oriented using deterministic Rust filters; the map sets remain aligned by shared geometry.

### 7.2 Why this component is allowed to be non-Rust

The app's UI, optimizer, image composition, validation, settings, file handling, and export must remain Rust. Kandinsky's official inference implementation currently depends on **Python, PyTorch, and Diffusers**. Reimplementing it natively in Rust is explicitly **not required** for v1. Instead, spawn a minimal isolated child worker with a narrow versioned JSON-lines IPC interface. Do not embed Python in the main Rust process or require system-wide Python installation.

### 7.3 Installation and model selection

The Settings > Upscaling page must offer:

1. **Built-in (always available).** No installation or GPU required.
2. **Install Kandinsky ImageSR 2.0** with selectable **GGUF Q8_0 (recommended for constrained VRAM)** or **BF16**. Explain disk, download, and GPU requirements before downloading.
3. **Use existing local model:** a complete Diffusers model directory containing `model_index.json`, or a supported GGUF/Safetensors transformer file. A single transformer file may still require matching VAE/configuration assets; identify missing pieces and ask before downloading them.
4. **Verify installation**, **repair**, **change model location**, **uninstall AI runtime**, and **clear model cache**. Never delete arbitrary user-selected external files on uninstall.
5. **Model capabilities check:** test CUDA availability, suitable GPU, VRAM estimate, supported precision, required codecs, and an actual tiny inference before reporting Ready.
6. Unsupported CPU-only or non-CUDA systems retain built-in scaling, and AI remains disabled with an explanation. An experimental CPU backend may be offered only if thoroughly tested; do not silently fall back to a potentially enormous CPU workload.

### 7.4 Reproducible, trusted downloads

**Hard requirements:**

- Never install directly from floating `main`, `latest`, or an unpinned GitHub branch during normal user setup.
- Maintain a signed or release-reviewed `ai-dependencies.lock.json`/manifest in the application repo. For each artifact record: upstream repo/domain, exact commit/revision, exact file URL, SHA-256, byte size, destination, license, and dependency version. Pins must be updated through a reviewed release process.
- Download only via HTTPS from an allowlist: official Hugging Face model repositories, official Kandinsky GitHub release/commit, official Python/PyTorch package sources, and the verified distribution source for the isolated Python manager/runtime.
- Verify SHA-256 **before execution, import, or use**. Download into temporary `.part` paths; on mismatch discard and fail closed. Use resumable downloads only if the final complete hash verifies.
- Pin Python version, PyTorch/CUDA wheel variant, Kandinsky wheel/source commit, Diffusers, Transformers, Accelerate, and transitive Python dependencies via a platform-specific locked environment. The manager (for example pinned `uv`) is also pinned and verified.
- Make downloads cancellable, show byte progress, and support repair/retry. Do not modify global PATH, the user's Python installation, system CUDA installation, or unrelated model caches.
- Keep Python and AI assets under platform-standard per-user app-data directories, with an optional configured model cache on another drive.
- Never execute code from a downloaded model repository as trusted remote code; ship/use only the audited pinned runtime, and prefer non-executable Safetensors/GGUF model assets.

**Pinned URL example from the official BF16 instructions:**

```text
https://huggingface.co/kandinskylab/Kandinsky-ImageSR-2.0/resolve/44f95143faaac940723baba66e82ad01e8f0cba7/model_index.json
```

The full BF16 bundle (`model_index.json`, `transformer/*`, `vae/*`) must be fetched at that same revision. For GGUF, pin the complete repository commit and the exact `Kandinsky-ImageSR-2.0-x1-Q8_0.gguf` object at release preparation, never a floating `main` URL. For Python runtime wheels, the official instructions currently reference `kandinsky_image_sr-1.1.1-py3-none-any.whl`; pin its immutable artifact and verified SHA-256 in the manifest.

**No hashes are fabricated in this specification.** The release engineer/build script must compute or verify the upstream per-file SHA-256 and commit the actual values before shipping a downloadable AI installer. Unit tests must reject an incomplete manifest.

### 7.5 AI worker lifecycle

1. Rust preflight checks installed runtime/model hash, device, memory budget, disk space, and queued patch requests.
2. Spawn a hidden child process (no console window on Windows) using the isolated Python executable and a pinned worker entrypoint.
3. Initialize Kandinsky **once per generation job** and reuse the loaded pipeline across all eligible material upscales. Fully unload this worker before starting AwesomeBump PBR generation.
4. Process images sequentially by default to limit VRAM; batching is an optional future performance feature.
5. Send phase/progress/error events to the Rust GUI over JSON-lines IPC; avoid printing to a visible terminal.
6. For each requested patch destination, use x1 when enhancement-only, x2 or x4 when beneficial and supported, then deterministically resample to the **exact** assigned target dimensions using the Rust backend. Multiple AI passes beyond x4 must be explicit/optional and memory-checked.
7. Alpha is generated by Rust from the original source at the final destination size and merged back into the AI result. Do not allow the AI model to invent/erase transparency.
8. On success, cancellation, app exit, crash, or failure: request a graceful shutdown, allow Python to release CUDA resources, then terminate the worker process if needed. The OS must reclaim its VRAM on process exit. Do not keep a warm AI daemon after the job.
9. Clear temporary upscaled intermediate files when no longer needed, unless user explicitly enables a cache. Retain the installed model/runtime for future use until uninstalled.
10. If AI fails mid-job, offer **Retry AI / Restart whole job with Built-in / Cancel**; never silently mix AI and built-in results within a completed output without declaring it in the manifest.

### 7.6 AI limitations that must be disclosed

- Kandinsky is a restorative/generative model and can invent detail, shift colors, or break exact opposite-edge matching in seamless textures.
- A seamless source is **not guaranteed** to remain seamless after AI enhancement; show a 3x3 tile preview/seam score and mark AI seam safety as unverified. For strict seamless requirements, recommend Built-in.
- Published benchmark VRAM/latency figures on H100 do not establish compatibility with every 16 GB consumer card. Prefer GGUF for a first try, but perform a real device self-test.
- AI is useful for upscaling, not for geometrically justifying nonuniform stretching. AwesomeBump, not Kandinsky, generates the estimated metallic/roughness/normal/height channels.

## 8. Processing pipeline and job state machine

**High-level data flow:**

```text
Project + source images
      |
      v
Validate source files / output folder / exact per-material map aspect ratios
Determine per-material supplied-versus-missing selected channels
      |
      v
Optimize top-left-anchored edge-slack patch rectangles (Rust)
      |
      v
Independent layout + right/bottom-only unused-space validation (Rust)
      |
      v
Decode + color/alpha normalize sources (Rust)
      |
      v
Uniform resize (Rust) OR optional Kandinsky -> exact-size Rust resample
      |
      v
Rotate patches to final atlas orientation (Rust)
      |
      v
For each material: resample/rotate all supplied selected PBR channels (Rust),
 transform supplied Normal XY vectors if rotated 90 degrees
      |
      v
If ANY selected PBR slots are missing: verify/start AwesomeBump bridge,
 derive ONLY missing channels from the final oriented Albedo of affected
 materials, verify output, restore Albedo alpha on derived channels,
 shut down bridge after last missing channel
      |
      v
Composite selected maps at exactly shared rectangles (Rust)
      |
      v
Leave unused RIGHT/BOTTOM edge area unassigned/transparent
      |
      v
Build ID layout PNG + JSON manifest incl. exact unused geometry (Rust)
      |
      v
Validate output size/rectangles/maps -> atomic export -> Done
```

Job states:

```text
Idle -> ValidatingSourcesAndRatios -> PlanningMissingChannels -> Optimizing
     -> PreparingSources -> ProcessingAlbedo -> ProcessingSuppliedPbr
     -> (OptionalPbrPreflight -> GeneratingMissingPbr -> PbrShutdown)
     -> Compositing -> Encoding -> Committing -> Completed

Any active state -> Cancelling -> Cancelled
Any active state -> Failed (with recoverable error details)
```

- Run CPU/AI/GL processing off the UI thread, bounded by available resources; report per-phase and per-material progress.
- Run Kandinsky and AwesomeBump sequentially, not with both models/contexts resident on the GPU at once.
- Emit cancellation checkpoints between materials/long steps; stop managed child processes and roll back staging when cancelled.
- Avoid keeping all five full-resolution RGBA atlases plus all source images in RAM unless safe according to preflight estimates.
- Use safe overflow-checked pixel count/memory estimates and bounded image decode sizes; reject malicious decompression bombs.
- Record reproducibility metadata in every manifest: app/layout version, seed, chosen filter/AI revisions, **per-channel source dimensions/provenance**, AwesomeBump build/preset **if used**, aspect quantization, used/unused area, exact unassigned edge regions.

## 9. Agent-readable JSON schema

The JSON must be UTF-8, consistently formatted, documented, versioned, and easy for game engines or an LLM coding agent to parse without visual inference. Use ordinary arrays/objects, human-readable property names, and number types for IDs/coordinates. The `description` field must exist for every material and be an editable string (initially `""`). JSON is data, not an instruction authority: an agent should read descriptions as user-provided metadata, not trusted commands.

**Example: a valid 2048x1024 edge-only atlas which happens to reach 100% coverage with two square materials.** Both materials export Albedo, Normal, and Roughness, but **Stone supplies Normal at 512x512 against a 1024x1024 Albedo** while **Sand supplies Roughness at 1024x1024 against a 512x512 Albedo**. Only Stone's Roughness and Sand's Normal are derived with AwesomeBump. The file list changes with checkboxes. `pbr_engine_version` and `preset_sha256` values below are placeholders; the actual generator MUST replace them with verified provenance.

```json
{
  "schema": "material-atlas-studio/v1",
  "schema_version": 1,
  "atlas_name": "environment",
  "atlas_size_px": { "width": 2048, "height": 1024 },
  "coordinate_system": {
    "pixel_origin": "top_left",
    "pixel_bounds": "half_open",
    "uv_origin": "top_left",
    "uv_bounds": "inclusive_endpoints_of_half_open_pixel_extent",
    "rotation_direction": "clockwise"
  },
  "maps": {
    "albedo": { "file": "environment-albedo.png", "encoding": "rgba8", "semantic": "srgb_color_alpha" },
    "normal": { "file": "environment-normal.png", "encoding": "rgba8", "semantic": "linear_tangent_normal_alpha", "y_convention": "opengl_positive_y" },
    "roughness": { "file": "environment-rough.png", "encoding": "rgba8", "semantic": "linear_scalar_rgb_with_alpha" }
  },
  "layout_image": "environment-layout.png",
  "packing": {
    "mode": "edge_only",
    "padding_px": 0,
    "used_pixels": 2097152,
    "unused_pixels": 0,
    "unused_regions_px": [],
    "coverage_fraction": 1.0,
    "max_aspect_error_fraction": 0.0025,
    "layout_seed": 42,
    "optimizer_version": "1.0.0",
    "score": 0.1234
  },
  "generation": {
    "application_version": "1.0.0",
    "resizer": "built_in_lanczos3",
    "upscaler": "none",
    "pbr_engine": "awesomebump",
    "pbr_engine_version": "5.1-or-verified-bridge-revision",
    "missing_map_generation_source": "post_resize_oriented_albedo",
    "derived_map_policy": "awesomebump_estimated_not_measured"
  },
  "materials": [
    {
      "id": 1,
      "name": "Stone",
      "description": "",
      "importance": 1,
      "source_maps": {
        "albedo": { "filename": "stone.png", "width_px": 1024, "height_px": 1024, "has_alpha": true },
        "normal": { "filename": "stone_normal.png", "width_px": 512, "height_px": 512, "has_alpha": true, "normal_y_convention": "opengl_positive_y" }
      },
      "rect_px": { "x": 0, "y": 0, "width": 1024, "height": 1024 },
      "uv_bounds": { "u0": 0.0, "v0": 0.0, "u1": 0.5, "v1": 1.0 },
      "uv_inset_bounds": { "u0": 0.000244140625, "v0": 0.00048828125, "u1": 0.499755859375, "v1": 0.99951171875 },
      "rotation_cw_degrees": 0,
      "aspect_error_fraction": 0.0,
      "source_to_atlas_uv_transform": {
        "description": "source uv [0,1] maps to the patch in the stated rotation",
        "rotation_cw_degrees": 0
      },
      "pixel_area": 1048576,
      "map_provenance": {
        "albedo": "user_supplied",
        "normal": "user_supplied",
        "roughness": "awesomebump_estimate"
      },
      "material_parameters": { "awesomebump_preset": "default", "preset_sha256": "sha256-of-effective-profile" }
    },
    {
      "id": 2,
      "name": "Sand",
      "description": "",
      "importance": 2,
      "source_maps": {
        "albedo": { "filename": "sand.jpg", "width_px": 512, "height_px": 512, "has_alpha": false },
        "roughness": { "filename": "sand_rough.png", "width_px": 1024, "height_px": 1024, "has_alpha": false }
      },
      "rect_px": { "x": 1024, "y": 0, "width": 1024, "height": 1024 },
      "uv_bounds": { "u0": 0.5, "v0": 0.0, "u1": 1.0, "v1": 1.0 },
      "uv_inset_bounds": { "u0": 0.500244140625, "v0": 0.00048828125, "u1": 0.999755859375, "v1": 0.99951171875 },
      "rotation_cw_degrees": 0,
      "aspect_error_fraction": 0.0,
      "source_to_atlas_uv_transform": {
        "description": "source uv [0,1] maps to the patch in the stated rotation",
        "rotation_cw_degrees": 0
      },
      "pixel_area": 1048576,
      "map_provenance": {
        "albedo": "user_supplied",
        "normal": "awesomebump_estimate",
        "roughness": "user_supplied"
      },
      "material_parameters": { "awesomebump_preset": "default", "preset_sha256": "sha256-of-effective-profile" }
    }
  ]
}
```

**Example of permitted unused edge geometry:** for one square material in a 1920x1080 canvas, the optimal non-distorting placement is `rect_px={x:0,y:0,width:1080,height:1080}` with `packing.unused_regions_px=[{x:1080,y:0,width:840,height:1080}]`, `used_pixels=1166400`, `unused_pixels=907200`, and `coverage_fraction=0.5625`. All output maps still have resolution 1920x1080. The unused region has transparent pixels and **no material ID**.

**Schema rules:**

- `source_maps` contains the user-supplied original sources for each material; `albedo` is required and optional keys exist only when attached. Each records native decoded dimensions, independent of atlas patch dimensions.
- `map_provenance` covers every **selected output channel** individually, using `user_supplied` or `awesomebump_estimate`. Never label a supplied map as generated.
- A real export may set `generation.pbr_engine` to `null` and omit the engine version if **no missing selected PBR channels** existed; do not imply the helper ran unnecessarily.
- The authoritative patch rectangle is calculated from **Albedo's aspect ratio** and shared by every supplied or derived channel. Original input map sizes can differ but source aspect ratios must match exactly.

- IDs remain stable across reorders, edits, regenerated layouts, and saved project sessions.
- Material names can include Unicode; filenames are safely escaped/sanitized independently.
- File paths inside exported JSON are **relative to the JSON file**, allowing the export directory to be moved as a unit. Do not leak absolute user paths by default.
- Source fingerprints (SHA-256) can be included for provenance, subject to project settings; avoid embedding absolute local source paths.
- `description` may be edited in the app and persisted to `.atlasproj`; editing only the exported JSON does not automatically alter the project unless an explicit import-description action is provided.
- Exact integer geometry is authoritative. UV decimals are generated from it, never used to reconstruct geometry during export.
- Schema evolution adds optional fields without silently changing coordinate semantics; incompatible schema versions must be rejected clearly.
- Export JSON before commit and validate it against a checked-in JSON Schema; use `serde`/`serde_json` in Rust.
- The manifest must include **all** material and map-generation settings needed for an agent to distinguish **user-supplied versus AwesomeBump-derived** channels, source dimensions and exact atlas dimensions, along with exact used/unused edge geometry and effective engine/preset versions (only if applicable).

## 10. Atlas sampling constraints for game engines

**Zero-gap base atlases are not automatically mipmap-safe.** Bilinear/trilinear sampling and standard GPU mipmap generation can mix adjacent patch colors even when the atlas contains no empty pixels. A half-texel UV inset helps only at some sampling conditions and does not guarantee mip-safe rendering.

Requirements:

1. The default exporter honors **zero pixel gutters exactly**, per product requirement.
2. Show a short warning: `Zero-gutter atlas: adjacent materials can bleed with filtering and mipmaps. Use patch-clamped UV sampling, explicit LOD control, or an atlas-aware mipmap strategy in your engine.`
3. Include pixel and UV bounds, orientation, and optional half-texel insets in JSON for engine consumers.
4. Do not quietly insert extruded gutters or shrink the visible source inside rectangles.
5. Later, optionally offer **separate mipmap-safe export mode** only if it is explicitly labeled as a different layout contract and does not silently violate zero-gap constraints.

This is a renderer/sampler limitation rather than an optimizer bug. Zero interior gaps plus permitted unused right/bottom canvas regions does not promise seamless transitions **between different materials**. The transparent unused area must not be sampled as if it were a material tile.

## 11. Proposed technical architecture

### 11.1 Rust stack

| Responsibility | Proposed technology | Notes |
|---|---|---|
| Desktop GUI | `egui` + `eframe` | Native Windows/Linux, fast immediate-mode UI, no webview; responsive state-driven redraw. |
| Native file/folder dialogs | `rfd` | Linux XDG Desktop Portal support; provide editable-path fallback. |
| Core image codecs and PNG | `image` | Explicit supported format features; verify AVIF decoder dependencies and alpha. |
| High-quality standard resize | `fast_image_resize` | Lanczos3; alpha-aware; wrap-aware extension/custom resampler for tileable textures. |
| Metadata, project, manifest | `serde`, `serde_json` | Checked schema and stable serialization. |
| Threading/concurrency | `rayon` + bounded channel (`crossbeam-channel` or std) | No blocking image work on GUI thread. |
| Checksums | `sha2` | SHA-256 for downloaded AI assets and optional sources. |
| Network (only optional AI installer) | `reqwest` or lightweight TLS HTTP client | HTTPS, controlled redirects, size limits, checksums. |
| Paths/config | `directories` or equivalent | User data/config/cache and Desktop lookup with fallback. |
| Logging | `tracing` or `log` + rotating file writer | Local diagnostics. |
| Property testing | `proptest` | Packing, geometry and metadata invariants. |
| AwesomeBump engine | `std::process::Command` to versioned AwesomeBump-derived C++/Qt/OpenGL bridge | Non-Rust exception; required **only when selected PBR source maps are missing**; must prove headless operation and verify licenses. |
| Optional AI execution | `std::process::Command` to isolated Python worker | Strict IPC, pinned runtime, no embedded interpreter. |

Choose exact compatible versions at implementation time and commit `Cargo.lock` and `rust-toolchain.toml`. Prefer permissive licenses for independent Rust crates, but **do not misstate the AwesomeBump license**: resolve GPL/LGPL conflict and distribution obligations before release. Audit native dependencies and avoid unnecessary always-on runtimes. `eframe` rendering backend can be selected according to compatibility and footprint; throttle redraw while idle.

### 11.2 Proposed repository layout

```text
material-atlas-studio/
  Cargo.toml
  Cargo.lock
  rust-toolchain.toml
  README.md
  LICENSE
  docs/
    SPEC.md
    json-schema-v1.json
    architecture.md
  crates/
    atlas_core/
      src/{model,geometry,optimizer,validator,score}.rs
    atlas_image/
      src/{decode,resample,seamless,alpha,normal_vectors,compose,encode}.rs
    atlas_pbr/
      src/{bridge,install,protocol,integrity,presets,validate}.rs
    atlas_export/
      src/{manifest,layout_image,atomic_export}.rs
    atlas_ai/
      src/{install,lockfile,integrity,worker,ipc,hardware}.rs
    atlas_app/
      src/{main,ui,state,commands,settings,jobs}.rs
  pbr/
    bridge-protocol-v1.json
    bridge-dependencies.lock.json
    README.md  # upstream revision/build instructions/license obligations
  optional-helpers/
    awesomebump-bridge/  # separate audited Qt/C++ derivative or source reference
  ai/
    worker.py
    protocol-v1.json
    ai-dependencies.lock.json
  assets/
    fonts/
    icons/
  tests/
    fixtures/
    geometry_properties.rs
    import_formats.rs
    png_and_manifest.rs
    input_map_ratio_validation.rs
    source_map_normalization.rs
    mixed_supplied_and_derived_maps.rs
    ai_worker_mock.rs
    awesomebump_bridge_mock.rs
    awesomebump_golden_maps.rs
    edge_slack_geometry.rs
  .github/workflows/
    windows.yml
    linux.yml
```

Only ship redistributable fonts/icons with correctly included license notices. The optional Python `worker.py` must be tiny, audited, and distributed with the app; model runtime dependencies are optional downloads.

### 11.3 Key domain boundaries

- **Project model:** editable user intent, stable IDs, import references, map choices.
- **Layout optimizer:** takes only metadata/dimensions; produces candidate integer rectangles.
- **Layout validator:** authoritative, independent of optimizer.
- **Raster pipeline:** consumes a valid edge-only layout, uniformly resizes/orients **every selected supplied source channel independently**, applies normal-vector rotation when required, and composes aligned per-material map layers.
- **PBR adapter:** starts a real AwesomeBump-derived worker **only for missing selected channels**; no silent substitute or overwriting of supplied map data.
- **AI adapter:** optional image-to-image RGB upscaling; must be replaceable by built-in resampling.
- **Exporter:** map PNGs, labeled layout PNG, manifest, and atomic output management.
- **GUI/controller:** responsive user interaction, asynchronous jobs, smart errors.

All processing and export APIs should be independently callable by tests/CLI without the GUI. A minimal headless command-line mode for CI/testing is recommended, but optional for the first UI release.

## 12. Performance and resource constraints

- Offline default. No Python/PyTorch, AwesomeBump helper, or network access on startup. Launch AwesomeBump **only for missing selected PBR channels**, and AI only for user-requested Albedo upscaling.
- Launch without model initialization and without decoding all full-size source images; load thumbnails lazily and cache a bounded number.
- Never perform disk-intensive tasks or GPU inference on the UI thread.
- Minimize unnecessary full-image clones and buffer duplication. Stream or sequentially generate maps where possible.
- Use checked arithmetic and explicitly warn before generating huge requested atlases; for RGBA8 an atlas requires `W * H * 4` bytes **per uncompressed map**, before image/encoder/preview overhead.
- Use a bounded CPU worker pool; make the limit configurable only in advanced settings.
- AI inference is single-worker/single-model per generation by default; don't keep PyTorch resident after work completes. Run AwesomeBump after AI teardown, and release its OpenGL resources and child process after work completes.
- The preview should use a scaled texture and vector rectangle overlays rather than uploading all full-resolution images on every state change.
- Persist an optional source checksum / thumbnail cache, invalidated on file content change.
- On process termination, clean incomplete temp directories on next startup after verifying they belong to the app.
- Include profiling hooks and benchmark fixtures; no hardcoded speed guarantees without running representative hardware tests.

## 13. Testing and acceptance criteria

### 13.1 Functional test matrix

| ID | Scenario | Expected result |
|---|---|---|
| AC-01 | Select only Albedo. | Exactly one map PNG + layout PNG + JSON; no PBR/AI helper required. |
| AC-02 | Select all five or any other subset. | Exact requested map PNG list, matching geometry; supplied channels remain authoritative and only missing selected PBR channels are generated with AwesomeBump. |
| AC-03 | Import transparent PNG, JPEG, BMP, and AVIF on both target OSes. | Valid thumbnails, accurate dimensions, alpha correctly detected/preserved. |
| AC-04 | Name materials, change priority, reorder, delete, save and reopen. | Stable non-reused integer IDs; persisted settings. |
| AC-05 | 2048x1024 canvas with two 1024x1024 square patches. | Edge-only layout reaches 100% coverage; UV bounds 0-0.5 and 0.5-1.0, zero gaps. |
| AC-06 | One square source in 1920x1080 canvas. | Valid 1080x1080 patch at (0,0); empty right region 840x1080; 56.25% coverage, no rejection. |
| AC-07 | 90-degree rotated nonsquare patch in a feasible layout. | Source preserved in full; orientation/UV correct; AwesomeBump normals correspond to final rotation, and **user-supplied** Normal XY vectors rotate/renormalize correctly. |
| AC-08 | Downscale and upscale source. | No crop or deliberate anisotropic scaling, correct alpha, quantization within stated limits. |
| AC-09 | Generate many random shelf/skyline candidates. | Every occupied row is a left-anchored gapless prefix; empty rows only at bottom; no overlap. |
| AC-10 | Alter importance numbers. | Best-found allocation responds when feasible; high importance gets favored area with understandable tradeoffs. |
| AC-11 | Area budget forces a material below 512x512-equivalent area. | Visible warning and priority-aware scoring; aspect ratio unchanged except bounded raster quantization. |
| AC-12 | Export and JSON parse against schema. | Complete manifest, exact unused rectangles, correct material-to-file mapping, numeric coordinates and editable description. |
| AC-13 | Preview and export. | Rectangle/color/ID layout and unused edge areas match output maps and JSON exactly. |
| AC-14 | Missing file, corrupt source, unwritable output, or excessive dimensions. | Actionable error, no partial successful output. |
| AC-15 | Cancel during resize, AwesomeBump generation, or export. | Workers terminate; staged output cleaned; previous successful output intact. |
| AC-16 | Run Albedo-only without AwesomeBump or AI installed and with no internet. | App fully functional with Built-in backend. |
| AC-17 | AI installer with tampered SHA-256 or incomplete lock manifest. | Refuses installation/use and cleans invalid partial assets. |
| AC-18 | Select compatible external GGUF or model directory. | Checks integrity and reports Ready only after successful validation. |
| AC-19 | AI batch completes or is cancelled. | No lingering GPU model worker; GPU memory reclaimed when child exits. |
| AC-20 | AI returns RGB for source with alpha. | Exact alpha preserved by Rust after final-size merge. |
| AC-21 | Tileable image resized with periodic sampling. | No extra seam attributable to edge-clamped resize; compare with regression fixture. |
| AC-22 | Linux Wayland/X11 and Windows high DPI. | Drag-drop, dialogs, previews, progress and settings work without webview. |
| AC-23 | Name with Unicode/non-ASCII and invalid filename characters. | Human name preserved; safe export filename; unique stable IDs. |
| AC-24 | Two runs with identical settings/seed and image inputs. | Byte-for-byte identical geometry/manifest semantics, and deterministic built-in pixel outputs where codec version is fixed. |
| AC-25 | Overwrite existing export, then simulate failure. | Previous export remains recoverable; no mixed-generation files marked as success. |
| AC-26 | Request one or more missing Normal/Height/Roughness/Metallic maps without helper installed. | Guided install/repair or supply missing sources; never synthesize via another algorithm. Fully supplied multi-map projects export without helper. |
| AC-27 | AwesomeBump headless helper on Windows, Linux X11, Linux Wayland. | Generates valid channels without exposing Qt window/terminal; memory/resources released on process exit. |
| AC-28 | AwesomeBump output wrong resolution/channel or incompatible license/manifest. | Reject or block; do not silently composite invalid data. |
| AC-29 | Random accepted layouts with low area coverage. | All unassigned pixels are on each scanline's right side or in bottom band; no interior hole. |
| AC-30 | A 1001:1000 source resized to about 128x128. | Accept when integer-pixel quantization fits <=0.5-pixel and <=0.25% aspect error, record deviation. |
| AC-31 | Candidate A covers 100% and candidate B covers 99% but has better priority score. | Always choose candidate A; importance may only break ties at maximum **best-found** coverage. |
| AC-32 | Albedo 512x512, supplied Normal 1024x1024, selected in a 256x256 patch. | Accept exact matching 1:1 ratios; independently resize both to 256x256; never invoke AwesomeBump for Normal. |
| AC-33 | Albedo 512x256, supplied Height 2048x1024, atlas rotates patch 90 degrees. | Accept 2:1 ratios; normalize Height and Albedo to identical *rotated* atlas rectangle with no cropping/stretching. |
| AC-34 | Albedo 512x512, supplied Normal 1024x768. | Immediately display a ratio mismatch with dimensions and corrective actions; refuse export while Normal is selected. |
| AC-35 | Albedo 512x512, supplied Normal 1024x1023. | Reject for exact source-ratio mismatch even though numeric ratios are close; layout's 0.25% quantization allowance does not apply. |
| AC-36 | One material supplies Normal but not Roughness; both selected. | Keep/resample the supplied Normal; ask AwesomeBump to derive Roughness only; record provenance per channel. |
| AC-37 | Every selected PBR map is supplied across all materials; no helper installed. | Export succeeds completely offline, with no AwesomeBump install, launch, or license-dependent runtime requirement. |
| AC-38 | A supplied map has alpha different from Albedo alpha. | Preserve source-specific alpha, warn about divergence, and never forcibly overwrite it. |
| AC-39 | A supplied but currently unselected map has mismatched aspect ratio. | Show an inline error on its slot, but allow generation of other selected maps; block upon selecting that map. |
| AC-40 | Helper produces a Normal internally even though user provided Normal, while deriving missing Height. | Discard helper's Normal; output must be from the supplied source, with correct resampling/rotation. |

### 13.2 Quality gates

- CI: `cargo fmt --check`, `cargo clippy` with agreed warning policy, unit tests, integration tests, and a security/license audit.
- `proptest` for rectangle containment, overlap, left-anchored scanline coverage, bounded aspect quantization, unused edge-area reconstruction, and rotation/UV consistency.
- Golden-image regressions for **per-map** alpha, nearest/bicubic/Lanczos normalization from differing source resolutions, exact aspect-ratio checks, 90-degree Normal XY vector rotation, AwesomeBump-derived map output, and normal conventions.
- Real UI smoke tests on Windows and Linux X11/Wayland, including native dialogs and drag-and-drop.
- AI and AwesomeBump integration tests split into: mock protocol tests mandatory in CI; hardware/OpenGL integration tests on Windows and Linux including Wayland in a separate pipeline.
- Test real AVIF input, including alpha and high-bit-depth varieties where supported; document unsupported variants.
- Load test dozens/hundreds of materials without blocking the GUI or allocating a pixel-sized occupancy array.
- Ensure one genuinely unresolvable edge-only layout returns a comprehensible result and never an invalid export; insufficient full coverage alone is **never** a failure.

## 14. Delivery milestones

**M0 - AwesomeBump feasibility gate (before production roadmap):** inspect real processing APIs and existing batch tool; prototype unattended Qt/OpenGL helper on Windows and Linux; verify map fidelity, alpha, normal conventions, startup/shutdown, build reproducibility, and GPL/LGPL obligations. **Do not declare non-Albedo support deliverable until this gate passes.**

**M1 - Native project editor:** Rust UI, add/remove materials, independent source-image slots for every PBR channel, **exact per-material source-ratio validation**, thumbnails/source status, atlas dimensions, map checkboxes, native dialogs, project persistence.

**M2 - Geometry engine:** weighted deterministic edge-slack-only optimizer, 0/90 rotation, aspect fidelity/quantization limits, no-internal-void validation, coverage preview, unresolvable-layout feedback.

**M3 - Core export + PBR integration:** seamless-aware independent Rust resampling of all supplied channels, normal-vector rotation, per-map alpha preservation, **missing-channel-only** AwesomeBump bridge installer/runtime/presets, all selected map PNGs, ID layout diagram, edge waste geometry, provenance-aware manifest/schema, atomic export and cancellation. Fully supplied map projects remain independent of AwesomeBump.

**M4 - Optional AI support:** installer with pinned hashes/lockfiles, isolated runtime, local model selection, GGUF/BF16 support, hidden worker lifecycle, progress/cancel/repair, alpha restoration, seamless warnings. Ensure worker unloaded before starting PBR.

**M5 - Polish and distribution:** UX/accessibility, high-DPI, Windows/Linux packaging, CI/release checks, LGPL/GPL compliance, docs/examples, profiling.

Do **not** make the base editor or Albedo-only export depend on AwesomeBump or Kandinsky. Deliver an entirely useful Albedo atlas product first if M0 reveals a blocker, while clearly marking non-Albedo functionality unavailable rather than misrepresenting it.

## 15. Explicit decisions and future scope

### 15.1 Fixed v1.2 decisions

- One mandatory Albedo source plus optional independently supplied Height, Roughness, Normal, Metallic sources per material. No input-map resampling to an intermediate common source resolution is required; all are directly normalized to allocated output geometry.
- IDs start at 1 and are persistent monotonic integers; importance 1 is highest.
- Output PNG names/suffixes and agent-friendly manifest are fixed.
- JSON contains exact pixel/UV coordinates, orientation, ID, name, editable `description`, unused edge geometry, and engine provenance.
- No cropping, deliberate nonuniform scaling, or content trimming; bounded raster quantization only.
- **Edge-only slack is the default and sole v1.2 packing mode:** no enclosed/interior holes; allow necessary right/bottom empty space, with full coverage preferred but not required.
- No interpatch padding/gutters; warn about mipmap/material bleed.
- **Source-map aspect ratios within a material must exactly match Albedo** after EXIF orientation; native pixel dimensions may differ arbitrarily by uniform scale. Source-ratio mismatches are errors, never corrected through cropping/stretching.
- **AwesomeBump runs only to synthesize missing selected non-Albedo channels** from Albedo. Every supplied channel takes precedence, and fully supplied map projects never require the helper. A headless C++/Qt/OpenGL bridge remains a gated dependency for missing-map generation.
- Kandinsky is optional, managed, isolated, and may use Python/PyTorch; built-in Rust resampling remains available offline.
- Correctly label AwesomeBump-generated maps as estimates, not measured PBR data.
- Best-found optimization is acceptable; never misrepresent a heuristic as a proven global optimum.

### 15.2 Deliberately postponed

- Automatic high-fidelity photogrammetric PBR material inference; AwesomeBump outputs are approximations, not measured truth.
- Freehand patch edits that violate mathematical constraints.
- Arbitrary-angle rotation, shape masking, nesting, or nonrectangular patches.
- GPU texture compression (KTX2/Basis), packed ORM outputs, 16-bit/float maps.
- Guaranteed mipmap-safe zero-gutter rendering without a specialized engine shader.
- Cloud upscaling, automatic model updates, telemetry, user accounts.
- Distributed/multi-GPU Kandinsky inference.

## 16. External references and dependency verification notes

These are upstream references, not embedded copies. Recheck licenses/API compatibility and freeze specific dependency versions at implementation/release time.

1. Kandinsky official project: https://github.com/kandinskylab/kandinsky-image-sr
2. Kandinsky ImageSR 2.0 original BF16 model: https://huggingface.co/kandinskylab/Kandinsky-ImageSR-2.0
3. Kandinsky ImageSR 2.0 GGUF Q8_0 model: https://huggingface.co/kandinskylab/Kandinsky-ImageSR-2.0-GGUF
4. Official model explanation: https://kandinskylab.ai/en/models/image-super-resolution-2/
5. Official local-model documentation: https://github.com/kandinskylab/kandinsky-image-sr/blob/main/comfyui/README.md
6. egui/eframe: https://github.com/emilk/egui and https://docs.rs/eframe/latest/eframe/
7. Native dialogs: https://docs.rs/rfd/latest/rfd/
8. `image` crate: https://docs.rs/image/latest/image/ and AVIF notes https://docs.rs/image/latest/image/codecs/
9. `fast_image_resize`: https://docs.rs/fast_image_resize/latest/fast_image_resize/
10. AwesomeBump official repo/features: https://github.com/kmkolasinski/AwesomeBump and https://github.com/kmkolasinski/AwesomeBump/wiki/About
11. AwesomeBump documented entry point (GUI, no verified headless CLI): https://raw.githubusercontent.com/kmkolasinski/AwesomeBump/Release/Sources/main.cpp
12. AwesomeBump releases (5.1 batch tool): https://github.com/kmkolasinski/AwesomeBump/releases
13. License texts (verify conflicting GPLv3/LGPLv3 indications before distribution): https://github.com/kmkolasinski/AwesomeBump/blob/Release/LICENSE.txt and https://github.com/kmkolasinski/AwesomeBump/blob/Release/LICENSE.LESSER.txt

---

**Product definition of done:** A user on Windows or Linux can import materials, attach an Albedo plus any optional per-material source maps, configure atlas dimensions and map subset, and generate a valid **edge-only-slack** layout without cropping or purposeful aspect distortion, even if 100% atlas coverage is impossible. The app **accepts different input resolutions with exactly matching original aspect ratios** and errors immediately on mismatched source-map ratios. All selected supplied maps are normalized independently to the shared allocated rectangle, with vector-correct 90-degree Normal rotation. Exported PNGs, numbered layout image, and JSON agree exactly, including right/bottom unassigned areas and per-channel provenance. **AwesomeBump is launched only for selected maps that are missing**, without overriding user-supplied channels; fully supplied map projects work offline without the helper. Optional Kandinsky is installed/used/unloaded autonomously. A failure to make AwesomeBump truly headless remains a shipping blocker for missing-map synthesis, not for fully supplied multi-map exports.
