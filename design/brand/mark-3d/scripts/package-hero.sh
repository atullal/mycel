#!/bin/zsh
# Package a 1.4-second settle from the end of the original 480px render.
set -euo pipefail
root=${0:A:h:h}
source_frames=${1:-"$root/hero/frames-480"}
frames=$(mktemp -d)
trap 'rm -r -- "$frames"' EXIT
out="$root/hero/mark-hero-480"

python3 - "$source_frames" "$frames" <<'PY'
from pathlib import Path
import sys

source, output = map(Path, sys.argv[1:])
count = 42
first, last = 279, 299
for frame in range(count):
    remaining = 1 - frame / (count - 1)
    index = last - round((last - first) * remaining ** 3)
    (output / f"f{frame:03d}.png").symlink_to((source / f"f{index:03d}.png").resolve(strict=True))
PY

ffmpeg -v error -y -framerate 30 -i "$frames/f%03d.png" -c:v libvpx-vp9 -pix_fmt yuva420p \
  -crf 34 -b:v 0 -row-mt 1 -auto-alt-ref 0 -deadline good -cpu-used 1 -an "$out.webm"
ffmpeg -v error -y -framerate 30 -i "$frames/f%03d.png" -c:v hevc_videotoolbox -allow_sw 1 \
  -pix_fmt bgra -alpha_quality 0.7 -q:v 35 -tag:v hvc1 -movflags +faststart -an "$out.mp4"
cp "$frames/f000.png" "$out-poster.png"
cwebp -quiet -q 90 -alpha_q 100 -m 2 -exact "$out-poster.png" -o "$out-poster.webp"
