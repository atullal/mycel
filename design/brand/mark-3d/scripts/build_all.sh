#!/bin/zsh
# Regenerate every output from source/Remeshed Quad Snowflake.glb.
#   scripts/build_all.sh            (about 20 minutes on an M5 Pro)
# Needs Blender 5.2, ffmpeg (libvpx-vp9, hevc_videotoolbox), cwebp, img2webp, webpmux,
# python3 and, for the HEVC alpha check, swift (Xcode command line tools).
set -euo pipefail
ROOT=${0:A:h:h}
cd "$ROOT"
B=${BLENDER:-/Applications/Blender.app/Contents/MacOS/Blender}
run() { "$B" -b --python "$@" 2>&1 | grep -E '^\[|Error|Traceback' || true; }

run scripts/fix_mesh.py                 # build/master.blend (mesh)
run scripts/build_textures.py           # build/tex/*, material into master
run scripts/export_models.py            # models/*
run scripts/validate.py                 # validate/*
run scripts/render.py -- stills         # stills/mark-*.png
for s in 192 96 48; do run scripts/render.py -- loader $s; done
run scripts/render.py -- hero 480
scripts/package.sh                      # sprites, animated WebP, WebM, HEVC
for f in loader/mark-loader-192.mp4 hero/mark-hero-480.mp4; do
  echo "$f:"; swift scripts/check_hevc_alpha.swift "$f" 0.5
done
python3 scripts/make_preview.py         # preview.html
