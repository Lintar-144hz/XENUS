#!/usr/bin/env bash
# Regression test for black flicker during native Video Player playback.
# Requires Xvfb, xdotool, xprop, ImageMagick (import/identify) and ffmpeg.
set -u
ROOT=$(cd "$(dirname "$0")/.." && pwd)
BIN="$ROOT/xenus"
ITER=${1:-3}
DPY=":99"
WORK=$(mktemp -d /tmp/opencode/xenus-flicker-test.XXXXXX)
HOME_DIR="$WORK/home"
XVFB_PID=""
XPID=""
FAIL=0

cleanup() {
    [ -n "$XPID" ] && kill "$XPID" 2>/dev/null
    [ -n "$XVFB_PID" ] && kill "$XVFB_PID" 2>/dev/null
    wait 2>/dev/null
    rm -rf "$WORK"
}
trap cleanup EXIT INT TERM

fail() { FAIL=$((FAIL + 1)); printf 'FAIL: %s\n' "$*"; }
pass() { printf 'PASS: %s\n' "$*"; }

mkdir -p "$HOME_DIR/Desktop" "$HOME_DIR/.local/share/xenus"
export HOME="$HOME_DIR"

ffmpeg -loglevel error -y -f lavfi \
    -i testsrc2=size=320x180:rate=25 -t 12 -an \
    -c:v mpeg4 -pix_fmt yuv420p "$HOME_DIR/Desktop/flicker.mp4" || exit 2
cat > "$HOME_DIR/.local/share/xenus/desktop.layout" <<EOF
160 160 $HOME_DIR/Desktop/flicker.mp4
EOF

Xvfb "$DPY" -screen 0 1024x768x24 >"$WORK/xvfb.log" 2>&1 &
XVFB_PID=$!
for _ in $(seq 1 40); do
    DISPLAY="$DPY" xdpyinfo >/dev/null 2>&1 && break
    sleep 0.1
done
DISPLAY="$DPY" xdpyinfo >/dev/null 2>&1 || { echo "Xvfb failed"; exit 2; }

DISPLAY="$DPY" PULSE_SERVER=unix:/tmp/xenus-no-pulse "$BIN" \
    >"$WORK/xenus.log" 2>&1 &
XPID=$!
sleep 1.0
kill -0 "$XPID" 2>/dev/null || { echo "xenus failed to start"; exit 2; }

task_ids() {
    DISPLAY="$DPY" xprop -root _XENUS_TASK_LIST 2>/dev/null \
        | grep -o '0x[0-9a-fA-F]\+' | tr '\n' ' '
}
new_id_after() {
    local before="$1" t
    for _ in $(seq 1 60); do
        for t in $(task_ids); do
            case " $before " in *" $t "*) ;; *) echo "$t"; return 0;; esac
        done
        sleep 0.1
    done
    return 1
}
wait_gone() {
    local id="$1" t
    for _ in $(seq 1 60); do
        local found=0
        for t in $(task_ids); do [ "$t" = "$id" ] && found=1; done
        [ "$found" -eq 0 ] && return 0
        sleep 0.1
    done
    return 1
}
video_child() {
    ps -eo pid=,ppid=,args= \
        | awk -v p="$XPID" '$2==p && /ffmpeg/ {print $1; exit}'
}
capture_black_frames() {
    local label="$1"
    local seconds="$2"
    local log="$WORK/capture-$label.log"
    local count
    if ! ffmpeg -loglevel info -hide_banner -nostats -y \
        -f x11grab -video_size 1024x768 -framerate 60 -i "$DPY" \
        -t "$seconds" \
        -vf "crop=800:480:112:130,blackframe=amount=85:threshold=32" \
        -f null - 2>"$log"; then
        echo "999"
        return 0
    fi
    count=$(grep -c 'pblack' "$log" 2>/dev/null || true)
    echo "${count:-0}"
}

