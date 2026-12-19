#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
export MACOSX_DEPLOYMENT_TARGET=14.0
swiftc -swift-version 6 -parse-as-library -warnings-as-errors \
    -module-cache-path target/modules -import-objc-header Motion/Pip.h \
    Tests/Trial.swift Input/*.swift Appearance/*.swift target/release/libpip_motion.a \
    -o target/trial
