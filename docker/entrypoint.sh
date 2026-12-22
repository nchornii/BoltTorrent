#!/bin/sh
# Runs the server as PUID:PGID, so that its files belong to that user of the host.
set -eu
umask "${UMASK:-022}"
if [ "$(id -u)" != 0 ]; then
    # Started with `user:` already.
    exec bolttorrent-server "$@"
fi
: "${PUID:=1000}" "${PGID:=1000}"
mkdir -p /config/bolttorrent /downloads
# Only what has another owner: a large folder is not written again at every start.
find /config \( ! -uid "$PUID" -o ! -gid "$PGID" \) -exec chown -h "$PUID:$PGID" {} +
as_user() { setpriv --reuid "$PUID" --regid "$PGID" --clear-groups -- "$@"; }
if ! as_user test -w /downloads; then
    # Never changed here: these are the user's own files.
    echo "WARNING: user $PUID:$PGID cannot write to /downloads. Give the folder to that user, or set PUID and PGID to its owner." >&2
fi
exec setpriv --reuid "$PUID" --regid "$PGID" --clear-groups -- bolttorrent-server "$@"
