# 06. Melofy audio source strategy

> **Changed by the owner on 28 December 2026:** YouTube Music is the first online source. See [ROADMAP.md](ROADMAP.md). This study stays as the description of the obstacles.

**Status: approved on 27 December 2026.** Version 1 supports local files and OpenSubsonic servers. Further authorised providers can be added independently through the provider contract.

## The situation

There is no lawful, open way for an independent desktop app to stream the mainstream catalogue.

| Service | Obstacle |
|---|---|
| YouTube, YouTube Music | Private interface forbidden by the terms. The official player must be visible and may not be used for background audio |
| Spotify | Playback needs Premium for each listener. New apps are limited to five users, and wider access requires a business. The policy forbids replacing Spotify's core experience, and commercial use of streaming apps |
| Apple Music | An official web playback library exists; listeners need a subscription and the developer a paid membership. **Terms not reviewed in this study** |
| Tidal, Deezer, Qobuz | Programmes for partners. **Not reviewed in this study** |

So Melofy should not promise "all the world's music". It can promise something different: **the most beautiful home for music that is yours.**

## Recommended sources, in order

| Priority | Source | Phase | Why |
|---|---|---|---|
| 1 | **Local files** | 1–2 | Legal, offline, private, best quality. Expected of any desktop player |
| 2 | **OpenSubsonic servers** (Navidrome and others) | 1a contract test, 2 | Open protocol with many servers. One implementation serves all of them |
| 3 | **Internet radio and podcasts** | 4–5 | Public addresses, simple formats |
| 4 | **Jellyfin** | 5 | Popular home server with its own interface |
| 5 | **Jamendo** | Optional | Creative Commons music for a pleasant first start without a library |

### Local files

- The user chooses folders. Melofy never scans the whole disk.
- Formats for the first version: MP3, AAC/M4A, ALAC, FLAC, WAV, Ogg Vorbis, Opus.
- Files are read only. Writing tags is a separate, explicit action in a later phase.
- Moved files are recognised by content, so playlists survive reorganisation.
- Cloud placeholders (OneDrive) are recognised and not downloaded without asking.

### OpenSubsonic

- Sign in with an API key where the server supports it; otherwise with the token method. Passwords are not stored if a key can be used.
- Extensions to use when present: API keys, time offset for seeking in converted streams, lyrics with word timing.
- Version 2 of the lyrics extension provides timed words, translations and pronunciation. **This makes a self-hosted server a legal source of karaoke lyrics.**
- Streaming quality can be set separately for home and mobile networks.

### Radio and podcasts

- Live streams cannot be sought and have no length. The player must show this honestly.
- Podcast directories have their own terms, which must be checked at that time.

### Jamendo

- Free for non-commercial use, with an app ID. A licence is needed for commercial use, including advertising.
- Each track needs credit and a link. The app name may not contain "Jamendo".
- Many tracks may not be used commercially, so this source is tied to the licence decision for Melofy.

### Audius

It describes itself as an open catalogue, but its terms could not be read (the site refused access). **Not recommended until someone has read them.**

## Official streaming partners, later

If a mainstream service is essential to the product, the routes are:

1. a partner agreement with a service;
2. Apple's official playback library, if its terms fit;
3. **handing over instead of playing:** Melofy opens the song in the user's own streaming app. This is legal, simple, and useful in search.

A web view with an official player could be isolated in its own process. It would cost far more memory than the rest of Melofy, and its design would belong to someone else.

## What Melofy will not do

> Changed on 28 December 2026: the request for YouTube's audio has the form of a YouTube app. Everything else stands. See [STREAMING.md](STREAMING.md).

- Solve or avoid access protections, region limits or DRM.
- Capture sign-in cookies.
- Include, download or recommend tools for this.
- Offer a plug-in system designed to let others add these.

## Playback order for one recording

1. A local file that exists now.
2. A permitted offline copy from a server.
3. Servers, in the user's order, skipping those that are offline.

The interface shows which source is playing. Quality differences are visible, and the user can pin a source for a song.

## Offline copies

- Only from providers that permit it, which means the user's own server at first.
- Stored in Melofy's cache folder with a limit, separate from the user's music folders.
- Removed when the user removes the server.

## Question for the Melofy team

**Where does Melofy Android get its music?** The project was not opened, as instructed. The answer decides whether both apps can share a catalogue. If Android uses an unofficial YouTube source, the desktop app will differ by design, and users should be told why.

## Sources

- [YouTube Terms of Service](https://www.youtube.com/t/terms), [YouTube API Developer Policies](https://developers.google.com/youtube/terms/developer-policies)
- [Spotify Developer Policy](https://developer.spotify.com/policy), [February 2026 update](https://developer.spotify.com/blog/2026-02-06-update-on-developer-access-and-platform-security)
- [OpenSubsonic](https://opensubsonic.github.io/), [Navidrome API notes](https://www.navidrome.org/docs/developers/subsonic-api/)
- [Jamendo API terms](https://devportal.jamendo.com/api_terms_of_use)
