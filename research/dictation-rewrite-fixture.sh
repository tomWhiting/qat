#!/bin/sh
set -eu
if [ "$1" = "--model" ]; then
    case "$*" in
        *"Local recovery"*)
            echo speech >> "$KKS_TRIAL_DIR/calls"
            if mkdir "$KKS_TRIAL_DIR/failed" 2>/dev/null; then
                echo "synthetic speech fault" >&2
                exit 4
            fi ;;
    esac
    exec koko "$@"
fi
test "$3" = "custom-test"
test "$CLAUDE_CODE_DISABLE_ADAPTIVE_THINKING" = 1
test "$MAX_THINKING_TOKENS" = 6172
while [ "$#" -gt 0 ] && [ "$1" != "--system-prompt" ]; do shift; done
system=$2
prompt=$(cat)
case "$system" in
    *"Focus on decisions."*"Return only XML passages"*)
        case "$prompt" in "Keep dates."*"Hello."*) ;; *) exit 11 ;; esac
        case "$system" in
            *"Keep dates."*) exit 12 ;;
            *"listening once"*) line=Spoken ;;
            *"speaker’s voice"*) line=Written ;;
            *) exit 13 ;;
        esac ;;
    "Only custom dictation")
        case "$prompt" in
            "Use plain language."*"Could we meet"*)
                printf '%s\n' '{"event":{"type":"content_block_delta","delta":{"text":"<p from=\"1 3\">Friday at eleven?</p><p from=\"2\"/>"}}}' '{"type":"result","subtype":"success","is_error":false}'
                exit 0 ;;
            *"Earlier transcript for context only."*"meet me at the station at eleven."*"<source_text>"*"Actually, make that noon"*) line=Noon ;;
            "<source_text>"*"meet me at the station at eleven."*"Actually, make that noon"*)
                printf '%s\n' '{"event":{"type":"content_block_delta","delta":{"text":"<s refs=\"1 2\">Noon.</s>"}}}' '{"type":"result","subtype":"success","is_error":false}'
                exit 0 ;;
            "<source_text>"*"meet me at the station at eleven."*"Bring tea."*)
                printf '%s\n' '{"event":{"type":"content_block_delta","delta":{"text":"<s id=\"1\">Eleven.</s><s id=\"2\">Tea.</s>"}}}' '{"type":"result","subtype":"success","is_error":false}'
                exit 0 ;;
            "<source_text>"*"meet me at the station at eleven."*) line=Eleven ;;
            "<source_text>"*"Bring tea."*) line=Tea ;;
            *) exit 7 ;;
        esac ;;
    "Only custom full"|"Only custom summary"|"Only custom key-points")
        case "$prompt" in
            "Custom task"*"Replay probe."*) echo rewrite >> "$KKS_TRIAL_DIR/calls"; line="Local recovery" ;;
            "Custom task"*"Hello."*) line=${system##* } ;;
            *) exit 8 ;;
        esac ;;
    *) exit 9 ;;
esac
printf '%s\n' '{"event":{"type":"content_block_delta","delta":{"text":"<p from=\"1\">'"$line"'.</p>"}}}'
printf '%s\n' '{"type":"result","subtype":"success","is_error":false}'
