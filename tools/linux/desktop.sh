#!/bin/bash
# A Linux desktop that draws into memory, to look at BoltTorrent's window: nothing of it shows on anybody's screen.
# It starts the desktop, runs what is asked for in it, takes the pictures, and stops all it started.
#
#   desktop.sh pictures <out dir> <views file>    one picture a line: `name  --flag value …` (`bolttorrent --help`)
#   desktop.sh run <out dir> <script>             a script (a file, or the text itself) with the words below
#
#   --on tile      sway, the window fills the screen, as in Hyprland, sway, i3 (this one without a choice)
#        float     labwc, the windows lie free and draw their own frames, as in GNOME and KDE
#        server    sway, the frame is drawn by the desktop whatever the window asks for
#        x11       Xvfb with openbox
#   --sizes 1300x820,960x640    the window, one picture each (its size in `run` is the first)
#   --scale 1.25                of the screen
#   --tray                      a panel that shows tray icons (sway only)
#   --dark | --light            what the desktop's settings say (a small portal of our own answers)
#   --buttons 'close:minimize'  where its windows have their buttons, as GNOME writes it (with --dark or --light)
#   --bin <file>                bolttorrent (the debug build of this worktree)
#
# In a script: `app <flags…>` starts BoltTorrent (with a data folder of its own unless --demo or --config is there) and
# waits for its window, `shot <name>`, `move x y`, `click x y`, `double x y`, `right x y`, `drag x y x2 y2`,
# `key ctrl+o`, `write text`, `windows` (what the desktop has, one a line), `there` (is the window on the screen?),
# `gone` (waits until it is not), `turn` (dark into light and back), `pick <path>…` (what is chosen in the windows for files
# from now on; needs --dark or --light), `quit`. $APP is its PID, $BIN the program, $T a folder that goes away at the end.
#
# From Windows: tools/linux/wsl.sh 'tools/linux/desktop.sh --on float pictures /tmp/pics tools/linux/views.txt', then the
# pictures are in \\wsl.localhost\bolttorrent-linux\tmp\pics.
set -uo pipefail

on=tile sizes=1300x820 scale=1 tray= theme= buttons=
BIN=${CARGO_TARGET_DIR:-target}/debug/bolttorrent
while [ $# -gt 0 ]; do
    case $1 in
        --on) on=$2; shift ;;
        --sizes) sizes=$2; shift ;;
        --scale) scale=$2; shift ;;
        --bin) BIN=$2; shift ;;
        --tray) tray=1 ;;
        --dark) theme=dark ;;
        --light) theme=light ;;
        --buttons) buttons=$2; shift ;;
        -*) echo "desktop.sh: unknown option $1" >&2; exit 2 ;;
        *) break ;;
    esac
    shift
