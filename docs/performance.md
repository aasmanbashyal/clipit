# macOS measurements

Compared with [the last Rustshot build in this repository](https://github.com/aasmanbashyal/clipit/commit/1e83b68ece7603d6a1ccb3dc68196a5f10b7036a)
on one Apple M6 Mac running macOS 27.3.1, using Rust 1.101.0 and the
release profile. These numbers describe specific workloads on this machine.

## Dragging on a 4K display

| Work per pointer move | Rustshot | Clipit | Speedup |
| --- | ---: | ---: | ---: |
| Select a region | 6.759 ms | 0.186 ms | 36.3× |
| Select with magnifier | 6.934 ms | 0.636 ms | 10.9× |
| Draw a numbered box | 8.081 ms | 0.302 ms | 26.8× |

The benchmark drives 120 moves over a synthetic 3840 × 2160 desktop after
a warm-up frame. Each number is the median of five run medians, alternating
which version ran first. Both versions submitted frames to offscreen Core
Animation layers using their own renderer. The older build used the same
test driver adapted to its full-frame presenter. The timer covers input
handling, drawing and layer updates. It excludes screen acquisition,
WindowServer compositing and display latency.

Clipit keeps the unchanged tiles. Separate pixel comparisons check
partial repaints against full renders, including edits, effects and undo.

## Idle daemon

| Per 60 seconds | Rustshot | Clipit |
| --- | ---: | ---: |
| Interrupt wakeups | 399 | 6 |
| Process CPU time | 108.61 ms | 1.50 ms |
| Final physical footprint | 9.44 MiB | 9.28 MiB |

Medians of three paired runs after three seconds of warm-up. The daemon
used an isolated configuration with the tray, shortcuts, history and
downloads off. AppKit can sleep until there is work to do. These counters
do not measure energy consumption or battery life.

## Repeat locally

```sh
cargo test --release --locked --bin clipit perf_mac_overlay_bench -- --ignored --nocapture
cargo build --release --locked
tools/measure-idle-macos.sh target/release/clipit 60
```

The [idle script](../tools/measure-idle-macos.sh) also accepts the path
to a previous Rustshot binary. It stops only the daemon it starts.
