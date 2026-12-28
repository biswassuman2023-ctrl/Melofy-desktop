# 05. Melofy module breakdown

**Status: target, being built.** Names are working names. Today: [ARCHITECTURE.md](ARCHITECTURE.md). Built so far: `melofy-api`, `-core`, `-engine`, `-net`, `-providers`, `-platform`, `-ui`, `-library`, and `melofy-content` (tags, lyrics files, colours and search text, shared by library and providers). `app` is `apps/melofy-desktop`.

## Packages

```mermaid
flowchart TB
  app[melofy-app: start-up, wiring] --> ui & platform & core
  ui[melofy-ui: screens, components] --> api
  platform[melofy-platform: Windows adapters] --> api
  core[melofy-core: services, session, queue] --> api & engine & library & provapi
  providers[melofy-providers: local, OpenSubsonic] --> provapi & net
  app --> providers
  library[melofy-library: database, scanner, search] --> model
  engine[melofy-engine: decode, mix, output] --> model
  api[melofy-api: commands, snapshots] --> model
  provapi[melofy-provider-api: provider contract] --> model
  net[melofy-net: HTTP, ranges, retries] --> model
  model[melofy-model: plain data types]
```

Arrows mean "depends on". Anything not drawn is forbidden, and CI checks it.

| Package | Responsibility | Must not contain |
|---|---|---|
| `model` | Recording, album, artist, playlist, IDs, durations | Behaviour, input or output |
| `api` | Commands, snapshots, error reasons | Framework types |
| `engine` | Turning a readable stream into sound | Network, database, provider names |
| `library` | Database, scanning, tags, search index | Interface types |
| `provider-api` | The provider contract and capabilities | Any real provider |
| `providers` | One module for each source | Knowledge about each other |
| `net` | HTTP client, ranges, retries, limits | Provider rules |
| `core` | Session, queue, matching, history, settings, cache | Windows types, interface types |
| `platform` | Media controls, tray, credentials, power, file associations | Business rules |
| `ui` | Screens, components, tokens, animation | Decisions about playback |
| `app` | Start-up steps, configuration, connecting the parts | Logic |

Two tools sit next to these: `melofy-lab` (signal tests, benchmarks) and `melofy-driver` (scripted interface runs with screenshots).

## Module details

### `engine`

| | |
|---|---|
| Input | A media source that can read and perhaps seek; engine commands |
| Output | Sound; engine events; a status block without locks |
| Parts | Opener (format detection, padding), deck, joiner, resampler, effects, limiter, output, analyser |
| Key rule | The callback path allocates nothing |
| Tested by | Rendering into memory |

### `library`

| | |
|---|---|
| Input | Folders, file events, edits |
| Output | Query results in pages; change notices |
| Parts | Schema and migrations, writer, readers, scanner, watcher, tag reader, artwork extractor, search |
| Key rule | One writer; interface queries are never blocked by a scan |

### `core`

| Service | Responsibility |
|---|---|
| Session | Playback state machine, tickets, preparing the next song |
| Queue | Order, origin of entries, shuffle, repeat, undo |
| Resolver | Choosing a track reference by provider priority and health |
| Matching | Linking references to recordings |
| Lyrics | Finding, parsing, timing |
| Artwork | Sizes, palettes, colour checks |
| History | Plays, counts, scrobble queue |
| Settings | Typed schema with defaults and versions |
| Cache | Budgets, eviction, a total that the user can see |
| Tasks | Background work with progress and cancelling |

### `ui`

| Part | Contents |
|---|---|
| Tokens | Colour, type, spacing, radius, motion |
| Components | Buttons, rows, cover, scrubber, tabs, menus, fields |
| Surfaces | Menu, page, side panel, player, full player, search, settings, mini player |
| Bridge | Turns snapshots into view properties and gestures into commands |

### `platform`

Plain functions and small types for Windows: the frame, dialogs, state of the system, the hidden window with media controls and tray (`presence.rs`), and starting with Windows (`autostart.rs`).

## Example: the user presses "play album"

```mermaid
sequenceDiagram
  participant U as ui
  participant C as core
  participant L as library
  participant P as provider
  participant E as engine
  U->>C: PlayAlbum(id, from track 3)
  C->>L: read tracks of the album
  C->>C: replace queue, new ticket
  C-->>U: snapshot: queue, player is resolving
  C->>P: open(track reference)
  P-->>C: media handle
  C->>E: load deck A, play
  E-->>C: started
  C-->>U: snapshot: playing
  C->>P: open next reference
  C->>E: load deck B
```

## Size limits

These are guidelines that start a conversation, not rules that block work.

- About 600 lines per file.
- About 15 public items per module.
- A structure with more than about 20 fields is a sign that two things share one home.

## Rules for dependencies

1. A new external package needs a short note: purpose, licence, size, last release, alternative.
2. No patched forks. If a patch is unavoidable, it is sent upstream first and has an end date.
3. CI runs advisory, licence and duplicate checks.
4. Targets: fewer than 350 packages in total for the first release. The number should be revisited after the prototype, because the interface framework decides most of it.

## Repository layout

```
melofy-desktop/
  crates/        packages above
  apps/desktop/  executable, icons, installer configuration
  design/        tokens source, approved screenshots
  tools/lab/     signal tests, benchmarks
  tools/driver/  scripted interface runs
  docs/          decisions and guides
```

It is a new repository. It does not contain `reference/`.