done
[ $# -eq 3 ] || { sed -n '2,30p' "$0" >&2; exit 2; }
what=$1 out=$2 text=$3
[ -x "$BIN" ] || { echo "desktop.sh: no program $BIN" >&2; exit 2; }
BIN=$(realpath "$BIN"); tools=$(cd "$(dirname "$0")" && pwd)
mkdir -p "$out"; out=$(realpath "$out")

# A session bus, a runtime folder and a home of its own: neither the user's services nor WSLg's display is in reach.
if [ -z "${BT_DESKTOP:-}" ]; then
    T=$(mktemp -d /tmp/bt-desktop.XXXXXX)
    trap 'rm -rf "$T"' EXIT
    mkdir -m 700 "$T/run"; mkdir -p "$T/home"
    [ ! -f "$text" ] || text=$(realpath "$text")
    alone=()
    if [ -d /tmp/.X11-unix ] && [ ! -k /tmp/.X11-unix ]; then
        # In WSL this folder is WSLg's and takes no other server: an empty one of our own lies over it, for this alone.
        alone=(sudo unshare -m bash -c 'mount -t tmpfs -o mode=1777 x /tmp/.X11-unix
            exec setpriv --reuid '"$(id -u) --regid $(id -g)"' --init-groups "$@"' _)
    fi
    "${alone[@]}" env -i PATH="$PATH" LANG="${BT_LANG:-C.UTF-8}" HOME="$T/home" USER="${USER:-bolt}" SHELL=/bin/bash T="$T" \
        XDG_RUNTIME_DIR="$T/run" XDG_CONFIG_HOME="$T/home/.config" XDG_DATA_HOME="$T/home/.local/share" \
        XDG_CACHE_HOME="$T/home/.cache" BT_DESKTOP=1 RUST_BACKTRACE=1 RUST_LOG="${RUST_LOG:-}" \
        LIBGL_ALWAYS_SOFTWARE=1 VK_DRIVER_FILES=/usr/share/vulkan/icd.d/lvp_icd.json \
        CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-}" \
        dbus-run-session -- bash "$0" --on "$on" --sizes "$sizes" --scale "$scale" --bin "$BIN" ${tray:+--tray} \
        ${theme:+--$theme} ${buttons:+--buttons "$buttons"} "$what" "$out" "$text" 2>/dev/null   # what the bus and its services say about themselves
    exit
fi
exec 2>&1

started=()
APP=
stop_all() {
    trap - EXIT
    [ -z "$APP" ] || kill "$APP" 2>/dev/null
    for pid in "${started[@]}"; do kill "$pid" 2>/dev/null; done
    sleep 0.3
    for pid in "${started[@]}"; do kill -9 "$pid" 2>/dev/null; done
}
trap stop_all EXIT
trap 'exit 1' INT TERM

until_so() { # until_so <tenths of a second> <command…>
    local n=$1; shift
    while [ "$n" -gt 0 ]; do "$@" >/dev/null 2>&1 && return 0; sleep 0.1; n=$((n - 1)); done
    return 1
}

first=${sizes%%,*}
W=${first%x*} H=${first#*x}
# The screen: as big as the window where it fills it, else with room around.
screen() { case $on in tile) echo "$1 $2" ;; *) echo "$(($1 + 120)) $(($2 + 120))" ;; esac; }
read -r SW SH <<< "$(screen "$W" "$H")"
real() { python3 -c "import sys; print(round(float(sys.argv[1]) * $scale))" "$1"; }

export BT_PICK=$T/pick
if [ -n "$theme" ]; then
    python3 "$tools/fake-portal.py" "$theme" "$buttons" >"$T/portal.log" 2>&1 & portal=$!; started+=($portal)
    until_so 50 busctl --user status org.freedesktop.portal.Desktop
