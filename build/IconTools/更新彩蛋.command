#!/bin/zsh
set -eu
cd "${0:A:h}"
xcrun swift Lettering.swift
ic="$(xcode-select -p)/../Applications/Icon Composer.app/Contents/Executables/ictool"
for n in 64 512 1024; do
 "$ic" "$PWD/../../Mac/Resources/EssayRecording.icon" --export-image --output-file "$PWD/Previews/EssayRecording-$n.png" --platform macOS --rendition Default --width $n --height $n --scale 1
done
open -a "Icon Composer" "$PWD/../../Mac/Resources/EssayRecording.icon"
