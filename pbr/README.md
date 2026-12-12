# AwesomeBump worker

This directory contains a patch and build tooling for the official AwesomeBump `Release` branch at `f9fad16e066e366636dad05cb4c53c9e0aa2d729`. The upstream C++/Qt/OpenGL program is fetched at build time. Its QtnProperty submodule is pinned by that commit to `0fed3e829bcec8b5656030e547e4955f89e33b80`.

The patch adds a hidden `--atlas-worker` mode. It initializes AwesomeBump's OpenGL processing once, accepts JSON line requests on stdin, and emits version 2 ready/result/error responses on stdout. Requests identify an absolute Albedo PNG, an existing staging folder, a unique request ID, a channel allowlist, and an `atlas_v1` preset. The preset exposes relief strength plus independent Roughness and Metallic noise depth for each material. Only requested channel PNGs are written. Rust verifies the worker identity, protocol, files, dimensions, grayscale scalar semantics, and exit status; it restores Albedo alpha and marks derived outputs as estimates.

## Build on Windows

Install Visual Studio C++ build tools, the Windows SDK, CMake, Git, and Qt 5.15.2 MSVC x64 with Core, Widgets, Gui, OpenGL, Script, and SVG modules. QtnProperty provides `win_bison` and `win_flex`. Then run:

```powershell
powershell -ExecutionPolicy Bypass -File pbr/build-helper-windows.ps1 -QtRoot C:\Qt\5.15.2\msvc2019_64
```

The script pins AwesomeBump, applies the patch, builds QtnPEG and the worker with MSVC, copies its `Configs` and `Core` resources, and deploys Qt runtime DLLs and plugins beside `awesomebump.exe`. By default all build files stay in `.research` inside this workspace. Point the app's **AwesomeBump helper** field to `.research\helper-build\awesomebump\awesomebump.exe` after the build.

When a system Windows SDK is unavailable, the build script also accepts `-PortableWindowsSdkRoot` pointing to extracted Microsoft `Microsoft.Windows.SDK.CPP` and `Microsoft.Windows.SDK.CPP.x64` packages, version `10.0.26100.9457`, in `base` and `x64` subfolders respectively. This keeps SDK files in the workspace. The official packages are on [NuGet](https://www.nuget.org/packages/Microsoft.Windows.SDK.CPP/10.0.26100.9457) and [NuGet x64](https://www.nuget.org/packages/Microsoft.Windows.SDK.CPP.x64/10.0.26100.9457).

The Windows build was verified locally on 2026-12-11 with Qt 5.15.2 and MSVC 14.52. A single worker handled two requests in sequence, emitting only the requested Height, Roughness, Normal, and Metallic PNGs. Changing the preset changed all four generated map hashes on the supplied 256px icon; scalar channels remained grayscale. The Rust mixed-source export test passed with the packaged helper, including when Cargo ran from a Visual Studio developer shell. Linux X11 and Wayland builds and visual window checks have not been verified yet.

## Build on Linux

Install a C++ compiler, CMake, Git, Bison, Flex, OpenGL development libraries, and Qt 5 development modules for Core, Widgets, Gui, OpenGL, DBus, Script, and SVG. Run `bash pbr/build-helper-linux.sh`. The script uses the same pinned upstream source and patch, builds QtnPEG and the helper, and places the result at `.research/helper-build-linux/awesomebump/awesomebump`. Qt and OpenGL runtime libraries are supplied by the Linux system. This script passed a Bash syntax check on Windows; it still needs an X11 and Wayland runtime build and conversion check on Linux.

## License and current limits

AwesomeBump's upstream tree includes both `LICENSE.txt` (GPLv3) and `LICENSE.LESSER.txt` (LGPLv3), while upstream project descriptions differ. Review the applicable obligations before distributing a helper binary or bundled installer. This repository contains the patch and build tooling, but no AwesomeBump binary or source copy.

Linux runtime validation remains open. Derived PBR data is an image-based estimate, not a measured physical property.