fi
unset DISPLAY WAYLAND_DISPLAY
case $on in
    tile | server)
        {
            echo "output * mode --custom $(real "$SW")x$(real "$SH")@60Hz scale $scale position 0 0"
            echo "output * bg #3a4a5a solid_color"
            echo "default_border none"
            echo "focus_on_window_activation focus"
            echo "seat * hide_cursor 0"
            [ "$on" = tile ] || echo "for_window [app_id=\".*\"] floating enable, border normal"
            [ -z "$tray" ] || printf 'bar {\n position bottom\n tray_output *\n}\n'
        } > "$T/sway.conf"
        WLR_BACKENDS=headless WLR_RENDERER=pixman WLR_LIBINPUT_NO_DEVICES=1 \
            sway --config "$T/sway.conf" >"$T/desktop.log" 2>&1 & started+=($!)
        until_so 100 bash -c "ls $T/run/sway-ipc.*.sock $T/run/wayland-*.lock" || { cat "$T/desktop.log" >&2; exit 1; }
        SWAYSOCK=$(echo "$T"/run/sway-ipc.*.sock); export SWAYSOCK
        WAYLAND_DISPLAY=$(basename "$(ls "$T"/run/wayland-*.lock | head -1)" .lock); export WAYLAND_DISPLAY
        export XDG_SESSION_TYPE=wayland XDG_CURRENT_DESKTOP=sway
        ;;
    float)
        mkdir -p "$T/labwc"
        printf '<labwc_config><placement><policy>center</policy></placement></labwc_config>\n' > "$T/labwc/rc.xml"
        echo "swaybg -c '#3a4a5a' &" > "$T/labwc/autostart"
        WLR_BACKENDS=headless WLR_RENDERER=pixman WLR_LIBINPUT_NO_DEVICES=1 WLR_HEADLESS_OUTPUTS=1 \
            labwc -C "$T/labwc" >"$T/desktop.log" 2>&1 & started+=($!)
        until_so 100 bash -c "ls $T/run/wayland-*.lock" || { cat "$T/desktop.log" >&2; exit 1; }
        WAYLAND_DISPLAY=$(basename "$(ls "$T"/run/wayland-*.lock | head -1)" .lock); export WAYLAND_DISPLAY
        export XDG_SESSION_TYPE=wayland XDG_CURRENT_DESKTOP=labwc:wlroots
        until_so 50 wlr-randr --output HEADLESS-1 --custom-mode "$(real "$SW")x$(real "$SH")" --scale "$scale"
        ;;
    x11)
        Xvfb -displayfd 7 -screen 0 "$(real "$SW")x$(real "$SH")x24" -nolisten tcp -dpi "$(real 96)" >"$T/desktop.log" 2>&1 7>"$T/display" &
        started+=($!)
        until_so 100 test -s "$T/display" || { cat "$T/desktop.log" >&2; exit 1; }
        DISPLAY=:$(tr -d '\n' < "$T/display"); export DISPLAY XDG_SESSION_TYPE=x11 XDG_CURRENT_DESKTOP=openbox
        [ "$scale" = 1 ] || export GPUI_X11_SCALE_FACTOR=$scale
        openbox >"$T/openbox.log" 2>&1 & started+=($!)
        until_so 50 xprop -root _NET_SUPPORTING_WM_CHECK
        ;;
    *) echo "desktop.sh: --on tile, float, server or x11" >&2; exit 2 ;;
esac
if [ "$on" != x11 ]; then
    mkfifo "$T/mouse"
    python3 "$tools/pointer.py" "$SW" "$SH" < "$T/mouse" & started+=($!)
    exec 9> "$T/mouse"
    # A keyboard that stays: the first key of one that comes with it is lost, a window has to learn of the keyboard first. It
    # presses Shift once, or it has no layout, and GPUI ends the program over a keyboard without one.
    wtype -k Shift_L -s 86400000 & started+=($!)
fi

# --- the words of a script -------------------------------------------------------------------------------------------

