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
while [ "$#" -gt 0 ] && [ "$1" != "--system-prompt" ]; do shift; done
case "$2" in
    *"Tell the whole story"*) line="A complete reading." ;;
    *"Lead with the outcome"*) line="A shorter reading." ;;
    *"Pick the most important takeaways"*) line="Important points." ;;
    *) exit 10 ;;
esac
printf '%s\n' '{"event":{"type":"content_block_delta","delta":{"text":"<s i"}}}'
printf '%s\n' '{"event":{"type":"content_block_delta","delta":{"text":"d=\"1\">'"$line"'</s>"}}}'
printf '%s\n' '{"type":"result","subtype":"success","is_error":false}'
