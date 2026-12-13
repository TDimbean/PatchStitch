# PatchStitch

PatchStitch is a native desktop editor for packing individual material textures into a shared atlas. Give it a set of patches, their relative priorities, and an atlas size. It calculates a layout in Rust and applies it to every selected map, so the same UVs line up across albedo, roughness, height, normal, and metallic maps.

## Quick start

Build from the repository root with the pinned Rust toolchain (Rust 1.98.0, selected automatically by rustup). Put NASM on `PATH` for the AVIF decoder's x86 assembly. On Windows, use a Visual Studio Developer PowerShell or Command Prompt with the C++ build tools and Windows SDK installed. On Linux, run the same command from a shell with a native linker and a working graphics stack.

```sh
cargo run --release --locked
```

1. **Add Albedo images** by file picker or drag and drop. Each image starts a patch. Use the Inspector to attach optional maps. They can have different resolutions as long as their aspect ratios match the albedo.
2. Set patch importance, atlas dimensions, the output folder, and the maps to export. Choose **Optimize layout** and inspect the preview.
3. Choose **Generate atlas**. The app writes the selected PNG atlases, a numbered layout PNG, and a JSON manifest with patch placements and UVs. Source images stay untouched.

If you already have all the selected maps, you don't need a PBR helper. To estimate missing PBR maps from albedo, configure the [patched AwesomeBump worker](pbr/README.md). Supplied maps take precedence. With the current zero-gutter layout, texture filtering and mipmaps can bleed across patch edges.

## Technology and project status

PatchStitch uses Rust 2024 and egui/eframe 0.35 with a Glow/OpenGL renderer. The automatic layout is deterministic and does not use a model or cloud service. Windows 10/11 x64 and Linux x86_64 are the target platforms.

The current build uses **Optimize layout** and **Generate atlas** as described above. The staged **Input → Layout → Baking → Output** workflow, manual layout editing, continuous autosave, and ImageMagick-based composition are part of the [target specification](Constitution/Spec.MD), not requirements for running the current build.

For development, see the [GUI testing guide](Constitution/GUI_Testing.md). The `agent-testing` feature is for isolated harness builds, not normal use.
