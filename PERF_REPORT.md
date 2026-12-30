# Performance report

Measured on 2026-12-30 on an i7-13650HX laptop (Intel UHD + RTX 3050, NVIDIA 620.85.02), Pop!_OS 24.04,
COSMIC on Wayland, 120 Hz display, WebKitGTK 2.52.6. Release builds, 1-second refresh, about 650
processes. "Before" is the build with the launch fixes and nothing else. CPU is in % of **one** core; this
machine has 20.

## Result

| Metric | Before | After | Change |
|---|---|---|---|
| Interface loaded, default window | 819 ms | 265 ms | −68 % |
| Live data on screen, default window | 875 ms | 575 ms | −34 % |
| Live data on screen, maximized window | 770 ms | 722 ms | within the noise |
| Idle CPU in the background, CPU page ¹ | 12.7 % | 4.2 % | −67 % |
| Idle CPU in use, CPU page ¹ | 10.8 % | 10.0 % | −7 % |
| Idle CPU in use, Apps page ¹ | 9.6 % | 8.2 % | −15 % |
| Idle CPU of the Magpie collector | 4 % (CPU page), 8 % (Apps page) | same | none |
| Settings files written during 300 resize steps | 301 | 3 | −99 % |
| Program size (`respeek` + `respeek-magpie`) | 29.1 MB | 20.4 MB | −30 % |
| Memory at idle, all processes (PSS) | 422 MB | 418 MB | none |
| Peak memory, all processes (RSS) | 648 MB | 644 MB | none |

¹ Shell and web view together, without the collector.

Startup is the median of 10 starts with warm caches (12 for the maximized window). Idle CPU is the mean of
4 runs of 8 seconds in use, and the median of 2 in the background; the builds took turns. The Apps page
in the background varied too much between runs to give a number. A start with empty caches is slower,
about 1.6 s before these changes, because the GPU driver first has to fill its shader cache.

Read these as a comparison, not as fixed values. Later the same day, with another job keeping the CPU at
its 99 °C limit, the optimized build took about 390 ms to load the interface and 750 ms to show live data.

## The five biggest costs, and what was done

1. **Half a second lost at every start with a window that is not maximized.** The window opened before the
   page existed. WebKitGTK then waits for a first frame that can't come, on the main thread, until its
   500 ms timeout. *The window now opens when the page is ready, and after 3 seconds in any case.*
2. **Rolling digits, about 5 % of a core.** Each changed digit rolls for 520 ms, and during that time the
   whole window is redrawn at 120 Hz. *Digits still roll while you use the window. When another window has
   the focus, they just change.*
3. **Graphs measured the page on every update, about 1 % of a core.** Each graph created three observers,
   read its colours and forced a layout, every second. *The observers now live as long as the graph, and
   colours are read once per theme.*
4. **The settings file was written for every step of a window resize,** on the UI thread. *It is now
   saved once, with the next update.*
5. **30 % of the program files were debug symbols.** *Release builds are stripped.*

## Tried and dropped

| Idea | Result |
|---|---|
| Connect to the collector sooner than its fixed 150 ms wait | No gain. Magpie spends about 500 ms on its own setup, whenever the first request comes. |
| Create the window at its saved size | Slower with a maximized window: 300 → 820 ms. |
| Glide graphs in whole-pixel steps, or on a 30 Hz timer | As expensive as a normal glide. |
| Remove the soft edge on rolling digits | No measurable gain. |
| Turn off transparency | No measurable gain. |

## Found on the way: graphs don't glide

"Sliding graphs" is on by default, but has never had a visible effect. Every update created a new resize
observer, which fires once straight away, and that cancelled the glide one frame after it started: it was
running in 2 of 60 samples. The setting made no difference to CPU use either.

The cause is gone, but gliding for real costs about 5 % of a core (15 → 19.5 % in total), so graphs still
step once a second, as they always have. To turn gliding on, set `PLAY_SLIDE` to `true` in
`ui/src/components/Graph.tsx`.

## What is left

- **Magpie's setup, about 500 ms,** is now the largest part of the time to live data. Part of it is
  loading the NVIDIA driver. It is upstream code in `vendor/magpie`.
- **Magpie on the Apps page, 8 % of a core,** is the cost of reading every process in `/proc` each second.
- **Rolling digits while the window is in use.** Rolling for 260 ms instead of 520 would save about 3 % of
  a core, but changes the look.

## Measure it yourself

```bash
./scripts/perf.py target/release/respeek                     # one build
./scripts/perf.py old/respeek target/release/respeek         # compare two
./scripts/perf.py --background --starts 0 target/release/respeek
```

Single idle runs can be off by half when something else is busy, so compare several (`--idle-runs 4`).
