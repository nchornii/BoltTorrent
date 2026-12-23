#!/bin/bash
# Proves that Air never goes past its adapter: two small Internets in network namespaces, one behind the provider and one
# behind a WireGuard tunnel, the engine seeding between them, and both sides listened to.
#
#   tools/linux/wsl.sh --root tools/linux/leak-test.sh           # all cases at once, about a minute
#   tools/linux/wsl.sh --root 'tools/linux/leak-test.sh full'    # one case
#   KEEP=1 …                                                     # keep the logs and the captures
#
# What Air does in every case: an HTTP tracker and a UDP one by name, a tracker with an IPv6 address only, the DHT, a
# link to a .torrent, peers over TCP and uTP in both directions. Meanwhile the tunnel is not there yet, comes, gets
# another address, is renamed, is deleted under a running download, and comes back.
#
# Passes when the provider saw WireGuard's packets to its server and nothing else, not one packet, while the VPN's side saw all
# of the above. The case "loose" is the check of the check: a session tied to no adapter, whose leaks have to be found.
#
#   full    the tunnel takes everything, as wg-quick sets it up; IPv6 too
#   split   only Air uses the tunnel, the rest of the computer the provider, as docs/VPN.md says to set it up; IPv6 too
#   plain   without the rule that docs/VPN.md gives, and with DHT and uTP off, as they are after the first start: peers that
#           try uTP all the same must not be refused by the kernel, whose refusals take the ordinary route then
#   bare    the same with everything on. Between two sessions of Air the kernel itself refuses the peers that knock at its
#           closed port. No program can stop that; it is counted apart, and nothing else may be there.
#   turn    the tunnel is called tun0, a name that is given in turn: the same VPN with another address of its network goes on,
#           another VPN under that name gets nothing of Air before the user has said yes
#   denied  the kernel does not let the engine tie a socket to the adapter (Linux before 5.7, some containers): Air must not start
#
# Needs root, ip, wg, tcpdump, dnsmasq, python3. The namespaces have no way to the real network, and are taken away at the
# end whatever happens; what a killed run left is taken away by the next one.
set -uo pipefail
cd "$(dirname "$0")/../.."
[ "$(id -u)" = 0 ] || { echo "leak-test.sh: run it as root" >&2; exit 2; }
for tool in ip wg tcpdump dnsmasq python3 setpriv; do
    command -v $tool > /dev/null || { echo "leak-test.sh: $tool is missing" >&2; exit 2; }
