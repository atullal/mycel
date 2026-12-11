#!/bin/zsh
# Step 6: package rendered frames into web/app formats.
#   scripts/package.sh
# Needs: ffmpeg (libvpx-vp9, hevc_videotoolbox), cwebp, img2webp, webpmux.
set -euo pipefail
ROOT=${0:A:h:h}
cd "$ROOT"

# --- stills on both grounds (check the mark holds on black and on white) ---
for bg in black white; do
  hex=$([[ $bg == black ]] && echo 000000 || echo FFFFFF)
  ffmpeg -v error -y -f lavfi -i "color=c=0x${hex}:s=512x512" -i stills/mark-512.png \
    -filter_complex "[0][1]overlay=format=auto,format=rgb24" -frames:v 1 "stills/mark-512-on-${bg}.png"
done
for s in 2048 1024 512 256 192 96; do
  cwebp -quiet -q 92 -alpha_q 100 -m 6 -exact "stills/mark-${s}.png" -o "stills/mark-${s}.webp"
done

# --- loader -----------------------------------------------------------------
# 192 frames, 3.2 s, 60 fps. Grid sprite: 16 columns x 12 rows.
COLS=16; ROWS=12; FRAMES=192; FPS=60
for s in 192 96 48; do
  d=loader
  ffmpeg -v error -y -framerate $FPS -i "$d/frames-$s/f%03d.png" \
    -vf "tile=${COLS}x${ROWS}:padding=0:margin=0,format=rgba" -frames:v 1 "$d/mark-loader-$s-sprite.png"
  cwebp -quiet -q 85 -alpha_q 95 -m 6 -exact "$d/mark-loader-$s-sprite.png" -o "$d/mark-loader-$s-sprite.webp"
  cat > "$d/mark-loader-$s-sprite.json" <<EOF
{
  "image": "mark-loader-$s-sprite.png",
  "imageWebp": "mark-loader-$s-sprite.webp",
  "frames": $FRAMES,
  "fps": $FPS,
  "durationMs": 3200,
  "frameWidth": $s,
  "frameHeight": $s,
  "columns": $COLS,
  "rows": $ROWS,
  "sheetWidth": $((s * COLS)),
  "sheetHeight": $((s * ROWS)),
  "order": "row-major, left to right then top to bottom; frame 0 is the front view",
  "motion": "CSS rotateX(360deg*t) rotateY(720deg*t) rotateZ(360deg*t), linear, perspective 4x mark size",
  "reducedMotion": "show frame 0 still; animate opacity 0.6 <-> 1 over 1.6 s"
}
EOF

  # animated WebP. WebP timing is whole milliseconds: 17,17,16 repeating
  # sums to exactly 50 ms per 3 frames, so 192 frames last exactly 3200 ms.
  argv=(-loop 0)
  for i in $(seq 0 $((FRAMES - 1))); do
    case $((i % 3)) in 2) dur=16 ;; *) dur=17 ;; esac
    argv+=(-lossy -q 88 -m 6 -d $dur "$d/frames-$s/$(printf 'f%03d.png' $i)")
  done
  img2webp "${argv[@]}" -o "$d/mark-loader-$s.webp" 2>/dev/null
  # img2webp writes an opaque white background hint; make it transparent so
  # players that honour it (some GTK / Android paths) keep the alpha
  webpmux -set bgcolor 0,0,0,0 "$d/mark-loader-$s.webp" -o "$d/mark-loader-$s.webp" >/dev/null

  # WebM VP9 with alpha (Chrome, Firefox, Edge, Android WebView)
  ffmpeg -v error -y -framerate $FPS -i "$d/frames-$s/f%03d.png" -c:v libvpx-vp9 -pix_fmt yuva420p \
    -crf 32 -b:v 0 -row-mt 1 -auto-alt-ref 0 -deadline good -cpu-used 1 -an "$d/mark-loader-$s.webm"
  # HEVC with alpha (Safari on macOS / iOS). hvc1 tag is required by Apple.
  ffmpeg -v error -y -framerate $FPS -i "$d/frames-$s/f%03d.png" -c:v hevc_videotoolbox -allow_sw 1 \
    -pix_fmt bgra -alpha_quality 0.8 -q:v 50 -tag:v hvc1 -movflags +faststart -an "$d/mark-loader-$s.mp4"
done

# --- hero -------------------------------------------------------------------
# 300 frames, 10 s, 30 fps, 480 px.
if [[ -n ${SKIP_HERO:-} ]]; then exit 0; fi
h=hero; s=480
ffmpeg -v error -y -framerate 30 -i "$h/frames-$s/f%03d.png" -c:v libvpx-vp9 -pix_fmt yuva420p \
  -crf 34 -b:v 0 -row-mt 1 -auto-alt-ref 0 -deadline good -cpu-used 1 -an "$h/mark-hero-$s.webm"
ffmpeg -v error -y -framerate 30 -i "$h/frames-$s/f%03d.png" -c:v hevc_videotoolbox -allow_sw 1 \
  -pix_fmt bgra -alpha_quality 0.7 -q:v 35 -tag:v hvc1 -movflags +faststart -an "$h/mark-hero-$s.mp4"
cp "$h/frames-$s/f000.png" "$h/mark-hero-$s-poster.png"
cwebp -quiet -q 92 -alpha_q 100 -m 6 -exact "$h/mark-hero-$s-poster.png" -o "$h/mark-hero-$s-poster.webp"

echo "packaged:"
ls -l stills loader hero | grep -v frames
