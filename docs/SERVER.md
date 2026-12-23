# BoltTorrent on a home server

[Back to the README](../README.md)

BoltTorrent without its window, for a computer that stays on: a NAS, a mini PC, a Raspberry Pi with a 64-bit system. You
manage it from a browser, from VueTorrent or a phone app, and Sonarr, Radarr and Prowlarr connect to it as to qBittorrent.

[With Docker](#with-docker) · [All of it behind a VPN](#all-of-it-behind-a-vpn) · [On Linux without Docker](#on-linux-without-docker) ·
[On Windows or a Mac](#on-windows-or-a-mac) · [The password](#the-password) · [From other devices](#from-other-devices) ·
[Behind a reverse proxy](#behind-a-reverse-proxy) · [Incoming peers](#incoming-peers) · [Options](#options) ·
[How much memory](#how-much-memory) · [What is different from the window](#what-is-different-from-the-window) ·
[When something goes wrong](#when-something-goes-wrong)

## With Docker

The image is `ghcr.io/piwqust/bolttorrent`, for x86-64 and 64-bit ARM.

1. Make a folder for it. The example [compose.yaml](../docker/compose.yaml) goes there, and its comments say what to change.
2. In that folder:

   ```sh
   curl -fLO https://raw.githubusercontent.com/Piwqust/BoltTorrent/main/docker/compose.yaml
   mkdir -p config downloads
   docker compose up -d
   docker compose logs bolttorrent
   ```

3. The log shows a password. Open `http://<address of the server>:8080` and sign in as `admin` with it.
4. Press **Set a password** at the top of the page. Until you do, every start makes another password.

`config` holds the torrent list and the settings: keep a copy of it. `downloads` is where downloads go. If your films and music
lie elsewhere, mount the folder above both, for example `/srv/media:/downloads`: files then move between them at once instead of being
copied.

**Whose files they are.** BoltTorrent runs as user 1000, which is the first user of most Linux systems, and both folders have to belong
to that user. For another one put your numbers (`id -u`, `id -g`) into `user: "1000:1000"`. `PUID` and `PGID`, known from other images, do
nothing here. `BOLTTORRENT_UMASK: "002"` lets your group change the files too.

**A new version:** `docker compose pull && docker compose up -d`. The log tells when one is out. Tags: `latest`, `2`, `2.8` and `2.8.0`.

**Without compose:**

```sh
docker run -d --name bolttorrent --restart unless-stopped \
  -p 8080:8080 -p 51413:51413 -p 51413:51413/udp \
  -v "$PWD/config:/config" -v "$PWD/downloads:/downloads" \
  ghcr.io/piwqust/bolttorrent
```

**What is in the image:** the program, the C library, certificates and time zones. There is no shell and no Python, so two things
need an image of your own: a program that runs when a download is done, and search plugins. The Internet Archive, Jackett and Prowlarr
work without them. Such an image, here with Python and curl:

```dockerfile
FROM debian:13-slim
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates tzdata python3 curl
COPY --from=ghcr.io/piwqust/bolttorrent /usr/bin/bolttorrent-server /usr/bin/
ENV BOLTTORRENT_DATA_DIR=/config BOLTTORRENT_DOWNLOAD_DIR=/downloads BOLTTORRENT_WEBUI_ADDRESS=* BOLTTORRENT_PEER_PORT=51413
USER 1000:1000
ENTRYPOINT ["bolttorrent-server"]
```

Save it as `Dockerfile` beside `compose.yaml` and write `build: .` there instead of `image: …`.

## All of it behind a VPN

[compose.vpn.yaml](../docker/compose.vpn.yaml) puts BoltTorrent into the network of [gluetun](https://github.com/qdm12/gluetun), a container
that is a VPN client. BoltTorrent then has no other way out: when the VPN drops, gluetun lets nothing through, and the torrents wait. The Web
UI's port is published by gluetun.

Two things to know:

- If gluetun is started again without Compose, BoltTorrent has lost its network. `docker compose -f compose.vpn.yaml restart bolttorrent` helps
- Peers can connect to you only if your VPN forwards a port. Give its number to both: `FIREWALL_VPN_INPUT_PORTS` and
  `BOLTTORRENT_PEER_PORT`

**Air**, BoltTorrent's own way to [seed through a VPN adapter](VPN.md), is for the window: the Web UI cannot add torrents to it. A list you
bring from the window can have such torrents. In a container Air then takes a VPN's tunnel (`tun0`, `wg0`) and nothing else. The
container's ordinary network, `eth0`, is refused under any name, because Air would go out through it without a VPN. If the
kernel does not let a container tie a connection to an adapter, Air does not start and says so in the log.

## On Linux without Docker

Download the server for [x86-64](https://github.com/Piwqust/BoltTorrent/releases/latest/download/bolttorrent-server-linux-x86_64.tar.gz) or
[64-bit ARM](https://github.com/Piwqust/BoltTorrent/releases/latest/download/bolttorrent-server-linux-arm64.tar.gz). It is one file, and it starts on
Debian 10, Ubuntu 20.04, RHEL 8 and everything newer, with no desktop and no other packages.

```sh
tar xzf bolttorrent-server-linux-x86_64.tar.gz
cd bolttorrent-server-*/
./bolttorrent-server
```

It prints a password and the address `http://127.0.0.1:8080/`. Ctrl+C stops it. The list and the settings are in
`~/.local/share/bolttorrent-server`.

**So that it starts with the computer,** install it as a service of systemd:

```sh
sudo install -m755 bolttorrent-server /usr/local/bin/
sudo install -m644 bolttorrent-server.service /etc/systemd/system/
sudo systemctl enable --now bolttorrent-server
journalctl -u bolttorrent-server
```

The service has a user of its own and keeps everything in `/var/lib/bolttorrent-server`, downloads included. To download into a folder of
yours, let it run as you: `sudo systemctl edit bolttorrent-server`, and write

```ini
[Service]
DynamicUser=no
User=ann
ReadWritePaths=/srv/media
Environment=BOLTTORRENT_DOWNLOAD_DIR=/srv/media/downloads
Environment=BOLTTORRENT_WEBUI_ADDRESS=*
```

The last line opens the Web UI to your network. For a folder in `/home` add `ProtectHome=no`.

A new version: put the new file over the old one, then `sudo systemctl restart bolttorrent-server`.

**With the window installed too.** `bolttorrent --server` is the same server inside the app. The window and the server have a list each. To
serve the window's list, quit the window and start `bolttorrent-server --config ~/.local/share/bolttorrent/config.toml`. Two of them never open one list.

## On Windows or a Mac

The app is the server too. In a terminal:

```powershell
& "$env:LOCALAPPDATA\Programs\BoltTorrent\bolttorrent.exe" --server          # Windows
```

```sh
/Applications/BoltTorrent.app/Contents/MacOS/bolttorrent --server            # Mac
```

The password and the address appear there. Ctrl+C in that terminal stops it, and so does **Shut down** in a program like VueTorrent. To start it
with the computer, on Windows make a task in Task Scheduler with this command and the trigger “At log on”. Switch off **Start with Windows** in
the window's settings only if both should serve one list.

If you want the window as well, you need no server: switch on the [Web UI](WEB-API.md#switch-on-the-web-ui) in it.

## The password

There is no default one. BoltTorrent takes it from the first of these it finds:

1. The one you set on the page, under **Settings**.
2. A file with one line, for a Docker secret: `BOLTTORRENT_WEBUI_PASSWORD_FILE`. It may be deleted after the first start.
3. The variable `BOLTTORRENT_WEBUI_PASSWORD`. Whoever may use Docker on that computer can read it.
4. Without any of them it makes one for this run and shows it in the log.

A password from a file or a variable counts when it is new or has changed. What you set on the page afterwards stays. BoltTorrent keeps
a hash of the password, never the password.

Forgot it? Put a new one into the file or the variable and start the server again.

## From other devices

The image answers every device that reaches the published port. The program without Docker answers only its own computer until you start
it with `BOLTTORRENT_WEBUI_ADDRESS=*`.

At home plain HTTP is fine. Do not forward port 8080 on your router: the password would travel unprotected over the internet. Use a VPN into your home
network, or a reverse proxy with HTTPS.

## Behind a reverse proxy

Tell BoltTorrent the proxy's address, then it believes what the proxy says about the visitor and HTTPS:

```yaml
environment:
  BOLTTORRENT_WEBUI_PROXY: "172.16.0.0/12"      # the networks Docker makes; or the address of your proxy
```

Without this line all visitors look like one, and after five wrong passwords everybody is locked out for an hour.

The proxy has to pass on the name in the browser's address bar. Caddy and Traefik do. nginx needs to be told:

```nginx
location / {
    proxy_pass http://127.0.0.1:8080;
    proxy_set_header Host $http_host;
    proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for;
    proxy_set_header X-Forwarded-Proto $scheme;
    client_max_body_size 100m;
}
```

**Under a path**, such as `https://home.example/torrents/`: let the proxy cut the path off, and open it with the slash at the end. In nginx that is
`location /torrents/ { proxy_pass http://127.0.0.1:8080/; … }`, in Caddy `handle_path /torrents/*`.

## Incoming peers

In the image peers come in on port 51413. Open it on your router for TCP and UDP and point it at the server: without it BoltTorrent still
downloads, but peers cannot find you, and seeding is slower. For another port change `BOLTTORRENT_PEER_PORT` and both lines under `ports`.
The number has to be the same inside and outside, because it is the one the trackers are told.

BoltTorrent cannot open the port on the router by itself from a container. Outside Docker it can (**Port forwarding** in the settings).

## Options

Each option of the program has a variable for compose files and services. The option wins.

| Variable | Option | |
| --- | --- | --- |
| `BOLTTORRENT_DATA_DIR` | `--data-dir` | Where the list and the settings are. The image: `/config` |
| `BOLTTORRENT_DOWNLOAD_DIR` | `--download-dir` | Where downloads go. The image: `/downloads` |
| `BOLTTORRENT_WEBUI_PASSWORD_FILE` | `--webui-password-file` | A file with [the password](#the-password) |
| `BOLTTORRENT_WEBUI_PASSWORD` | none | The password itself |
| `BOLTTORRENT_WEBUI_USERNAME` | `--webui-username` | `admin` unless you change it |
| `BOLTTORRENT_WEBUI_ADDRESS` | `--webui-address` | Which address answers: `*` for all, `127.0.0.1` for this computer |
| `BOLTTORRENT_WEBUI_PORT` | `--webui-port` | 8080, or any from 1024 up |
| `BOLTTORRENT_WEBUI_PROXY` | `--webui-proxy` | [The reverse proxy](#behind-a-reverse-proxy), an address or a network |
| `BOLTTORRENT_PEER_PORT` | `--peer-port` | [Incoming peers](#incoming-peers). The image: 51413, elsewhere a free port that stays the same |
| `BOLTTORRENT_UMASK` | `--umask` | Rights that new files do not get: `022`, `002` |
| `BOLTTORRENT_STOP_TIMEOUT` | `--stop-timeout` | The most seconds a stop takes, 7 |
| `TZ` | | Your time zone, for the speed schedule: `Europe/Berlin` |

An option works at the first start and when you change it. What you change on the page later stays, even though the old value still stands in your
compose file.

`--health` asks the running server whether it answers (exit code 0 or 1); the image checks itself with it. `--restore-list` is for a
[damaged list](#when-something-goes-wrong). `bolttorrent-server --help` has them all.

Everything else is in the Web UI, in a program like VueTorrent, or in `config.toml` in the data folder. A file `window.json` there comes from the
window's settings, and you can bring the settings of a window over: **Settings → General → Export** in the window, then `app/importSettings`
[in the WebAPI](WEB-API.md).

## How much memory

Measured on Linux with an x86-64 processor, after a few minutes of rest:

| | Memory |
| --- | --- |
| An empty list | 30 MB |
| 1000 torrents, all seeding | 130 MB |

While peers take files from you, up to 64 MB more hold what was read for them (`disk_cache` in the WebAPI changes that). `docker stats` can show
a larger number after a download: Linux counts files it keeps in memory for later, and gives that memory back when another
program needs it.

## What is different from the window

- Nothing is shown and nothing is asked. A finished download is told by [e-mail](FEATURES.md) if you set that up
- Deleted files are gone, there is no Recycle Bin in between
- The computer is not switched off after the downloads
- It does not update itself. The log says when a new version is out
- `docker stop`, `systemctl stop`, Ctrl+C and **Shut down** in the Web UI all save the list and tell the trackers that you leave. Docker kills
  a container after ten seconds, and BoltTorrent is done within seven. With hundreds of torrents give it longer: `BOLTTORRENT_STOP_TIMEOUT`, and
  `stop_grace_period` in the compose file a few seconds above it

## When something goes wrong

**“This server runs as user 1000:1000, and /config belongs to 0:0”.** Docker made the folder as root. `sudo chown -R 1000:1000 config downloads`,
then start it again.

**The page says that BoltTorrent refused it, or signing in fails behind a proxy.** The proxy does not pass on the `Host` header:
[Behind a reverse proxy](#behind-a-reverse-proxy).

**“Another BoltTorrent already uses this data folder”.** Two containers have one `config`, or the window is open on it. Each needs its own.

**“The torrent list is damaged”.** The disk was full or the power went off while it was written. Nothing was changed. If the message names a
good copy, start once with `--restore-list` (`docker compose run --rm bolttorrent --restore-list`, Ctrl+C when it runs). The damaged file is kept beside it.

**No peers connect to you.** [Incoming peers](#incoming-peers).
