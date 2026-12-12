# Material Atlas Studio

A native Rust desktop editor for building edge-only texture atlases from material maps. The app uses the AtlasChonker icon artwork in the window and embeds the supplied ICO in Windows executables built with the Windows SDK resource compiler. It supports Albedo plus independently supplied or derived Height, Roughness, Normal, and Metallic maps.

## Run

```powershell
cargo run --release
```

Builds require Rust 1.98 (pinned in `rust-toolchain.toml`) and NASM on `PATH` for the bundled AVIF decoder's x86 assembly. Windows builds also require Visual Studio C++ tools and Windows SDK headers, import libraries, and resource compiler; build from a Visual Studio Developer PowerShell or Command Prompt. The app launches without a console window and embeds the supplied icon. On Linux, use the same Cargo command in a shell. The app opens an empty project. Add Albedo images by file picker or drag and drop, attach any additional selected maps in the Inspector, set atlas dimensions and output folder, then choose **Optimize layout** and **Generate atlas**. Projects can be saved as `.atlasproj` JSON files and reopened. Saved IDs, counters, source dimensions, and last successful layout metrics are checked before layout work; moved source files can still be relinked in the Inspector. Reopened projects show the previous layout's coverage, seed, score, and search count until optimized again. Project and user settings saves stage and sync new bytes before replacing the old file. New projects remember the last valid output folder through the platform user config directory. Undo/Redo buttons and Ctrl+Z/Ctrl+Y/Ctrl+Shift+Z reverse project edits; generated output folders are not part of that history.

Each generation creates a named folder in the output directory. If that folder exists, choose Overwrite, Create numbered folder, or Cancel; replacement first moves the previous folder to a recoverable backup and restores it if the new folder cannot be committed. Before composing maps, it checks that the destination accepts a staged folder and file write. A successful export contains selected 8-bit RGBA PNG maps, a numbered layout PNG, and an agent-readable JSON manifest. The written manifest is validated against the checked-in JSON Schema before the folder is committed. Unassigned right and bottom edge pixels remain transparent. Supplied maps with different resolutions are accepted when their original aspect ratios match exactly. Each supplied map keeps its own alpha; if its final resized alpha differs from Albedo, the app warns and records the warning in the manifest. The live layout and manifest flag patches below a 512×512-equivalent area and supplied maps that need upscaling. Zero-gutter layouts can bleed across materials under filtering or mipmaps; the app and manifest warn about this sampling constraint. The preview selector shows the current ID layout or any map from the last successful export; map images load in the background and are labeled when the project has changed since that export. Use Fit or 1:1, the mouse wheel to zoom around the pointer, and drag to pan; hovering over a patch shows its bounds, UVs, importance, scale, and rotation. The controls show an approximate Rust image RAM estimate after layout optimization, a conservative output and staging disk allowance (including AI intermediate images when selected), and the uncompressed size of one atlas map. Python process RAM and GPU memory depend on the selected model. Large atlas buffers use checked, fallible allocation.

## Missing PBR maps

When a selected non-Albedo map has no source, choose a locally built AwesomeBump helper in the project controls. The Inspector shows relief and detail controls only for missing selected maps. The app starts the worker without an external window, sends only missing selected channels and that material's preset, and labels the outputs as estimates with effective parameters in the manifest. Each supplied map takes precedence. Derived maps inherit Albedo alpha; supplied maps retain their own alpha. A successful derived export records the AwesomeBump engine version in the editable project for the next save. Fully supplied projects never launch or require AwesomeBump. The helper is built separately from pinned upstream source; see [pbr/README.md](pbr/README.md). Kandinsky ImageSR 2.0 can be selected in Upscaling settings with an existing isolated Python 3.12 runtime and complete local BF16 or GGUF model bundle. The app starts one hidden worker for eligible Albedo patches, restores original alpha in Rust, and unloads the worker before AwesomeBump. A tiny CUDA inference must pass before use. Rust checks that the local bundle has matching ImageSR configuration files, a VAE, and BF16 or GGUF transformer weights with a valid container header before launching Python. The app also verifies the pinned model bundle file sizes and SHA-256 values before use. Settings can download or repair the pinned GGUF Q8_0 and BF16 model bundles into the user's app-data folder, or verify a selected local bundle. Downloads are cancellable, stream into `.part` files, and must match pinned sizes and SHA-256 values before use. Settings can install or repair an isolated pinned Python runtime with verified uv and CPython archives, a bundled hash-checked Kandinsky wheel, and locked CUDA/PyTorch wheels. Runtime uninstall and cache clearing are still in development, and full package installation or CUDA inference has not been verified on this machine. Built-in Lanczos3, Bicubic, and Nearest remain available offline.

The current image build decodes PNG, JPEG, BMP, WebP, TIFF, and still AVIF without a system AVIF decoder. AVIF alpha, high-bit-depth samples, and rotation are covered by fixtures; animated and tiled AVIF, clean aperture, and non-square pixels are rejected. EXIF orientation is applied to other formats when present. The Inspector shows each source's reduced aspect ratio, format, alpha, and file state. Imported files are fingerprinted with SHA-256; export asks for a reattach if a file's contents changed. Older projects gain fingerprints and ICC metadata when reopened if their sources are available. Each material's **Seamless source** setting defaults on; Lanczos3 and Bicubic wrap edges in that mode, premultiply alpha, and use linear-light filtering for Albedo. Nearest copies exact source pixels for pixel art. Embedded ICC profiles are detected but not converted; the Inspector and export manifest warn that colors may differ from the source. The layout search is deterministic for a fixed project and seed and reports its best found coverage; it does not claim a proven global optimum.

## Repository

- `src/model.rs`: project data, source validation, stable material IDs.
- `src/layout.rs`: deterministic shelf search and independent scanline validator.
- `src/export.rs`: shared geometry composition, PNG/layout/JSON export, and staged folder commit.
- `src/pbr.rs`: versioned AwesomeBump worker protocol and guarded process lifecycle.
- `src/resample.rs`: periodic or clamped Lanczos3/Bicubic filtering and exact Nearest sampling.
- `src/resource.rs`: export resource estimates and checked RGBA allocations.
- `src/schema.rs`: runtime validation of the bundled manifest schema's Draft 2020-12 keyword subset.
- `schema/material-atlas-studio-v1.schema.json`: versioned export manifest schema.
- `src/settings.rs`: persistent last-used output folder in the user config directory.
- `src/persist.rs`: staged replacement for project and user settings saves.
- `src/sha256.rs`: offline source fingerprinting.
- `src/ai_integrity.rs` and `ai/dependencies.lock.json`: pinned model file verification and runtime-manager artifact metadata.
- `src/main.rs`: native editor and background optimization/export jobs.
- `material_atlas_studio_spec_v1.2.md`: full product and engineering specification.

## Checks

```powershell
cargo fmt --check
cargo test
cargo clippy --all-targets -- -D warnings
```

With a built helper, set `ATLAS_PBR_HELPER` to its absolute executable path before `cargo test` to run the real mixed-source export test. The OpenGL integration tests require a desktop GPU context. On this Windows graphics driver, the helper occasionally exits during parallel test runs; set `RUST_TEST_THREADS=1` for the helper integration gate. Windows sandboxed runners may also reject the Qt process even when the helper runs normally outside the sandbox.
