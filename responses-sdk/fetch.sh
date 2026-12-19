#!/bin/sh
set -eu
cd "$(dirname "$0")"
mkdir -p .inputs
spec=https://raw.githubusercontent.com/openai/openai-openapi/a87fd4c77133a1d3142804403c8c277d9bfe85e4
node=https://raw.githubusercontent.com/openai/openai-node/37f3d4cea93d6fa172fabef3eda09f047eb298c1/src/resources/responses
curl -qfsSL "$spec/openapi.json" -o .inputs/openapi.json
curl -qfsSL "$spec/LICENSE" -o .inputs/LICENSE.spec
for file in responses.ts input-items.ts input-tokens.ts ws.ts; do
    curl -qfsSL "$node/$file" -o ".inputs/$file"
done
shasum -a 256 -c inputs.sha256
