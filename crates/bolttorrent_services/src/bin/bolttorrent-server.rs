//! BoltTorrent as a server: the engine, the services and the qBittorrent-compatible Web UI, with
//! no window and no GPUI (`bolttorrent_services::server_mode`, issue #35). A console program, so
//! it is what a container runs; `bolttorrent --server` is the same from the installed app.

fn main() {
    std::process::exit(bolttorrent_services::server_mode::main(std::env::args_os()));
}
