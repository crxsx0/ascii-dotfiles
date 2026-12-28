#!/bin/sh
# Prints GPU usage for the bar. Prints nothing (hides the module) if it can't be read.
for file in /sys/class/drm/card*/device/gpu_busy_percent; do # AMD
    [ -r "$file" ] && usage=$(cat "$file") && break
done
if [ -z "$usage" ] && command -v nvidia-smi >/dev/null; then
    usage=$(nvidia-smi --query-gpu=utilization.gpu --format=csv,noheader,nounits 2>/dev/null | head -n 1)
fi
case $usage in
    '' | *[!0-9]*) ;;
    *) printf '%02d\n' "$usage" ;;
esac