windows() {
    case $on in
        tile | server)
            swaymsg -t get_tree | jq -r '.. | objects | select(.pid? != null and .type? != null)
                | "\(.app_id // .window_properties.class) \(.rect.width)x\(.rect.height)+\(.rect.x)+\(.rect.y) \(if .focused then "focused" else "-" end) \(if .visible then "visible" else "hidden" end) \(.border) \(.name)"' ;;
        x11)
            local id
            for id in $(xprop -root _NET_CLIENT_LIST | grep -oE '0x[0-9a-f]+'); do
                echo "$(xprop -id "$id" WM_CLASS _NET_WM_STATE _NET_WM_NAME | tr '\n' ' ') $(xwininfo -id "$id" | awk '/Absolute|Width|Height|Map State/ {printf "%s ", $NF}')"
            done ;;
        float)
            wlrctl toplevel list
            local state
            for state in maximized minimized activated fullscreen; do
                wlrctl toplevel find "state:$state" && echo "  one is $state"
            done ;;
    esac
}
there() { [[ $(windows) == *[Bb]olt[Tt]orrent* ]]; }
away() { ! there; }
gone() { until_so "${1:-50}" away; }
settle() { sleep "${1:-0.4}"; }
app() {
    local own=(--config "$T/data/config.toml")
    case " $* " in *" --demo "* | *" --config "*) own=() ;; esac
    if [ ${#own[@]} -gt 0 ] && [ ! -f "$T/data/config.toml" ]; then
        mkdir -p "$T/data" "$T/downloads"
        printf 'data_dir = "%s"\n' "$T/data" > "$T/data/config.toml"
        [ -f "$T/data/window.json" ] || echo '{"look":"tablo","lang":"en"}' > "$T/data/window.json"
    fi
    "$BIN" "${own[@]}" "$@" >"$T/app.log" 2>&1 & APP=$!
    until_so 300 there || { echo "desktop.sh: no window:" >&2; tail -20 "$T/app.log" >&2; return 1; }
    settle 2
}
quit() {
    [ -n "$APP" ] || return 0
    kill "$APP" 2>/dev/null; wait "$APP" 2>/dev/null; APP=
    until_so 50 bash -c "exit 0"
}
shot() {
    local to="$out/$1.png"
    case $on in
        x11) import -window root "$to" ;;
        *) grim "$to" ;;
    esac && echo "ok   $1"
}
move() {
    case $on in
        x11) xdotool mousemove "$(real "$1")" "$(real "$2")" ;;
        *) echo "move $1 $2" >&9 ;;
    esac
    settle 0.1
}
named=(- left middle right)
press() { case $on in x11) xdotool mousedown "$1" ;; *) echo "press ${named[$1]}" >&9 ;; esac; }
release() { case $on in x11) xdotool mouseup "$1" ;; *) echo "release ${named[$1]}" >&9 ;; esac; }
click() { move "$1" "$2"; press "${3:-1}"; settle 0.05; release "${3:-1}"; settle; }
double() { move "$1" "$2"; press 1; release 1; settle 0.06; press 1; release 1; settle; }
right() { click "$1" "$2" 3; }
drag() {
    move "$1" "$2"; press 1; settle 0.1
    local i
    for i in 1 2 3 4 5 6 7 8; do move $(($1 + ($3 - $1) * i / 8)) $(($2 + ($4 - $2) * i / 8)); done
    release 1; settle
}
key() {
    if [ "$on" = x11 ]; then xdotool key "$1"; settle; return; fi
    local parts mods=() i; IFS=+ read -ra parts <<< "$1"
    for ((i = 0; i < ${#parts[@]} - 1; i++)); do mods+=(-M "${parts[i]}"); done
    wtype "${mods[@]}" -k "${parts[-1]}"; settle
}
write() { if [ "$on" = x11 ]; then xdotool type "$1"; else wtype "$1"; fi; settle; }
pick() { [ $# -eq 0 ] && rm -f "$BT_PICK" || printf '%s\n' "$@" > "$BT_PICK"; }
turn() { kill -USR1 "$portal"; settle 1; }
# Another size of the screen (and of a window that fills it).
resize() {
    W=$1 H=$2; read -r SW SH <<< "$(screen "$W" "$H")"
    case $on in
        tile | server) swaymsg -q "output * mode --custom $(real "$SW")x$(real "$SH")@60Hz" ;;
        float) wlr-randr --output HEADLESS-1 --custom-mode "$(real "$SW")x$(real "$SH")" ;;
    esac
}

if [ "$what" = run ]; then
    if [ -f "$text" ]; then . "$text"; else eval "$text"; fi
    exit
fi

failed=0
while IFS= read -r line || [ -n "$line" ]; do
    case $line in "" | \#*) continue ;; esac
    name=${line%% *}; flags=${line#"$name"}
    for size in ${sizes//,/ }; do
        resize "${size%x*}" "${size#*x}"
        # shellcheck disable=SC2086 # the flags are words on purpose
        if app --demo --layout default --size "$size" $flags; then
            shot "$name-$size" || failed=1
        else
            echo "FAIL $name-$size"; failed=1
        fi
        quit
    done
done < "$text"
exit $failed
