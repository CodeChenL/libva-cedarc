#!/bin/sh
set -eu

if [ ! -f /.dockerenv ] && [ ! -f /run/.containerenv ]; then
    echo 'Run this setup inside a Docker or Podman container.' >&2
    exit 1
fi

if [ "$(dpkg --print-architecture)" != arm64 ]; then
    echo 'Devcontainer setup requires Debian arm64.' >&2
    exit 1
fi

if [ "$(dpkg-query -W -f='${db:Status-Status}' libcedarc-dev-2.0.0-arm64 2>/dev/null)" != installed ]; then
    echo 'Provide the local CedarC development package required by debian/control, then run sh .devcontainer/setup.sh.'
    exit 0
fi

sudo apt-get update
sudo apt-get install -y build-essential
sudo apt-get build-dep -y .
