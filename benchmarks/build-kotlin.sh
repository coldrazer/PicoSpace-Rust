#!/bin/sh
# Run in a new directory with a local checkout containing this commit.
set -eu
cd "$(dirname "$0")"
source_dir=${1:?Path to a checkout of Ra9mirez11/pico-spatial-bench}
sha=1e836ec761413390dc9f37ad4537be0f43f9c481
git -C "$source_dir" cat-file -e "$sha^{commit}"
for project in original probe; do
    if test -e "$project"; then echo "$project already exists. Use a fresh folder." >&2; exit 1; fi
    mkdir "$project"
    git -C "$source_dir" archive "$sha" | tar -x -C "$project"
    chmod +x "$project/gradlew"
    if test "$project" = probe; then
        (cd probe && patch -p1 <../probe.patch)
        file=probe.apk
    else
        file=kotlin.apk
    fi
    (cd "$project" && ./gradlew -I ../sdk36.gradle assembleRelease -x lintVitalAnalyzeRelease -x lintVitalRelease)
    cp "$project/app/build/outputs/apk/release/app-release.apk" "$file"
done
