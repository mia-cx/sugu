#!/bin/sh
# Starts every program on the machine and compares all it says, and how it ends.
set -eu
cd "$(dirname "$0")"
failed=0
for program in main.sg tests/*.sg tests/*/main.sg; do
    expected=${program%.sg}.expected
    # A machine that hangs says nothing.
    status=0
    got=$(timeout 20 sh run.sh "$program" < /dev/null 2>&1) || status=$?
    got=$(printf '%s\nstatus %s' "$got" $status)
    if [ "$got" = "$(cat "$expected")" ]; then
        echo "ok $program"
    else
        printf 'FAILED %s\n%s\n' "$program" "$got"
        failed=1
    fi
done
exit $failed
