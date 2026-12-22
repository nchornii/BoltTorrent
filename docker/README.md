# BoltTorrent on a server

The engine on a server, and the app's own window in a browser: the same one as on Windows and
macOS, drawn by the browser's graphics (WebGPU, else WebGL2). The image holds no VPN: only the
ordinary downloads (Intake) work in it, Air stays off.

```sh
cd docker
mkdir -p config downloads
docker compose up -d --build     # the first build takes a while
docker logs bolttorrent          # the made-up password of the user `admin`
```

Then open `http://<server>:8080` and sign in. The first visit loads the window (about 7 MB over
HTTPS, 10 MB over plain HTTP); after that the browser keeps it.

- Drop .torrent files on the page, or paste links with Ctrl+V (⌘V on a Mac).
- Folders are chosen on the server; "Save .torrent" and exports come as the browser's downloads.
- What has no meaning in a browser is not there or says so: the tray, the mini window, panels in
  windows of their own, "Open folder" and "Play".
- The look, the theme and the layout are kept on the server, one set for all browsers.
- The small page without graphics is at `/simple/`. qBittorrent's Web API works as before, for
  Sonarr, Radarr and phone apps. With an alternative Web UI switched on, the window is at
  `/window/`.

Compose settings are in `compose.yaml`:

| Variable | Default | |
|---|---|---|
| `PUID`, `PGID` | 1000 | whose the files are; `/downloads` must be writable for them |
| `UMASK` | 022 | |
| `TZ` | Etc/UTC | time zone of the log and the schedule |
| `WEBUI_PORT` | 8080 | the same number inside and outside the container |
| `WEBUI_USERNAME`, `WEBUI_PASSWORD` | `admin`, made up | given here, they win at every start |
| `TORRENTING_PORT` | 6881 | the port for peers: TCP, and UDP once uTP is on |

- `/config/bolttorrent` holds the settings, the list of torrents and `secret.key`, which opens the
  saved mail and DynDNS passwords. Back it up whole.
- `/downloads` is where downloads go until the settings name another folder. A folder outside the
  two volumes is lost with the container.
- "Remove with files" deletes at once: there is no Recycle Bin.
- The port for peers has to be forwarded on the router to the server by hand: UPnP does not get
  out of Docker's network.
- An update is a new image: `git pull && docker compose up -d --build`.
- The Web UI talks plain HTTP. Beyond the home network put it behind a reverse proxy with HTTPS;
  let the proxy wait at least 30 seconds for an answer (the window asks for news that way).
