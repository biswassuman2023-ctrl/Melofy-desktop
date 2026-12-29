# Melofy Desktop roadmap

**29 December 2026. Replaces the roadmap of 28 December 2026**, which stays in the history of this file. Older documents still use its phase numbers.

Melofy is a player for **online music and for the music on this computer**.

| Phase | What the owner gets |
|---|---|
| **1. Streaming architecture and source** | Search YouTube Music and play: songs, albums, artists, playlists, home page, song radio, queue |
| **2. Settings and playback** | **Built.** Playback, sound and equaliser, crossfade, sleep timer, media keys, tray, start with Windows, size of the window's contents |
| **3. New interface** | **Built.** Light glass, chosen by the owner from pictures; main menu at the left or floating |
| **4. Account and library** | **Built.** Sign-in, liked songs, the user's playlists, history |
| **5. Lyrics (built)** | Lyrics from the internet with times, word by word where they exist, size and timing. Open: translation |
| **6. Extras** | **Built:** themes, mini player, Discord, Last.fm, listen together, Spotify transfer. **Open:** statistics, smart shuffle |
| **7. Windows and release** | Installer, updates, messages at a new song, final tests |

**Kept from before:** audio engine, local library, provider contract, basic lyrics, search, storage of settings. **Rejected by the owner:** the look built as "Phase 2: UI and design system". It is gone since Phase 3.

## Rules

- A phase ends with something the owner can open and judge. The next one begins after that.
- `melofy.exe` shows only what works.
- No code from other players: [LICENSING.md](../LICENSING.md).
- A phase is a complete piece of the product. There are no half phases.
- Melofy does not get around bot checks, Premium limits or copy protection.

## Phase 2: state

Fifteen functions chosen by the owner from a comparison with other players, and the search:

1. Similar songs follow when the queue has ended
2. Crossfade of 1 to 12 seconds
3. No gap, crossfade or a short pause between songs
4. The queue and the place in the song come back after a restart
5. Equaliser with ten bands and ten shapes
6. Same loudness for all songs
7. Choice of the output device
8. Speed from 0.5 to 2 with the same pitch
9. Sleep timer
10. Silence at the end is skipped, and pausing is soft
11. Mono, and left and right
12. Explicit songs can be hidden
13. Media keys and the media controls of Windows
14. Tray, start with Windows, choice of the first page
15. Size of everything, and a list of all keys

**Search:** the field at the top asks YouTube Music directly. Before anything is typed it shows recommendations from the front page. While typing it suggests searches, and then shows the artist and the songs that are meant. More songs come next, then its albums, artists and playlists, then the music on this computer, then commands.

Media keys, tray and starting with Windows were moved here from Phase 7. **The round of polish** for the interface is done: [DESIGN.md](DESIGN.md).

**Done when** the owner has tried it.

## Phases 4 and 6: state

Built in one night at the owner's wish. What to set up and where each part stops: [CONNECTIONS.md](CONNECTIONS.md).

- **Account:** Google sign-in for liked songs and playlists. History is kept on this computer.
- **Themes:** the colours of the cover, six fixed themes, and one of the user's own.
- **Mini player:** a card or a slim strip, with the line that is sung now. It remembers its place.
- **Connections:** Discord, Last.fm, listening together, playlists from Spotify.

**Done when** the owner has signed in to the real services and tried it.

## Phase 7: state

- **Media keys and tray** were tested again with real key presses and Windows' own media controls.
- **Installer** of our own, for one user and without an administrator. It also removes Melofy.
- **Updates** with a signature of our own. How to publish them: [RELEASE.md](RELEASE.md).

**Done when** the owner has published the first release and an installed copy has updated itself from it. Messages at a new song are still open.

## Phase 5: state

Built before Phase 4, at the owner's wish. Details in [LYRICS.md](LYRICS.md).

- **Where from:** LRCLIB, an open collection that needs no key. If it has nothing, the plain text that YouTube Music itself shows. Local songs without lyrics are looked up as well; the user's own files come first.
- **Checked with 48 songs** in Hindi, English, Japanese, Bengali and Arabic: 40 have lyrics, all with times, 12 of them for each word. The other 8 are mixes and background music.
- **Timing and size:** "−" and "+" below the lyrics move them for one song, and Melofy remembers it. The settings move all of them, make them larger, or turn the internet off.
- **Left out for now:** translation. No open service offers it.

## Phase 3: state

Built before Phase 2, at the owner's wish. Every screen is new: home, library, albums, playlists, artists, search, what plays next, lyrics, full player, mini player, settings and menus. The rules are in [DESIGN.md](DESIGN.md).

**Done when** the owner has tried it.

## Phase 1: state

Built and connected to the window: search, home page, artists, albums, playlists, song radio, covers, playing, seeking, skipping and preparing the next song. Checked with the real service: [STREAMING.md](STREAMING.md#measured-on-28-december-2026).

**Limit that stays:** YouTube cuts some visits off after the first minute of each song, 6 of 16 in the test. Melofy then stops and says so.

**Done when** the owner has tried it.
