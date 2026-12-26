#!/usr/bin/env bash
# Download the two development corpora at fixed versions and prepare them in data/c. Never the held-out sets.
set -euo pipefail
cd "$(dirname "$0")/.."
wcxb=c039d5ee9f5a3a984a0e167e63aacd04e76e78a9
wmb=5da0972e9b58d0c7891ae75053ced97c268f52e3
sum=85765fe798f07c14eb1c92945046eaa56e0da59663f70b9c498647d7dfd78884
get() { curl -fsSL --retry 5 --retry-all-errors --connect-timeout 20 "$@"; }

if [ ! -e data/c/wcxb_dev/ready ]; then
  d=vendor/Murrough-Foley_web-content-extraction-benchmark
  if [ ! -d "$d/dev" ]; then
    mkdir -p "$d"
    get "https://codeload.github.com/Murrough-Foley/web-content-extraction-benchmark/tar.gz/$wcxb" |
      tar xz -C "$d" --strip-components=1 "web-content-extraction-benchmark-$wcxb/dev"
  fi
  python3 bench/prepare.py wcxb_dev
  touch data/c/wcxb_dev/ready # only a finished corpus has this
fi
if [ ! -e data/c/wmb_train/ready ]; then
  f=data/dl_wmb/webmainbench.jsonl
  mkdir -p data/dl_wmb
  [ -s "$f" ] || { get -o "$f.part" "https://huggingface.co/datasets/opendatalab/WebMainBench/resolve/$wmb/webmainbench.jsonl" && mv "$f.part" "$f"; }
  echo "$sum  $f" | sha256sum -c -
  python3 bench/prep_wmb.py wmb_train
  touch data/c/wmb_train/ready
fi
