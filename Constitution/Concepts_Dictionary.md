# PatchStitch — Concepts Dictionary

Use these terms in new code, UI, tests and documentation. Legacy identifiers need not be renamed merely to match the vocabulary; map them explicitly during migration.

| Term | Definition |
| --- | --- |
| PatchStitch | Current product name. Formerly AtlasChonker; supplied legacy docs use Material Atlas Studio. |
| Patch | One material entry, with a stable ID, required Albedo, optional PBR channels, priority and source metadata. Legacy code may call it a material. |
| Source map | An original user-supplied image. Never modified or deleted by the app. |
| Albedo | Required base-color image; may contain alpha. |
| PBR maps | Roughness, Height, Normal and Metallic. Each is a separate optional source slot; derived versions are estimates. |
| Priority | Integer 0–255, default 1; smaller is more important. Not a z-order or array index. |
| Atlas | One output image containing transformed patches for a single channel. All selected atlases share the same dimensions and geometry. |
| Atlas dimension limit | User-specified upper bound on width and height in pixels. No layout or output may exceed it. |
| Placement | Position, dimensions, rotation and mode of one patch on the atlas, or its presence on the Workbench. |
| Footprint | Geometric region occupied by the entire transformed patch, independent of its pixel alpha. |
| Grid mode | Standard snapped placement with quarter-turn rotation and valid grid geometry. The exact grid rule must be reconciled with the legacy edge-only solver; see spec decision D1. |
| Arbitrary mode | Per-patch opt-out from grid snapping and quarter-turn restrictions; permits free position and rotation, not automatic permission for clipping or destructive overlap. |
| Workbench | Temporary off-atlas storage for existing patches during manual layout editing; not a new patch collection or second project. |
| Draft layout | Solver result plus current user edits, possibly invalid; always recoverable after restart. |
| Confirmed layout | Validated immutable geometry revision approved by the user for downstream baking/output. Subsequent geometry edits invalidate confirmation. |
| INPUT | Import and configure patches, source maps, priorities, and atlas constraints. |
| LAYOUT | Compute a draft using deterministic Rust code, preview Albedo, manually edit, validate and confirm. |
| BAKING | Generate missing required PBR source maps using a supported external provider. Does not assemble the atlas. Skip when no selected maps are missing. |
| OUTPUT | Select desired atlases, sampling, destination and generate the final set using ImageMagick; may show the result. Legacy export/generation code belongs here. |
| Sampling | Pixel resampling method for scaling and rotation. Point (nearest neighbor) is the default. Distinct from geometric layout optimization. |
| Baked map | Derived per-patch PBR image plus provenance, source fingerprint and provider/parameter identity. Never overwrites supplied maps. Resolution decision D2 applies. |
| Bake cache | Owned disposable storage for derived maps, located under a user-selected or default directory; not the output folder. Cleared on explicit New Project only within owned scope. |
| Active state | The one durable, continuously autosaved workspace: inputs, layout, options, current stage and recoverable job metadata. No simultaneous project model. |
| New Project | Explicit reset of the single active workspace; not a separate saved project. Resets derived cache safely, not input files, installed tools or final output. |
| State revision | Monotonic identifier of a committed edit; used to distinguish persisted and pending changes and stale jobs. |
| Fixture | Disposable test input, profile, fake worker or expected output with known properties. |
| Prep | Explicit test-only fixture setup; cannot count as proof of a real UI interaction. |
| Owned session | Test application process and child workers launched and tracked by the harness, isolated from the real user's state and files. |
