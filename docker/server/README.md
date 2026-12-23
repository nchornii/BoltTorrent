# BoltTorrent on a server, with Python

The original project's server ([docs/SERVER.md](../../docs/SERVER.md)) in an image of our own: Debian with Python, for
search plugins and `jellyfin-sort.py`, and with `PUID`/`PGID`. Its page in a browser is the Web UI. The program
is the one of the original release, checked by its checksum; nothing is compiled.

```sh
mkdir -p config downloads
echo 'WEBUI_PASSWORD=...' > .env     # at least 6 characters
docker compose up -d                 # with compose.yml of this folder
```

Then open `http://<server>:8080` and sign in as `admin`.

| Variable | Default | |
|---|---|---|
| `PUID`, `PGID` | 1000 | whose the files are; `/downloads` must be writable for them |
| `UMASK` | 022 | |
| `TZ` | Etc/UTC | time zone of the log and the schedule |
| `WEBUI_PORT` | 8080 | the same number inside and outside the container |
| `WEBUI_USERNAME`, `WEBUI_PASSWORD` | `admin`, made up for each run | |
| `TORRENTING_PORT` | 6881 | the port for peers |

A variable acts when it is new or has changed since the last start: what you change later in the Web UI stays.
The server's own `BOLTTORRENT_...` variables work too, and win.

- `/config/bolttorrent` holds the settings, the list of torrents and `.secret-key`, which opens the
  saved mail and DynDNS passwords. Back it up whole.
- `/downloads` is where downloads go until the settings name another folder. A folder outside the
  two volumes is lost with the container.
- The port for peers has to be forwarded on the router to the server by hand.
- The Web UI talks plain HTTP. Beyond the home network put it behind a reverse proxy with HTTPS.

**From the image 2.6.0:** the same folders and variables work. Copy the `config` folder first: going back to 2.6.0 with
data the new version has changed was not tried. The app's window in the browser is gone, the Web UI is in its place.

**A new version:** change `VERSION` and the two checksums in `Dockerfile`, then

```sh
docker buildx build --platform linux/amd64,linux/arm64 -t <registry>/bolttorrent:<version> --push .
```

## Sorting for Jellyfin

`jellyfin-sort.py` names finished downloads the way Jellyfin likes, moves them by their category and
points the torrent at the new place, so it goes on seeding:

- **Films** (or Movies): `/downloads/Movies/Title (Year)/Title (Year).mkv`
- **Shows** (or Series, TV): `/downloads/Shows/Title (Year)/Season 01/Title-S01E01.mkv`

```sh
cp jellyfin-sort.py <your config folder>/   # compose.yml starts it from there
docker exec -u 1000:1000 bolttorrent /config/jellyfin-sort.py --setup    # PUID:PGID
```

`--setup` makes the two categories, runs the script when a download finishes, and keeps unfinished
downloads in `/downloads/incomplete` with the ending `.!qB`. The script signs in with `WEBUI_PASSWORD`;
without it, let localhost in without a password in the Web UI's settings. The watcher below always
needs the password: put `WEBUI_PASSWORD=...` into `.env`.

- A torrent without a category stays where it is. To have it sorted once it gets one, or when the
  category changes, start the watcher too: `docker compose --profile jellyfin up -d`. It looks every
  10 seconds. What had finished before its first start is sorted only when its category changes.
- The title and the year come from the torrent's name. The year in "Loki - Season 2 (2023)" is the
  season's, so a new folder gets none; rename the torrent to "Loki (2021) S02" for `Loki (2021)`.
- What is not clear (several films in one torrent, no episode number) stays where it is.
  `/config/jellyfin-sort.log` says why. By hand: `jellyfin-sort.py --dry-run <hash>`, then without it.