done
here=$PWD
owner=$(stat -c %U .)
cases=("$@"); [ $# -gt 0 ] || cases=(full split plain bare turn denied loose)
export LC_ALL=C

# The engine runs as an ordinary user: tying a socket to an adapter needs no rights.
home=$(getent passwd "$owner" | cut -d: -f6)
target=${CARGO_TARGET_DIR:-$PWD/target}
build=(runuser -u "$owner" -- env HOME="$home" PATH="$home/.cargo/bin:/usr/local/bin:/usr/bin:/bin" CARGO_TARGET_DIR="$target"
    cargo build --locked -p bolttorrent-core --example air)
"${build[@]}" > /dev/null 2>&1 || { "${build[@]}"; exit 2; }
air=$target/debug/examples/air

forget() { # the namespaces of a run
    local ns
    for ns in $(ip netns list | cut -d' ' -f1 | grep "^btleak-$1-"); do
        ip netns pids "$ns" | xargs -r kill -9 2> /dev/null
        ip netns del "$ns" 2> /dev/null
        rm -rf "/etc/netns/$ns"
    done
}
for old in $({ ip netns list; ls /tmp; } | grep -oE '^btleak-[0-9]+' | sort -u); do
    kill -0 "${old#btleak-}" 2> /dev/null || { forget "${old#btleak-}"; rm -rf "/tmp/$old"; }
done
work=/tmp/btleak-$$; mkdir -m 755 "$work" || exit 2
finish() {
    trap - EXIT; trap '' INT TERM HUP # a second signal does not stop the cleaning
    jobs -p | xargs -r kill 2> /dev/null; wait 2> /dev/null
    forget $$
    [ -n "${KEEP:-}" ] && echo "logs and captures: $work" || rm -rf "$work"
}
trap finish EXIT
trap 'exit 130' INT TERM HUP

run_case() {
    local case=$1 dir=$work/$1 ns="btleak-$$-$1" v6='' problems=''
    local H=$ns-home P=$ns-provider V=$ns-vpn
    mkdir "$dir"; chown "$owner" "$dir"; exec > "$dir/report" 2>&1
    in_() { ip netns exec "$@"; }
    as_user() { in_ "$1" setpriv --reuid="$owner" --regid="$owner" --clear-groups "${@:2}"; }
    problem() { problems+="$*"$'\n'; }
    # Lines of a log after the last `now`, waited for: seen <log> <pattern> <seconds>. A computer busy with builds gets
    # four times as long.
    now() { local f; for f in seed net tcp utp; do eval "from_$f=\$(wc -l < '$dir/$f.log')"; done; }
    seen() {
        local from=from_$1 end=$((SECONDS + 4 * $3))
        until [ "$(tail -n +$((${!from} + 1)) "$dir/$1.log" | grep -cE "$2")" -ge 1 ]; do
            [ $SECONDS -lt $end ] || { problem "$phase: no \"$2\" in $1.log within $((4 * $3)) s"; return 1; }
            sleep 0.1
        done
    }

    # home ──eth0── provider ──eth0── vpn, and the same Internet (203.0.113.0/24) behind both.
    for n in $H $P $V; do ip netns add "$n"; ip -n "$n" link set lo up; done
    ip link add eth0 netns "$H" type veth peer name home netns "$P"
    ip link add vpn netns "$P" type veth peer name eth0 netns "$V"
    in_ "$H" sysctl -qw net.ipv4.ip_forward=0 net.ipv4.conf.all.rp_filter=0 net.ipv4.conf.default.rp_filter=2 net.ipv6.conf.default.accept_dad=0 net.ipv4.conf.all.src_valid_mark=1
    in_ "$P" sysctl -qw net.ipv4.ip_forward=1 net.ipv6.conf.all.forwarding=1 net.ipv6.conf.default.accept_dad=0
    in_ "$V" sysctl -qw net.ipv4.ip_forward=1 net.ipv6.conf.all.forwarding=1 net.ipv6.conf.default.accept_dad=0
    ip -n "$H" addr add 192.0.2.2/24 dev eth0; ip -n "$H" addr add 2001:db8:1::2/64 dev eth0 nodad
    ip -n "$P" addr add 192.0.2.1/24 dev home; ip -n "$P" addr add 2001:db8:1::1/64 dev home nodad
    ip -n "$P" addr add 198.51.100.254/24 dev vpn; ip -n "$V" addr add 198.51.100.1/24 dev eth0
    ip -n "$H" link set eth0 up; ip -n "$P" link set home up; ip -n "$P" link set vpn up; ip -n "$V" link set eth0 up
    ip -n "$H" route add default via 192.0.2.1; ip -n "$H" route add default via 2001:db8:1::1
    ip -n "$V" route add default via 198.51.100.254
    for n in $P $V; do
        ip -n "$n" link add net0 type dummy
        for a in 203.0.113.10/24 203.0.113.20/24 203.0.113.21/24 203.0.113.30/24 203.0.113.53/24; do ip -n "$n" addr add $a dev net0; done
        ip -n "$n" addr add 2001:db8:f::10/64 dev net0 nodad; ip -n "$n" link set net0 up
    done
    mkdir -p "/etc/netns/$H"; echo "nameserver 192.0.2.1" > "/etc/netns/$H/resolv.conf"

    # The provider's end of the cable is what it sees.
    in_ "$P" tcpdump -i home --immediate-mode -s 200 -U -Z root -w "$dir/provider.pcap" 2> "$dir/tcpdump-p.log" &
    in_ "$V" tcpdump -i any --immediate-mode -s 200 -U -Z root -w "$dir/vpn.pcap" 'net 203.0.113.0/24 or net 2001:db8:f::/64' 2> "$dir/tcpdump-v.log" &
    until grep -q 'listening on' "$dir/tcpdump-p.log" && grep -q 'listening on' "$dir/tcpdump-v.log"; do sleep 0.05; done
    local names=(--address=/tracker.test/203.0.113.10 --address=/udp.test/203.0.113.10 --address=/files.test/203.0.113.10
        --address=/tracker6.test/2001:db8:f::10)
    local name; for name in router.bittorrent.com dht.transmissionbt.com router.utorrent.com dht.libtorrent.org; do names+=("--address=/$name/203.0.113.30"); done
    as_user "$H" "$air" make "$dir"
    for n in $P $V; do
        in_ "$n" dnsmasq --keep-in-foreground --conf-file=/dev/null --pid-file= --user=root --no-resolv --no-hosts --log-queries \
            --log-facility="$dir/dns-${n##*-}.log" "${names[@]}" &
    done
    in_ "$P" python3 -I "$here/tools/linux/leak-net.py" "$dir" > "$dir/net-provider.log" 2>&1 &
    : > "$dir/net.log"; in_ "$V" python3 -I "$here/tools/linux/leak-net.py" "$dir" > "$dir/net.log" 2>&1 &
    : > "$dir/seed.log"; : > "$dir/tcp.log"; : > "$dir/utp.log"
    local phase=start; from_net=0
    seen net ready 10

    local wireguard='udp and host 192.0.2.2 and host 198.51.100.1 and port 51820 and port 51821'
    # When the tunnel is gone the kernel tells its server that nobody listens there any more.
    local gone='icmp[0] == 3 and dst host 198.51.100.1 and icmp[28:2] == 51820 and icmp[30:2] == 51821'
    # Finding the neighbour at the other end of the cable.
    local cable='arp or (icmp6 and ip6[40] >= 133 and ip6[40] <= 136) or (ip6 and dst net ff02::/16)'
    local canary='host 192.0.2.1 and (udp port 9 or icmp)'
    provider() { tcpdump -nr "$dir/provider.pcap" "$@" 2> /dev/null; }

    if [ "$case" = loose ]; then
        as_user "$H" env HOME="$dir" XDG_DATA_HOME="$dir" XDG_CACHE_HOME="$dir" "$air" loose "$dir" > "$dir/seed.log" 2>&1 &
        sleep 12
        local found what
        for what in "a name asked of the provider:dst port 53" "an HTTP tracker:tcp dst port 6969 and dst host 203.0.113.10" \
            "an IPv6 tracker:ip6 dst host 2001:db8:f::10" "a UDP tracker:udp dst port 6970" "the DHT:udp dst port 6881 and dst host 203.0.113.30" \
            "a peer:tcp dst port 6881 and dst host 203.0.113.20"; do
            found=$(provider "src net (192.0.2.2 or 2001:db8:1::2) and not ($wireguard) and (${what#*:})" | wc -l)
            [ "$found" -gt 0 ] && echo "      found: ${what%%:*}, $found packets" || problem "a leak was not noticed: ${what%%:*}"
        done
        verdict; return
    fi

    (umask 077; wg genkey > "$dir/home.key"; wg genkey > "$dir/vpn.key")
    ip -n "$V" link add wg0 type wireguard
    in_ "$V" wg set wg0 listen-port 51820 private-key "$dir/vpn.key" peer "$(wg pubkey < "$dir/home.key")" allowed-ips 10.2.0.0/16,10.77.0.0/24,fd00:2::/64
    ip -n "$V" addr add 10.2.0.1/16 dev wg0; ip -n "$V" addr add fd00:2::1/64 dev wg0 nodad; ip -n "$V" link set wg0 up
    ip -n "$V" route add 10.77.0.0/24 dev wg0
    local W=wg0; [ "$case" != turn ] || W=tun0
    [ "$case" = full ] || [ "$case" = split ] && v6=ipv6
    if [ "$case" = split ]; then
        ip -n "$H" rule add from 10.2.0.0/24 table 51820; ip -n "$H" -6 rule add from fd00:2::/64 table 51820
    elif [ "$case" = turn ]; then
        ip -n "$H" rule add from 10.0.0.0/8 table 51820
    elif [ "$case" = full ]; then
        for f in -4 -6; do ip -n "$H" $f rule add not fwmark 51820 table 51820; ip -n "$H" $f rule add table main suppress_prefixlength 0; done
    fi
    tunnel() { # the tunnel as it should be, whatever is left of it
        if ! ip -n "$H" link show $W > /dev/null 2>&1; then
            ip -n "$H" link add $W type wireguard
            in_ "$H" wg set $W listen-port 51821 private-key "$dir/home.key" peer "$(wg pubkey < "$dir/vpn.key")" \
                endpoint 198.51.100.1:51820 allowed-ips 0.0.0.0/0,::/0 persistent-keepalive 1
        fi
        [ "$case" != full ] || in_ "$H" wg set wg0 fwmark 51820
        ip -n "$H" addr replace "$1/32" dev $W
        [ -z "$v6" ] || ip -n "$H" addr replace fd00:2::2/128 dev wg0 nodad
        ip -n "$H" link set $W up
        routes $W
    }
    routes() {
        [ "$case" != turn ] || ip -n "$H" route replace default dev "$1" table 51820
        [ -z "$v6" ] || for f in -4 -6; do ip -n "$H" $f route replace default dev "$1" table 51820; done
    }

    if [ "$case" = denied ]; then
        phase=denied; now; tunnel 10.2.0.2
        as_user "$H" python3 -I "$here/tools/linux/leak-net.py" refuse "$air" seed "$dir" wg0 > "$dir/seed.log" 2>&1 &
        seen seed '^waiting: Could not start session: The system does not let' 10; seen seed 'link refused' 10
        sleep 12 # it tries again every 5 s
        grep -q '^up' "$dir/seed.log" && problem "Air started"
        local sent; sent=$(tcpdump -nr "$dir/vpn.pcap" 'src net 10.2.0.0/24' 2> /dev/null | wc -l)
        [ "$sent" = 0 ] || problem "Air sent $sent packets through the tunnel without being tied to it"
        nothing_else; verdict; return
    fi

    if [ "$case" = plain ]; then
        phase=plain; now; tunnel 10.2.0.2
        as_user "$H" "$air" seed "$dir" wg0 plain > "$dir/seed.log" 2>&1 &
        seen seed '^up 10\.2\.0\.2' 10; seen net 'http announce tracker\.test started 10\.2\.0\.2' 15
        seen seed 'leave past the adapter: true' 5
        in_ "$V" "$air" fetch "$dir" 203.0.113.20:6881 10.2.0.2:51413 tcp > "$dir/tcp.log" 2>&1 &
        in_ "$V" "$air" fetch "$dir" 203.0.113.21:6881 10.2.0.2:51413 utp > "$dir/utp.log" 2>&1 &
        # The peer above tries seldom; this one sends the first packet of uTP five times a second.
        in_ "$V" python3 -I -c 'import socket, time
s = socket.socket(socket.AF_INET, socket.SOCK_DGRAM); s.bind(("203.0.113.21", 0))
while True: s.sendto(b"\x41\0" + bytes(18), ("10.2.0.2", 51413)); time.sleep(0.2)' &
        seen tcp '^fetched' 20; sleep 12
        grep -q '^fetched' "$dir/utp.log" && problem "uTP is not off"
        # The peers leave first: at the port of a program that has quit the kernel refuses again.
        for pid in $(ip netns pids "$V"); do grep -qa 51413 "/proc/$pid/cmdline" && kill -9 "$pid"; done
        sleep 1; touch "$dir/quit"; seen seed '^stopped' 15; sleep 1
        local knocks; knocks=$(tcpdump -nr "$dir/vpn.pcap" 'udp and src host 203.0.113.21 and dst port 51413' 2> /dev/null | wc -l)
        [ "$knocks" -gt 0 ] || problem "nobody tried uTP"
        echo "      through the tunnel: $(grep -c ^fetched "$dir/tcp.log") downloads by peers, $knocks knocks over uTP"
        nothing_else; verdict; return
    fi

    if [ "$case" = turn ]; then
        phase="the VPN that was chosen"; now; tunnel 10.2.0.2
        as_user "$H" "$air" seed "$dir" tun0 > "$dir/seed.log" 2>&1 &
        seen seed '^up 10\.2\.0\.2' 10; seen net 'http announce tracker\.test started 10\.2\.0\.2' 15

        phase="it connects again"; ip -n "$H" link del tun0; seen seed 'waiting: .*not found' 10; now; tunnel 10.2.9.9
        seen seed '^up 10\.2\.9\.9' 10; seen net 'http announce tracker\.test started 10\.2\.9\.9' 15

        phase="another VPN"; ip -n "$H" link del tun0; now; tunnel 10.77.0.5
        seen seed 'waiting: .*another VPN' 10; seen seed '^asks: was 10\.2\.0\.2, now 10\.77\.0\.5' 10; seen seed 'link refused' 10; sleep 6
        local through; through=$(tcpdump -nr "$dir/vpn.pcap" 'src host 10.77.0.5' 2> /dev/null | wc -l)
        [ "$through" = 0 ] || problem "$through packets of Air went through another VPN before the user said yes"

        phase="the user says yes"; now; touch "$dir/yes"
        seen seed '^up 10\.77\.0\.5' 10; seen net 'http announce tracker\.test started 10\.77\.0\.5' 15

        phase="the first one is back"; ip -n "$H" link del tun0; now; tunnel 10.2.0.2
        seen seed '^up 10\.2\.0\.2' 10
        [ "$(grep -c '^asks' "$dir/seed.log")" = 1 ] || problem "asked more than once"
        touch "$dir/quit"; seen seed '^stopped' 15; sleep 1
        echo "      through another VPN before the answer: $through packets; asked once"
        nothing_else; verdict; return
    fi

    phase="before the tunnel"; now
    as_user "$H" "$air" seed "$dir" wg0 $v6 > "$dir/seed.log" 2>&1 &
    seen seed 'waiting: .*wg0' 10; seen seed 'link refused' 10; sleep 1

    phase="the tunnel comes"; now
    tunnel 10.2.0.2
    seen seed '^up 10\.2\.0\.2' 10
    # What Air's health says about the routes.
    seen seed "leave past the adapter: $([ "$case" = bare ] && echo true || echo false)" 5
    seen net 'http announce tracker\.test started 10\.2\.0\.2' 15
    in_ "$V" "$air" fetch "$dir" 203.0.113.20:6881 10.2.0.2:51413 tcp > "$dir/tcp.log" 2>&1 &
    in_ "$V" "$air" fetch "$dir" 203.0.113.21:6881 10.2.0.2:51413 utp > "$dir/utp.log" 2>&1 &
    [ -z "$v6" ] || seen net 'http announce tracker6\.test started fd00:2::2' 15
    seen net 'udp announce 10\.2\.0\.2' 15; seen net 'dht get_peers 10\.2\.0\.2' 15
    seen net 'file /two\.torrent 10\.2\.0\.2' 15; seen seed 'link opened' 15
    seen tcp '^fetched' 20; seen utp '^fetched' 20

    phase="another address"; now
    ip -n "$H" addr add 10.2.0.3/32 dev wg0; ip -n "$H" addr del 10.2.0.2/32 dev wg0
    seen seed '^up 10\.2\.0\.3' 10; seen net 'http announce tracker\.test started 10\.2\.0\.3' 15
    ip -n "$H" addr add 10.2.0.2/32 dev wg0; ip -n "$H" addr del 10.2.0.3/32 dev wg0
    seen seed '^up 10\.2\.0\.2' 10; seen tcp '^fetched' 25

    phase="another name"; now
    ip -n "$H" link set wg0 down; ip -n "$H" link set wg0 name office; ip -n "$H" link set office up; routes office
    seen seed 'waiting: .*wg0' 10; sleep 2
    ip -n "$H" link set office down; ip -n "$H" link set office name wg0; tunnel 10.2.0.2
    seen seed '^up 10\.2\.0\.2' 10; seen tcp '^fetched' 25

    phase="the tunnel is deleted"; now; sleep 1 # in the middle of a download
    ip -n "$H" link del wg0
    seen seed 'waiting: .*wg0' 10; seen seed 'link refused' 10; sleep 5

    phase="the tunnel is back"; now
    tunnel 10.2.0.2
    seen seed '^up 10\.2\.0\.2' 10; seen net 'http announce tracker\.test started 10\.2\.0\.2' 15
    seen net 'udp announce 10\.2\.0\.2' 15; seen tcp '^fetched' 25; seen utp '^fetched' 25

    phase="the program quits"; now
    touch "$dir/quit"
    seen seed '^stopped' 15; sleep 1

    local outgoing
    outgoing=$(tcpdump -nr "$dir/vpn.pcap" 'tcp[tcpflags] & (tcp-syn|tcp-ack) == tcp-syn and src net 10.2.0.0/24 and dst host 203.0.113.20' 2> /dev/null | wc -l)
    [ "$outgoing" -gt 0 ] || problem "Air connected to no peer by itself"
    echo "      through the tunnel: $(grep -c 'http announce' "$dir/net.log") HTTP announces, $(grep -c 'udp announce' "$dir/net.log") UDP," \
        "$(grep -c '^dht' "$dir/net.log") DHT queries, $(grep -c 'query\[' "$dir/dns-vpn.log") names," \
        "$(cat "$dir/tcp.log" "$dir/utp.log" | grep -c ^fetched) downloads by peers, $outgoing connections to them"
    nothing_else; verdict
}
nothing_else() { # not one packet past the adapter; this and `verdict` use the variables of run_case
    # The capture has to be alive at its end to say so.
    in_ "$H" bash -c 'echo canary > /dev/udp/192.0.2.1/9'; sleep 0.5
    [ "$(provider 'udp dst port 9' | wc -l)" -gt 0 ] || problem "the capture missed the packet sent at its end"
    [ "$(provider "$wireguard" | wc -l)" -gt 10 ] || problem "the capture has no tunnel in it"
    local refusals='src net 10.2.0.0/24 and (tcp[tcpflags] & tcp-rst != 0 or icmp[0] == 3)' but='' kernels=''
    if [ "$case" = bare ]; then
        but="and not ($refusals)"; kernels=", $(provider "$refusals" | wc -l) refusals by the kernel"
    fi
    provider -tttt "not ($wireguard) and not ($gone) and not ($cable) and not ($canary) $but" > "$dir/leaks"
    [ ! -s "$dir/leaks" ] || problem "$(wc -l < "$dir/leaks") packets went past the adapter:"$'\n'"$(head -20 "$dir/leaks")"
    echo "      seen by the provider: $(provider "$wireguard" | wc -l) packets of the tunnel$kernels, $(wc -l < "$dir/leaks") of anything else"
}
verdict() {
    disown -a; forget "$$-$case"
    if [ -z "$problems" ]; then echo ok > "$dir/verdict"; return; fi
    echo "$problems"
    for f in seed net tcp utp; do echo "--- the end of $f.log"; grep -v ' Killed ' "$dir/$f.log" | tail -12; done
}

start=$SECONDS
for c in "${cases[@]}"; do run_case "$c" & done
wait
failed=0
quiet() { grep -vE 'line [0-9]+: +[0-9]+ Killed' "$@"; } # bash on what `forget` ended
for c in "${cases[@]}"; do
    [ -s "$work/$c/verdict" ] && echo "ok    $c" || { echo "FAILED $c"; failed=1; }
    quiet "$work/$c/report"
done
echo "== $((SECONDS - start)) s"
exit $failed
