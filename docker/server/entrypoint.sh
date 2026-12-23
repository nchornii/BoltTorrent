#!/bin/sh
# Runs the server as PUID:PGID, so that its files belong to that user of the host, and gives it the
# short variables of compose.yml under the names it knows. A BOLTTORRENT_... one that is set wins.
set -eu
umask "${UMASK:-022}"
data=$BOLTTORRENT_DATA_DIR

export BOLTTORRENT_WEBUI_PORT="${BOLTTORRENT_WEBUI_PORT:-${WEBUI_PORT:-8080}}"
export BOLTTORRENT_WEBUI_USERNAME="${BOLTTORRENT_WEBUI_USERNAME:-${WEBUI_USERNAME:-}}"
export BOLTTORRENT_PEER_PORT="${BOLTTORRENT_PEER_PORT:-${TORRENTING_PORT:-6881}}"
if [ -z "${BOLTTORRENT_WEBUI_PASSWORD_FILE:-}" ]; then
    export BOLTTORRENT_WEBUI_PASSWORD="${BOLTTORRENT_WEBUI_PASSWORD:-${WEBUI_PASSWORD:-}}"
fi
# Only until the settings name a folder: given to the server, it would replace theirs.
if ! grep -qs '"download_dir"' "$data/window.json"; then
    export BOLTTORRENT_DOWNLOAD_DIR="${BOLTTORRENT_DOWNLOAD_DIR:-${DOWNLOAD_DIR:-/downloads}}"
fi

# The key of the saved passwords had another name in the image 2.6.0.
keep_key() {
    if [ -f "$data/secret.key" ] && [ ! -e "$data/.secret-key" ]; then
        cp -p "$data/secret.key" "$data/.secret-key"
    fi
}

if [ "$(id -u)" != 0 ]; then
    # Started with `user:` already.
    keep_key
    exec bolttorrent-server "$@"
fi
: "${PUID:=1000}" "${PGID:=1000}"
mkdir -p "$data" /downloads
keep_key
# Only what has another owner: a large folder is not written again at every start.
find /config \( ! -uid "$PUID" -o ! -gid "$PGID" \) -exec chown -h "$PUID:$PGID" {} +
as_user() { setpriv --reuid "$PUID" --regid "$PGID" --clear-groups -- "$@"; }
if ! as_user test -w /downloads; then
    # Never changed here: these are the user's own files.
    echo "WARNING: user $PUID:$PGID cannot write to /downloads. Give the folder to that user, or set PUID and PGID to its owner." >&2
fi
exec setpriv --reuid "$PUID" --regid "$PGID" --clear-groups -- bolttorrent-server "$@"
