# Material Atlas Studio handoff

## Task and state

Build the native Windows/Linux app described in `material_atlas_studio_spec_v1.2.md` using the supplied icons. The Rust/eframe editor and much of its export pipeline exist, but the spec's product definition of done is **not met**. The user asked to stop feature work and leave this handoff. No work is running. A checkpoint commit contains the app and this handoff; `.research/` and `target/` are ignored.

## Implemented

- Rust editor: material import and optional PBR slots, project save/reopen and undo/redo, aspect-ratio validation, edge-only layout search and preview, background generation/cancel, PNG atlases and layout plus schema-checked JSON, atomic export replacement, AVIF import and source fingerprints.
- AwesomeBump bridge: patched headless worker source and Windows/Linux build scripts under `pbr/`; generation requests only missing selected PBR channels. A locally built Windows helper is at `.research/helper-build/awesomebump/awesomebump.exe`.
- Optional Kandinsky bridge: isolated Python worker, CUDA self-test at worker start, sequential Albedo processing, alpha restoration, model size/hash checks, and settings UI. `ai/dependencies.lock.json` pins GGUF/BF16 models, Windows/Linux uv and CPython archives, and the bundled Kandinsky source/wheel. Settings can download/verify models and install an isolated runtime. The Rust installer streams to `.part`, verifies hashes, and uses `uv sync --frozen --no-build` with a private cache. The pinned Windows uv and Python archives were downloaded, hash checked, extracted, and launched in a test.

## Verification and limits

- `cargo fmt --all -- --check` and `.research/cargo-with-msvc.ps1 clippy-strict` passed on the current source.
- Latest full serial Windows suite: **43 passed, 1 failed**. `export::tests::ai_albedo_is_used_for_missing_pbr_after_worker_shutdown` intermittently crashes the real AwesomeBump helper with exit `0xc0000005` (`src/export.rs:1512`). This happened even with `RUST_TEST_THREADS=1`; earlier serial runs passed. Diagnose the helper crash before treating PBR integration as stable.
- The verified archive extraction test passed on its focused rerun. A `uv sync` into `.research/runtime-assets/venv` was started but stopped before completion; `torch` and Kandinsky are absent. No CUDA GPU is available here, so real AI inference is unverified. Hugging Face model downloads also have not been tested end to end.
- The latest `target/release/material-atlas-studio.exe` predates the newest managed runtime/wheel changes. Rebuild before distributing. Linux compilation/runtime and release packaging remain unverified.

## Next actions

1. Reproduce and fix the intermittent AwesomeBump access violation, then rerun the serial integration suite with `ATLAS_PBR_HELPER` set.
2. Finish/verify managed AI setup: full `uv sync`, package imports, device readiness UI, runtime uninstall and cache clearing, model download on a reachable network, and GPU inference. Check Linux extraction and runtime paths.
3. Complete spec acceptance/release work, including managed PBR helper distribution, Linux/Windows packaging, and license notices. Keep future changes in focused commits.

Windows gate: set `RUST_TEST_THREADS=1`, `ATLAS_AI_FAKE_PYTHON` to `.research/ai-fake/venv/Scripts/python.exe`, `ATLAS_PBR_HELPER` to the helper above, and optionally `ATLAS_AI_TEST_RUNTIME_ARCHIVES` to `.research/runtime-assets`; then run `.research/cargo-with-msvc.ps1 test --locked --offline`. Use the same wrapper for `clippy-strict` and `build --release --locked --offline` because it supplies the local MSVC/SDK/NASM environment.
