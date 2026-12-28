# Architecture today

28 December 2026. This describes **what exists**. The approved target, with parts not built yet, is in [architecture-plan.md](architecture-plan.md), [modules.md](modules.md), [data-and-state.md](data-and-state.md) and [providers.md](providers.md).

## The idea

Melofy is a player without a window, with a window attached. The window sends **commands** ("play this album") and receives **snapshots** (what is playing, what comes next). It holds no playback rules and never touches disk or network.

```mermaid
flowchart TB
  app[apps/melofy-desktop] --> ui & core & library & online & engine & platform
  online[melofy-online: local library with YouTube Music] --> api & core & engine & library & providers & papi & net & content
  ui[melofy-ui: window] --> api & platform
  core[melofy-core: session, queue] --> api & engine & papi & net
  library[melofy-library: database, scan, covers] --> api & content
  content[melofy-content: tags, lyrics, colours] --> api
  providers[melofy-providers: local, OpenSubsonic, YouTube Music] --> papi & net & content
  engine[melofy-engine: decode, join, output]
  platform[melofy-platform: Windows]
  net[melofy-net: HTTP]
  papi[melofy-provider-api: contract]
  api[melofy-api: commands, snapshots]
```

Arrows mean "depends on". `engine`, `platform`, `net`, `provider-api` and `api` depend on no other part of Melofy.

| Package | Responsibility |
|---|---|
| `melofy-api` | Commands, snapshots, the traits `Player` and `Library`, closed lists of problems |
| `melofy-core` | Playback session and queue: shuffle, repeat, preparing the next song |
| `melofy-engine` | From bytes to sound. Knows no interface, network or library |
| `melofy-library` | Music folders, SQLite, scan, search, covers. Implements `Library` |
| `melofy-content` | Tags, lyrics files, search text, colours. Everything read from untrusted files |
| `melofy-ui` | Slint files, view logic, keyboard, test driver |
| `melofy-platform` | Window frame, folder window, display rhythm, system state |
| `melofy-provider-api`, `-providers`, `-net` | Sources of music. YouTube Music is connected to the window; OpenSubsonic is tested but not connected |
| `melofy-online` | The local library and YouTube Music as one `Library`. See [STREAMING.md](STREAMING.md) |
| `melofy-demo` | An invented library of 50,000 songs. Never part of `melofy.exe` |
| `tools/lab` | Makes and checks test audio. Never part of `melofy.exe` |

## Threads

| Thread | Work | Rule |
|---|---|---|
| Main | Window | Never waits for disk or network |
| `melofy-ui-work`, `melofy-ui-covers`, `melofy-ui-lyrics` | Search, covers and lyrics for the window. Lyrics can wait for the internet, so they hold up nothing else | |
| `melofy-ui-tiles` | Covers of the grid, newest wish first; 32 MB are kept | |
| `melofy-clock` | Gives the rhythm of the display while lyrics move | Asleep otherwise |
| `melofy-session` | Queue and playback state | Short tasks only |
| `melofy-control` | Joins, converts, fills the ring buffer | Never waits |
| `melofy-deck`, two | Open and decode one song each | May wait |
| Audio callback | Copies samples, changes volume | **No allocation, no lock** (tested) |
| `melofy-online`, four | Load lists of YouTube Music | May wait for the network |
| `melofy-library` | The only writer of the database; scan | Stops for every command |

## Library

- **One file,** `melofy.db`, with numbered migrations. A database from a newer Melofy is refused and not changed.
- Tables: `folder`, `song`, `album` and `artist` (lasting numbers, spine colours), `setting`.
- All lists are kept **in memory** as an index that never changes. After a scan, a new index replaces it. Readers are never held up; 50,000 songs load in about half a second in a test build.
- The scan compares path, size and date, reads tags of new and changed files on four threads, and writes 200 at a time. Spine colours follow in a second pass.
- Covers and lyrics are read from the files when they are shown. There is no cover cache on disk yet.

## Sound

Two decks decode ahead. The control thread joins them to the sample, converts the rate only if needed, and fills a ring buffer. It can take back the last 250 ms, so the next song may change in the final moments. Position counts what the device has really played. Details and measurements: [playback.md](../reports/playback.md).

- **Between songs** (`control.rs`): joined to the sample, mixed while both decks run, or parted by silence. Songs of one album are always joined.
- **Speed** (`stretch.rs`) lies behind the ring buffer, so a change is heard at once. It moves short pieces to where they fit best (WSOLA), which keeps the pitch.
- **Tone** (`tone.rs`): ten filters, sides, mono and a soft limiter, in the callback. With everything at its usual value the samples pass unchanged.
- **Loudness** (`loudness.rs`): the target is -14 LUFS. YouTube Music states the value of each song; files are measured on a thread of their own.

## Window

- Lists hold only visible rows. Nothing is drawn while nothing changes.
- Position is calculated from "position P at time T", so playback itself needs no redrawing.
- The window has its own title area with real Windows behaviour (snap, resize, maximise).
- Results of the framework test: [framework.md](../reports/framework.md).

## Differences from the plan

| Plan | Today | Reason |
|---|---|---|
| Search in SQLite (FTS5) | In memory | Faster and simpler at 50,000 songs |
| Recordings with several references | One song is one file | Phase 3 |
| One decode thread | One thread for each deck | A hanging file must not block skipping |
| Async runtime for the network | Blocking `ureq` on own threads | Few requests; open until a phase needs more |
| `melofy-model` | Part of `melofy-api` | Not needed as a package yet |
| Cache service | None | Phase 3 |

## Settings

- `melofy-api::Settings` is one typed value. `SettingsService` in `melofy-core` knows the default, the limits and the version of each entry; `melofy-library` stores them as texts in the table `setting`.
- The window gets them as `Preferences` (get, set) and applies a change at once. Unreadable or newer entries fall back to the default and are not overwritten until the user changes them.
- A later phase adds its fields, its entry in the service and its lines in `melofy-ui/src/preferences.rs`.
- What concerns sound and queue goes to the session as `Command::Configure`. The session also stores the queue and the place in the song, as two more texts in the same table.

## Windows

- `presence.rs` owns a hidden window for as long as the program runs. It carries the media controls, the icon beside the clock and the call of a second start.
- One Melofy runs for each data folder: a named mutex decides, and the second start calls the window of the first.
- The media controls are made with the first song. Until then they would only cost memory.
- `desk.rs` in the window joins all of this with the player.

## Window

- **Places:** every page is a `Visit` (page, filter, scroll position, cursor, opened album). *Back* returns to the last one (`visits.rs`).
- **Rows and tiles** share one arithmetic (`geometry.rs`); only what can be seen exists as an element.
- **Covers:** `art.rs` loads only what can be seen, in the size that is shown, with a fixed limit in memory. `backdrop.rs` makes the blurred background once for each song. Rules: [DESIGN.md](DESIGN.md#light-and-small).
