#!/bin/sh
set -eu
here=$(dirname "$0")
rate=8000
make() {
  frames=$1
  name=$2
  ffmpeg -hide_banner -loglevel error -y -bitexact -fflags +bitexact \
    -f lavfi -i "sine=frequency=440:sample_rate=$rate" \
    -f lavfi -i "anoisesrc=color=white:amplitude=0.05:sample_rate=$rate:seed=4375" \
    -filter_complex "amix=inputs=2:normalize=0,atrim=end_sample=$frames" \
    -ac 1 -ar $rate -c:a libvorbis -q:a 0 -flags:a +bitexact "$here/$name" < /dev/null
}
make 16000 mono-8k-n.ogg
make 128000 mono-8k-8n.ogg
