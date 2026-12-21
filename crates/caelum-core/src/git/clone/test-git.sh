#!/bin/sh
set -eu
test "$6" = --
case "$7" in
    https://github.com/denied/repo)
        echo 'Authentication failed for https://private-token@host' >&2
        exit 1
        ;;
    https://github.com/slow/repo)
        echo 'Receiving objects: 3%' >&2
        exec sleep 30
        ;;
    https://github.com/org/repo)
        mkdir -p "$8/.git"
        echo ready > "$8/README"
        ;;
    *) exit 2 ;;
esac
