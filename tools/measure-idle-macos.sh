#!/usr/bin/env bash
# Measure a hidden daemon with its own home, socket and disabled shortcuts.
# Usage: tools/measure-idle-macos.sh [path/to/clipit] [seconds]
set -euo pipefail
bin=${1:-target/release/clipit}
seconds=${2:-60}
[[ -x "$bin" && "$seconds" =~ ^[1-9][0-9]*$ ]] || {
  echo 'Expected an executable and a positive integer duration in seconds' >&2
  exit 2
}
tmp=$(mktemp -d /tmp/clipit-idle.XXXXXXXX)
cleanup() {
  if [[ -n ${pid:-} ]]; then
    kill "$pid" 2>/dev/null || true
    wait "$pid" 2>/dev/null || true
  fi
  rm -rf -- "$tmp"
}
trap cleanup EXIT
# libproc counters are per process. CPU time is in Mach absolute time units.
cc -O2 -x c -o "$tmp/usage" - <<'C'
#include <libproc.h>
#include <mach/mach_time.h>
#include <stdio.h>
#include <stdlib.h>
#include <unistd.h>

int main(int argc, char **argv) {
    struct rusage_info_v4 a, b;
    mach_timebase_info_data_t t;
    mach_timebase_info(&t);
    int pid = atoi(argv[1]);
    if (proc_pid_rusage(pid, RUSAGE_INFO_V4, (rusage_info_t *)&a)) return 1;
    sleep(atoi(argv[2]));
    if (proc_pid_rusage(pid, RUSAGE_INFO_V4, (rusage_info_t *)&b)) return 1;
    double cpu = (b.ri_user_time - a.ri_user_time + b.ri_system_time - a.ri_system_time);
    printf("%s s, %llu interrupt wakeups, %.3f ms CPU, %.2f MiB footprint\n",
           argv[2], b.ri_interrupt_wkups - a.ri_interrupt_wkups,
           cpu * t.numer / t.denom / 1e6, b.ri_phys_footprint / 1048576.);
}
C
export HOME="$tmp" TMPDIR="$tmp" XDG_CONFIG_HOME="$tmp" XDG_DATA_HOME="$tmp/data"
export XDG_RUNTIME_DIR="$tmp" CLIPIT_INSTANCE="bench-$$" RUSTSHOT_INSTANCE="bench-$$"
mkdir "$tmp/clipit" "$tmp/rustshot"
cat > "$tmp/clipit/config.toml" <<'CFG'
show_tray = false
language = "en"
download_data = false
history = false
capture_hotkey = ""
quit_hotkey = ""
capture_full_hotkey = ""
capture_window_hotkey = ""
repeat_hotkey = ""
capture_text_hotkey = ""
read_qr_hotkey = ""
record_hotkey = ""
history_hotkey = ""
CFG
cp "$tmp/clipit/config.toml" "$tmp/rustshot/config.toml"
"$bin" config --check >/dev/null
"$bin" daemon --force &
pid=$!
sleep 3
"$tmp/usage" "$pid" "$seconds"
