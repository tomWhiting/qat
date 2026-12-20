#!/bin/sh
set -eu
cd "$(dirname "$0")"
mkdir -p .inputs
root=openai-node-37f3d4cea93d6fa172fabef3eda09f047eb298c1
if test "${1:-}" != --offline && ! test -f .inputs/node-sdk.tar.gz; then
    curl -qfsSL 'https://codeload.github.com/openai/openai-node/tar.gz/37f3d4cea93d6fa172fabef3eda09f047eb298c1' -o .inputs/node-sdk.tar.gz
fi
if test "${1:-}" != --offline && ! test -f .inputs/compiler.tar.gz; then
    curl -qfsSL https://registry.npmjs.org/typescript/-/typescript-6.0.3.tgz -o .inputs/compiler.tar.gz
fi
shasum -a 256 -c reference.sha256
tar -xf .inputs/node-sdk.tar.gz -C .inputs "$root/src" "$root/package.json"
tar -xf .inputs/compiler.tar.gz -C .inputs package/lib/typescript.js
for file in responses.ts input-items.ts input-tokens.ts ws.ts; do
    cmp ".inputs/$file" ".inputs/$root/src/resources/responses/$file"
done
