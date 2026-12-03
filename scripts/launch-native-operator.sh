#!/usr/bin/env bash
# The packaged launcher lives beside bin/. It does not open a browser itself.
set -euo pipefail

usage() {
    printf 'Usage: %s <checkpoint> --population <1..1024> [--port <0..65535>]\n' "$0"
}
die() {
    printf '%s\n' "$1" >&2
    exit 2
}

if [[ $# == 1 && ( $1 == --help || $1 == -h ) ]]; then
    usage
    exit 0
fi
if [[ $# != 3 && $# != 5 ]]; then
    usage >&2
    exit 2
fi
[[ -n $1 && $2 == --population ]] || die 'A checkpoint and --population are required.'
checkpoint=$1
[[ $3 =~ ^[0-9]{1,4}$ ]] || die 'Population must be an integer in 1..1024.'
population=$((10#$3))
((population >= 1 && population <= 1024)) || die 'Population must be an integer in 1..1024.'
port=0
if [[ $# == 5 ]]; then
    [[ $4 == --port && $5 =~ ^[0-9]{1,5}$ ]] || die 'Port must be an integer in 0..65535.'
    port=$((10#$5))
    ((port <= 65535)) || die 'Port must be an integer in 0..65535.'
fi

root=$(cd -P -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)
[[ -x $root/bin/simumonde-mobility && -x $root/bin/simumonde-navigation-http ]] ||
    die 'Cannot find the native binaries beside the extracted launcher.'
[[ ! -L $checkpoint ]] || die 'Use a real checkpoint path, not a symbolic link.'
if [[ -e $checkpoint ]]; then
    [[ -f $checkpoint ]] || die 'Checkpoint is not a regular file.'
else
    "$root/bin/simumonde-mobility" session-init "$checkpoint" --population "$population" >/dev/null
fi

if ((port == 0)); then
    printf 'Open http://<address printed below>/console in a browser on this machine.\n' >&2
else
    printf 'Open http://127.0.0.1:%s/console in a browser on this machine.\n' "$port" >&2
fi
exec "$root/bin/simumonde-navigation-http" "$checkpoint" "$port" --population "$population" --operator-console
