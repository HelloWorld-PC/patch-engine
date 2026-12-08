#!/bin/sh
json=$(/usr/local/bin/patch-engine status --json 2>/dev/null) || json=""
value=""
if [ -n "$json" ]; then
  value=$(printf '%s' "$json" | /usr/bin/plutil -extract last_error raw -o - - 2>/dev/null) || value=""
fi
[ -n "$value" ] && echo "$value" || echo "none"
