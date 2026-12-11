#!/bin/sh
set -eu
cd "$(dirname "$0")"
${CXX:-g++} -O3 -mcpu=cortex-a53 -ffp-contract=off -fno-exceptions -fno-rtti -fPIC -shared preprocess.cpp -o libtinker_preprocess.so.next
mv libtinker_preprocess.so.next libtinker_preprocess.so
