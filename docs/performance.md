# macOS measurements

[Clipit d242d05](https://github.com/aasmanbashyal/clipit/commit/d242d054e0f8e72d5e959d8c5fe679a5bd25bb0f)
was compared with [the last Rustshot build in this repository](https://github.com/aasmanbashyal/clipit/commit/1e83b68ece7603d6a1ccb3dc68196a5f10b7036a)
on one Apple M6 Mac running macOS 27.3.1, using Rust 1.101.0 and the
release profile. These numbers describe specific workloads on this machine.

## Dragging on a 4K display

| Work per pointer move | Rustshot | Clipit | Speedup |
| --- | ---: | ---: | ---: |
| Select a region | 6.653 ms | 0.193 ms | 34.4× |
| Select with magnifier | 6.846 ms | 0.634 ms | 10.8× |
| Draw a numbered box | 7.967 ms | 0.363 ms | 22.0× |

The benchmark drives 120 moves over a synthetic 3840 × 2160 desktop after
a warm-up frame. Each number is the median of five run medians, alternating
which version ran first. Both versions submitted frames to offscreen Core
Animation layers using their own renderer. The older build used the same
test driver adapted to its full-frame presenter. The timer covers input
handling, drawing and layer updates. It excludes screen acquisition,
WindowServer compositing and display latency.

Clipit keeps the unchanged tiles. Separate pixel comparisons check
partial repaints against full renders, including edits, effects and undo.

## Right-side toolbar

| Work per interaction | First frosted prototype | Clipit | Speedup |
| --- | ---: | ---: | ---: |
| Move between tools | 3.330 ms | 0.122 ms | 27.4× |
| Select another tool | 3.653 ms | 0.253 ms | 14.4× |

Rustshot had no right-side toolbar. This comparison uses an earlier
local Clipit prototype that redrew the frosted panels for each change.
Clipit now caches those backgrounds for the current capture and repaints
the affected controls. The cache holds up to 1 MiB.

At 2× scale on the same synthetic 4K desktop, the benchmark cycles through
the numbered rectangle, arrow and pen for six warm-up interactions and
120 measured interactions. Each tool change includes a pointer move and a
click. The timing boundaries and five-run method are the same as above.
Ratios use unrounded timings.

## Idle daemon

| Per 60 seconds | Rustshot | Clipit |
| --- | ---: | ---: |
| Interrupt wakeups | 400 | 6 |
| Process CPU time | 89.49 ms | 1.16 ms |
| Final physical footprint | 9.30 MiB | 9.09 MiB |

Medians of three paired runs after three seconds of warm-up. The daemon
used an isolated configuration with the tray, shortcuts, history and
downloads off. AppKit can sleep until there is work to do. These counters
do not measure energy consumption or battery life.

## Executable size

The unpackaged Apple Silicon release binary grew from 1,596,176 to
1,763,136 bytes (+10.5%). The new build includes the Settings window
on macOS and the new capture controls.

## Repeat locally

```sh
cargo test --release --locked --bin clipit perf_mac_overlay_bench -- --ignored --nocapture
cargo test --release --locked --bin clipit perf_mac_rail_bench -- --ignored --nocapture
cargo build --release --locked
tools/measure-idle-macos.sh target/release/clipit 60
```

The [idle script](../tools/measure-idle-macos.sh) also accepts the path
to a previous Rustshot binary. It stops only the daemon it starts.
