# Melofy Desktop roadmap

**28 December 2026. Replaces the roadmap of the same day**, which stays in the history of this file. Older documents still use its phase numbers.

Melofy is a player for **online music and for the music on this computer**.

| Phase | What the owner gets |
|---|---|
| **1. Streaming architecture and source** | Search YouTube Music and play: songs, albums, artists, playlists, home page, song radio, queue |
| **2. Settings and playback** | Playback, sound and equaliser, crossfade, lyrics, appearance, storage, network |
| **3. New interface** | **Built.** Light glass, chosen by the owner from pictures; main menu at the left or floating |
| **4. Account and library** | Sign-in, liked songs, the user's playlists, history |
| **5. Lyrics** | Synced lyrics from the internet, word by word, full screen |
| **6. Extras** | Chosen by the owner: themes, mini player, Discord, Last.fm, listen together, Spotify transfer |
| **7. Windows and release** | Media keys, tray, installer, updates, final tests |

**Kept from before:** audio engine, local library, provider contract, basic lyrics, search, storage of settings. **Rejected by the owner:** the look built as "Phase 2: UI and design system". It is gone since Phase 3.

## Rules

- A phase ends with something the owner can open and judge. The next one begins after that.
- `melofy.exe` shows only what works.
- No code from other players: [LICENSING.md](../LICENSING.md).
- A phase is a complete piece of the product. There are no half phases.
- Melofy does not get around bot checks, Premium limits or copy protection.

## Phase 3: state

Built before Phase 2, at the owner's wish. Every screen is new: home, library, albums, playlists, artists, search, what plays next, lyrics, full player, mini player, settings and menus. The rules are in [DESIGN.md](DESIGN.md).

**Done when** the owner has tried it.

## Phase 1: state

Built and connected to the window: search, home page, artists, albums, playlists, song radio, covers, playing, seeking, skipping and preparing the next song. Checked with the real service: [STREAMING.md](STREAMING.md#measured-on-28-december-2026).

**Limit that stays:** YouTube cuts some visits off after the first minute of each song, 6 of 16 in the test. Melofy then stops and says so.

**Done when** the owner has tried it.
