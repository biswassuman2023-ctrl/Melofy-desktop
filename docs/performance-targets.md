# 02. Melofy performance targets

**Status: proposal.** These are goals, not predictions, and nothing has been built. Phase 1a tests whether they are realistic.

## Principles

1. **Measure private memory first.** The working set shown by Task Manager can be reduced for a moment without using less memory. We report both.
2. **Every number has a condition**: which screen, which library, which computer.
3. **Median of five runs**, and the slowest one is recorded too.
4. **Targets are for release builds** with symbols removed.
5. **A target may change** when measurement shows a reason. The change and its reason are recorded.

## Reference conditions

| Item | Value |
|---|---|
| Main computer | The one in the [brief](phase-1-brief.md#test-computer) |
| Low-end computer | **Still needed:** 2 to 4 cores, integrated graphics, 8 GB of memory |
| Window | 1280×800 at 100% scale |
| Library | 50,000 generated songs, 4,000 albums |
| Audio | FLAC, 44.1 kHz, 16 bit, local file |
| Power | Mains, balanced plan |

## Budgets

### Time

| Action | Target | Limit |
|---|---|---|
| Start to first useful window, warm | 400 ms | 600 ms |
| Start, first time after boot | 1.2 s | 2 s |
| Play a local song until sound | 80 ms | 150 ms |
| Next song, prepared | 0 ms gap | 0 ms gap |
| Seek in a local file | 50 ms | 120 ms |
| Search in 50,000 songs, per key | 30 ms | 60 ms |
| Open an album | 1 frame | 50 ms |
| Scan of 10,000 songs on SSD | 60 s | 120 s |

### Memory

| State | Private memory, target | Limit |
|---|---|---|
| Idle, album list | 90 MB | 110 MB |
| Playing, Stage as column | 110 MB | 140 MB |
| Playing, full Stage with lyrics | 130 MB | 170 MB |
| Hidden in the tray, playing | 80 MB | 110 MB |
| Growth after 8 hours and 200 songs | 5 MB | 15 MB |

A very simple window already needed 66 MB (egui) to 81 MB (Slint) in the [framework test](framework-and-libraries.md#framework-probes). The idle target is therefore demanding.

Shared graphics driver memory inside the process depends strongly on the driver. Report it separately where possible.

### Processor, as a share of one core

| State | Target | Limit |
|---|---|---|
| Idle, nothing playing | 0.1% | 0.2% |
| Playing, window hidden | 0.7% | 1.5% |
| Playing, window visible, no lyrics | 2% | 4% |
| Playing, full Stage with lyrics at 60 fps | 8% | 15% |
| Scanning | At most half of the cores, at low priority | |

### Drawing

| State | Target |
|---|---|
| Nothing moves | 0 frames |
| Playing, lyrics closed | At most 4 frames per second, small area |
| Atmosphere | At most 15 frames per second |
| Lyrics, scrolling | Refresh rate of the display, 99% of frames in time |

### Size and other values

| Item | Target | Limit |
|---|---|---|
| Installer download | 15 MB | 25 MB |
| Installed | 45 MB | 70 MB |
| Threads, idle | 20 | 30 |
| Processes | 1 | 1 |
| Wake-ups while idle | Below 5 per second | 15 |
| Network use without a server | 0, apart from one update check a day | |

### Audio quality of service

| Item | Target |
|---|---|
| Drop-outs in 8 hours, with the processor fully loaded by another program | 0 |
| Allocations or locks in the callback | 0 |
| Gapless joint | Exact to the sample |
| Loudness measurement | Within 0.1 LU of a reference tool |

## How they are checked

| When | What | Where |
|---|---|---|
| Every pull request | Size, start time, idle frames, callback rules, signal tests | CI. Times are compared with the last release, since shared CI computers vary |
| Every night | Full table | One fixed computer |
| Every week | Endurance run of 8 hours | Same computer |
| Every release | Full table on the low-end computer as well | By hand |

A result worse than the limit stops the release. A result between target and limit creates a task.

The script from this study can be used from the first prototype on. It needs three additions: a signal from Melofy that the first useful frame is shown, a frame counter, and a wake-up counter.

## Order of work when a budget is missed

1. Repeat the measurement, to exclude chance.
2. Find the cause with a profiler. Do not guess.
3. Fix the cause, and add a test for it.
4. Only then discuss changing the budget.

Methods we will not use: trimming the working set to improve the visible number, or hiding work in a second process.
