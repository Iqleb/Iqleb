#!/bin/sh
set -eu
here=$(dirname "$0")
make() {
  name=$1
  layout=$2
  quality=$3
  gains=$4
  ffmpeg -hide_banner -loglevel error -y -bitexact -fflags +bitexact \
    -f lavfi -i "sine=frequency=500:sample_rate=48000:duration=0.3" \
    -af "pan=$layout|$gains" \
    -c:a libvorbis -q:a "$quality" -flags:a +bitexact "$here/$name" < /dev/null
}
make multichannel-3.0.ogg 3.0 0 "c0=1*c0|c1=0.9*c0|c2=0.8*c0"
make multichannel-quad.ogg quad 5 "c0=1*c0|c1=0.9*c0|c2=0.6*c0|c3=0.5*c0"
make multichannel-5.0.ogg 5.0 5 "c0=1*c0|c1=0.9*c0|c2=0.8*c0|c3=0.6*c0|c4=0.5*c0"
make multichannel-5.1.ogg 5.1 0 "c0=1*c0|c1=0.9*c0|c2=0.8*c0|c3=0.0*c0|c4=0.6*c0|c5=0.5*c0"
