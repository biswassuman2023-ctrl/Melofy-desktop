# 07. Melofy data and state management

**Status: proposal.**

## Principles

1. **The core owns the truth.** The interface shows copies and sends commands.
2. **Each fact has one home.** The current song is in the session, not also in the window.
3. **User data and derived data are separate.** Anything that can be rebuilt may be deleted at any time.
4. **Nothing is keyed by one provider's ID.** See [providers](providers.md).

## Where data lives

| Data | Store | Backed up? | Can be rebuilt? |
|---|---|---|---|
| Playlists, likes, play history, queue | `melofy.db` (SQLite) | Yes, weekly copy | No |
| Recordings, albums, artists, files | `melofy.db` | With the above | Yes, by scanning |
| Search index | `melofy.db` (FTS5) | – | Yes |
| Settings | `melofy.db`, typed | Yes | Defaults |
| Artwork, waveforms, lyrics from services | Cache folder | No | Yes |
| Offline copies from servers | Cache folder, own budget | No | Yes |
| Secrets | Windows Credential Manager | No | User signs in again |
| Window position | Small separate file | No | Yes |

Location: `%LOCALAPPDATA%\Melofy` for the installed version, or a folder next to the program for the portable version. A roaming folder is avoided, because a database must not be synchronised by copying files.

The window position is separate so that the window can appear before the database is open.

## Schema outline

```mermaid
erDiagram
  RECORDING ||--o{ TRACK_REF : has
  RECORDING }o--o{ ARTIST : credited
  ALBUM ||--o{ ALBUM_TRACK : contains
  RECORDING ||--o{ ALBUM_TRACK : appears
  PLAYLIST ||--o{ PLAYLIST_ENTRY : contains
  RECORDING ||--o{ PLAYLIST_ENTRY : referenced
  RECORDING ||--o{ PLAY : played
  RECORDING ||--o| LOUDNESS : measured
  PROVIDER ||--o{ TRACK_REF : offers
  QUEUE_ENTRY }o--|| RECORDING : plays
```

| Table | Notable columns |
|---|---|
| `recording` | UUID, title, sort title, length, ISRC, MusicBrainz ID, changed at |
| `track_ref` | Provider, item ID or path, format, bitrate, content fingerprint, available |
| `loudness` | Integrated loudness, true peak, analyser version |
| `playlist_entry` | Order key, added at, deleted at |
| `play` | Started at, listened time, how it ended, source, **time zone offset** |
| `queue_entry` | Order key, origin (user, album, playlist, radio), origin ID |

Two details matter later:

- **Order keys** are values between two neighbours rather than numbers 1, 2, 3. Moving one entry changes one row, and two devices can merge their changes.
- **Plays are facts and are never edited.** Counts are calculated from them.

### Database settings

- Write-ahead logging, so that reading continues during a scan.
- One writer connection on its own thread; a small pool of readers.
- Foreign keys enforced.
- Migrations are numbered, run in a transaction, and preceded by a copy of the file.
- A database from a newer version is opened read-only with an explanation, never changed.

## State in the core

| Area | Snapshot contents | Changes |
|---|---|---|
| Player | State, recording, source, position reference, speed, volume, device | On change, not over time |
| Queue | Version, visible range, current index | On edit |
| Library | Version for each kind | When a scan batch is written |
| Tasks | Running work with progress | At most 4 times per second |
| Settings | Typed values | On change |
| Providers | Health and account state | On change |

Large lists are never sent whole. The interface asks for "rows 200 to 260 of album songs, version 41". If the version has moved on, it asks again.

### Commands

- Each command returns "accepted" or a typed error at once. Results arrive as a new snapshot.
- Commands that change user data are **undoable**: removing from a playlist, clearing the queue, unliking. One history of these actions serves all screens.

### Interface-only state

Scroll position, open menus, text being typed, and hover stay in the interface. Navigation history is a list of typed destinations with scroll positions, so that Back returns to the same place.

## Settings

- Every setting is defined once, with type, default, limits, and the version in which it appeared.
- Unknown values are kept when an older version runs, and invalid values fall back to the default and are logged.
- The settings screen is generated from groups in this definition where possible, which keeps search in settings complete.

## Caching

One cache service handles all kinds of cached data.

| Kind | Budget, first proposal | Evicted by |
|---|---|---|
| Decoded covers in graphics memory | 48 MB | Least recently shown |
| Encoded covers in memory | 16 MB | Least recently used |
| Covers on disk | 200 MB | Least recently used |
| Lyrics on disk | 25 MB | Age and use |
| Waveforms and analysis | 50 MB | With the recording |
| Audio read ahead | Current and next song, windowed above 32 MB | End of song |
| Offline copies | Chosen by the user | Only by the user |

Rules:

- Covers are stored in three sizes: 96, 320 and 1,000 pixels. A list never decodes the original.
- Each file is written under a temporary name and then renamed, so that a crash leaves no half files.
- Settings shows the size of each kind and has one button to clear those that can be rebuilt.

These numbers are starting points. They will be adjusted by measurement in Phase 2.

## Library scanning

1. List folders and compare path, size and modification time with the database.
2. Read tags of new and changed files on low-priority threads.
3. Write in batches of about 500 rows, so that songs appear while the scan runs.
4. Extract covers and calculate loudness afterwards, when the computer is idle.
5. Watch folders for changes. Repeat a full comparison at start, because watching can miss events.

A missing file is marked as unavailable and is kept for 90 days. An external drive that is not connected must never empty the library.

## Ready for synchronisation

Synchronisation is not planned for the first version, but these decisions are expensive to change later, so they are made now:

- UUIDs for playlists, entries, recordings and plays.
- A changed-at time and the device that made the change.
- Deletion markers instead of missing rows.
- Order keys as described above.
- An export format in JSON with a version number. It is also the first bridge to Melofy Android.

## Privacy

- History is local. First run explains it and offers to turn it off.
- "Private session" pauses history, scrobbling and presence together.
- Export and erase are in the same place as the history itself.