# Verify the window has actually presented a decoded frame before sampling.
wait_presented() {
    local win="$1" colors=0
    for _ in $(seq 1 100); do
        [ -n "$(video_child)" ] || { sleep 0.1; continue; }
        import -display "$DPY" -window "$win" "$WORK/ready.png" 2>/dev/null
        colors=$(identify -format '%k' "$WORK/ready.png" 2>/dev/null || echo 0)
        [ "${colors:-0}" -gt 400 ] && return 0
        sleep 0.1
    done
    return 1
}

for iter in $(seq 1 "$ITER"); do
    before=$(task_ids)
    DISPLAY="$DPY" xdotool mousemove 206 198
    sleep 0.05
    DISPLAY="$DPY" xdotool click --repeat 2 --delay 100 1
    sleep 0.3
    WIN=$(new_id_after "$before") || { fail "iteration $iter: Video Player window"; continue; }
    if ! wait_presented "$WIN"; then
        fail "iteration $iter: no presented video frame"
        DISPLAY="$DPY" xdotool key Escape
        wait_gone "$WIN" || true
        continue
    fi

    n=$(capture_black_frames "${iter}-play" 2.5)
    if [ "${n:-0}" -eq 0 ]; then
        pass "iteration $iter: playback produced no black frames"
    else
        fail "iteration $iter: playback produced $n black frames"
    fi

    # Maximize (configure + resize/expose path), then restore.
    DISPLAY="$DPY" xdotool key f
    sleep 0.4
    n=$(capture_black_frames "${iter}-max" 1.2)
    if [ "${n:-0}" -eq 0 ]; then
        pass "iteration $iter: maximize/resize produced no black frames"
    else
        fail "iteration $iter: maximize/resize produced $n black frames"
    fi
    DISPLAY="$DPY" xdotool key f
    sleep 0.3

    # External configure event: resize without going through maximize.
    DISPLAY="$DPY" xdotool windowsize "$WIN" 920 620
    sleep 0.4
    n=$(capture_black_frames "${iter}-resize" 0.8)
    if [ "${n:-0}" -eq 0 ]; then
        pass "iteration $iter: ConfigureNotify resize produced no black frames"
    else
        fail "iteration $iter: ConfigureNotify resize produced $n black frames"
    fi
    DISPLAY="$DPY" xdotool windowsize "$WIN" 960 640
    sleep 0.3

    # Pause/resume must not flash the cleared surface either.
    DISPLAY="$DPY" xdotool key space
    sleep 0.2
    DISPLAY="$DPY" xdotool key space
    sleep 0.2
    n=$(capture_black_frames "${iter}-resume" 1.2)
    if [ "${n:-0}" -eq 0 ]; then
        pass "iteration $iter: pause/resume produced no black frames"
    else
        fail "iteration $iter: pause/resume produced $n black frames"
    fi

    DISPLAY="$DPY" xdotool key Escape
    if wait_gone "$WIN"; then
        pass "iteration $iter: window closed"
    else
        fail "iteration $iter: window did not close"
    fi
done

# No lingering child before shutdown.
sleep 0.2
LEFT=$(ps -eo pid=,ppid=,args= \
    | awk -v p="$XPID" '$2==p && /ffmpeg/ {print $1}' | tr '\n' ' ')
if [ -z "$LEFT" ]; then
    pass "no lingering ffmpeg children"
else
    fail "lingering ffmpeg children: $LEFT"
fi
if grep -q 'X error:' "$WORK/xenus.log"; then
    fail "X errors in log: $(grep -m 1 'X error:' "$WORK/xenus.log")"
else
    pass "no X errors during playback/resize"
fi

kill "$XPID" 2>/dev/null
for _ in $(seq 1 30); do kill -0 "$XPID" 2>/dev/null || break; sleep 0.1; done
if kill -0 "$XPID" 2>/dev/null; then
    fail "xenus did not exit on SIGTERM"
else
    pass "xenus exited cleanly on SIGTERM"
fi
XPID=""

if [ "$FAIL" -ne 0 ]; then
    echo "--- xenus log ---"
    tail -n 60 "$WORK/xenus.log"
    echo "$FAIL failure(s)"
    exit 1
fi
echo "media_video_flicker_test: all checks passed ($ITER iterations)"
