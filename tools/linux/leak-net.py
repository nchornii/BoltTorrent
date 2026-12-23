"""A small Internet for leak-test.sh: an HTTP and a UDP tracker, a web server with a .torrent, a DHT node.

    leak-net.py <folder with two.torrent>
    leak-net.py refuse <command…>     runs it on a kernel that lets nobody tie a socket to an adapter

Each question is printed as a line: what it was and who asked. Addresses are those leak-test.sh gives this namespace.
"""
import ctypes, http.server, os, platform, socket, struct, sys, threading, urllib.parse

# The one that takes TCP. The other calls first: two that call each other over uTP at once both hang up.
PEER = socket.inet_aton("203.0.113.20") + struct.pack(">H", 6881)


def say(*words):
    print(*words, flush=True)


class Web(http.server.BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"

    def do_GET(self):
        who = self.client_address[0].removeprefix("::ffff:")
        url = urllib.parse.urlsplit(self.path)
        if url.path == "/announce":
            event = dict(urllib.parse.parse_qsl(url.query, encoding="latin-1")).get("event", "-")
            say("http announce", self.headers["Host"].split(":")[0], event, who)
            body = b"d8:intervali5e12:min intervali5e5:peers6:" + PEER + b"e"
        else:
            say("file", url.path, who)
            with open(os.path.join(sys.argv[1], "two.torrent"), "rb") as f:
                body = f.read()
        self.send_response(200)
        self.send_header("Content-Length", str(len(body)))
        self.send_header("Connection", "close")
        self.end_headers()
        self.wfile.write(body)
        self.close_connection = True

    def log_message(self, *_):
        pass


class Server(http.server.ThreadingHTTPServer):
    address_family = socket.AF_INET6

    def server_bind(self):
        self.socket.setsockopt(socket.IPPROTO_IPV6, socket.IPV6_V6ONLY, 0)
        super().server_bind()


def udp(address, answer):
    s = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
    s.bind(address)
    while True:
        data, who = s.recvfrom(2048)
        reply = answer(data, who[0])
        if reply:
            s.sendto(reply, who)


def tracker(data, who):  # BEP 15
    if len(data) < 16:
        return None
    action, tid = struct.unpack(">II", data[8:16])
    if action == 0:
        say("udp connect", who)
        return struct.pack(">IIQ", 0, tid, 42)
    if action == 1:
        say("udp announce", who)
        return struct.pack(">IIIII", 1, tid, 60, 1, 1) + PEER
    return None


def dht(data, who):  # BEP 5: the first node knows of one more, which is the one to ask for peers
    kind = next((k for k in (b"get_peers", b"find_node", b"announce_peer", b"ping") if b"1:q%d:%s" % (len(k), k) in data), None)
    if not kind:
        return None
    say("dht", kind.decode(), who)
    size, rest = data[data.rindex(b"1:t") + 3 :].split(b":", 1)
    tid = rest[: int(size)]
    node = b"another node of leak"
    nodes = node + socket.inet_aton("203.0.113.30") + struct.pack(">H", 6882)
    return b"d1:rd2:id20:%s5:nodes26:%s5:token2:oke1:t%d:%s1:y1:re" % (node, nodes, len(tid), tid)


def refuse(command):
    """As Linux before 5.7, or a container without NET_RAW: SO_BINDTODEVICE and SO_BINDTOIFINDEX end in EPERM."""
    setsockopt = {"x86_64": 54, "aarch64": 208}[platform.machine()]
    load, equal, answer = 0x20, 0x15, 0x06
    rules = [
        (load, 0, 0, 0), (equal, 0, 5, setsockopt),  # else let it pass
        (load, 0, 0, 24), (equal, 0, 3, socket.SOL_SOCKET),
        (load, 0, 0, 32), (equal, 2, 0, 25), (equal, 1, 0, 62),
        (answer, 0, 0, 0x7FFF0000), (answer, 0, 0, 0x00050000 | 1),
    ]
    code = ctypes.create_string_buffer(b"".join(struct.pack("HBBI", *r) for r in rules))
    program = struct.pack("HxxxxxxP", len(rules), ctypes.addressof(code))
    libc = ctypes.CDLL(None, use_errno=True)
    if libc.prctl(38, 1, 0, 0, 0) or libc.prctl(22, 2, program, 0, 0):  # no new rights, then the filter
        sys.exit("seccomp: " + os.strerror(ctypes.get_errno()))
    os.execvp(command[0], command)


if sys.argv[1] == "refuse":
    refuse(sys.argv[2:])
threading.Thread(target=udp, args=(("203.0.113.10", 6970), tracker), daemon=True).start()
for port in (6881, 6882):
    threading.Thread(target=udp, args=(("203.0.113.30", port), dht), daemon=True).start()
web = Server(("::", 6969), Web)
say("ready")
web.serve_forever()
