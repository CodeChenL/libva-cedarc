#!/bin/sh
# Produce two different IDRs and their visible software-decoded NV12 bytes.
set -eu
dir=${1:?usage: make-fixture.sh OUTPUT_DIRECTORY}
mkdir -p "$dir"
ffmpeg -nostdin -loglevel error -y -f lavfi -i testsrc2=size=320x240:rate=5 \
    -frames:v 2 -c:v libx264 -threads 1 -pix_fmt yuv420p -profile:v baseline \
    -tune zerolatency -x264-params \
    keyint=1:min-keyint=1:bframes=0:cabac=0:ref=1:repeat-headers=1:slices=1 \
    -f h264 "$dir/2idr.h264"
ffmpeg -nostdin -loglevel error -y -i "$dir/2idr.h264" -threads 1 -pix_fmt nv12 \
    -f rawvideo "$dir/reference.nv12"
