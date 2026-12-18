#!/bin/sh
# Synthetic Reader fixture. Fail if the application sends anything beyond
# the selected passage when changing the rendition.
set -eu
prompt=$(cat)
case "$prompt" in
    *"harbour trial"*)
        printf 'call\n' >> "$KKS_TRIAL_CALLS"
        printf '%s\n' '{"event":{"type":"content_block_delta","delta":{"text":"<s id=\"1\">The ferry leaves early.</s><s refs=\"1 "}}}'
        printf '%s\n' '{"event":{"type":"content_block_delta","delta":{"text":"3\">Both routes leave before noon.</s><s id=\"3\">The bus leaves later.</s>"}}}'
        printf '%s\n' '{"type":"result","subtype":"success","is_error":false}'
        exit 0 ;;
    *"separate material"*) exit 8 ;;
    *"yellow bicycle"*) ;;
    *) exit 9 ;;
esac
case "$prompt" in
    *"Mode: full reading."*) line="A complete reading." ;;
    *"Mode: summary."*) line="A shorter reading." ;;
    *"Mode: key points."*) line="Important points." ;;
    *) exit 10 ;;
esac
printf '%s\n' '{"event":{"type":"content_block_delta","delta":{"text":"<s i"}}}'
printf '%s\n' '{"event":{"type":"content_block_delta","delta":{"text":"d=\"1\">'"$line"'</s>"}}}'
printf '%s\n' '{"type":"result","subtype":"success","is_error":false}'
