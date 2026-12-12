#!/usr/bin/env bash
set -euo pipefail

workspace="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
source_root="$workspace/.research/AwesomeBump"
build_root="$workspace/.research/helper-build-linux"
revision='f9fad16e066e366636dad05cb4c53c9e0aa2d729'
qtn_revision='0fed3e829bcec8b5656030e547e4955f89e33b80'

mkdir -p "$workspace/.research" "$build_root"
if [[ ! -d "$source_root/.git" ]]; then
    git clone --no-checkout https://github.com/kmkolasinski/AwesomeBump "$source_root"
    git -C "$source_root" checkout --detach "$revision"
fi
if [[ "$(git -C "$source_root" rev-parse HEAD)" != "$revision" ]]; then
    echo 'AwesomeBump is not at the pinned revision.' >&2
    exit 1
fi

qtn="$source_root/Sources/utils/QtnProperty"
if [[ ! -f "$qtn/QtnPropertyUnity.cpp" ]]; then
    git -C "$source_root" submodule update --init --recursive
fi
if [[ "$(git -C "$qtn" rev-parse HEAD)" != "$qtn_revision" ]]; then
    echo 'QtnProperty is not at the pinned submodule revision.' >&2
    exit 1
fi

patch="$workspace/pbr/awesomebump-worker.patch"
if ! git -C "$source_root" apply --reverse --check "$patch" 2>/dev/null; then
    git -C "$source_root" apply --check "$patch"
    git -C "$source_root" apply "$patch"
fi

peg_build="$build_root/qtnpeg"
app_build="$build_root/awesomebump"
cmake -S "$workspace/pbr/qtnpeg" -B "$peg_build" \
    -DQTN_PROPERTY_SOURCE="$qtn" -DCMAKE_BUILD_TYPE=Release
cmake --build "$peg_build" --parallel 2
peg="$peg_build/QtnPEG"

for file in "$source_root"/Sources/properties/*.pef; do
    generated_cpp="${file%.pef}.peg.cpp"
    generated_header="${file%.pef}.peg.h"
    if [[ -f "$generated_cpp" && -f "$generated_header" &&
          "$generated_cpp" -nt "$file" && "$generated_header" -nt "$file" ]]; then
        continue
    fi
    "$peg" "$file"
done

cmake -S "$source_root" -B "$app_build" \
    -DQTNPEG="$peg" -DCMAKE_BUILD_TYPE=Release -DRESOURCE_BASE=.
cmake --build "$app_build" --parallel 2
cp -a "$source_root/Bin/Configs" "$source_root/Bin/Core" "$app_build/"

echo "Helper: $app_build/awesomebump"
sha256sum "$app_build/awesomebump"
