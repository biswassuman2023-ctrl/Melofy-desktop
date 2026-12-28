# Providers and music identity

Version 1 supports local files and OpenSubsonic servers. Other authorised providers must be addable without changes to the engine, the core or the existing providers.

## Three identities, not one

```mermaid
erDiagram
  RECORDING ||--o{ TRACK_REF : "is available as"
  RECORDING { uuid id "Melofy's own" string title string artists int length_ms string isrc string mbid }
  TRACK_REF { string provider_id string item_id string quality int confidence }
  TRACK_REF }o--|| PROVIDER : "belongs to"
```

| Term | Meaning |
|---|---|
| **Recording** | The thing a person means by "that song". Has a Melofy ID |
| **Track reference** | One place where that recording can be played, as provider plus item |
| **Provider** | A configured source, such as "This PC" or "Home server" |

Playlists, likes, history and the queue refer to recordings. Playback picks a track reference. If the home server is offline and the file is also on the PC, the playlist still plays.

## Provider contract, in words

**Required of every provider**

| Operation | Notes |
|---|---|
| Describe itself | Name, icon, account state, capabilities |
| Look up items | Return metadata for given item IDs |
| Open for playback | Return a *media handle*: how to read the bytes, the container if known, length if known, and whether seeking works |
| Report health | Working, limited, needs sign-in, offline |

**Optional capabilities**

Search, browse library, playlists (read or write), artwork, lyrics, ratings, play reporting, downloads, change feed.

The interface asks what a provider can do and shows only that. There should be no greyed-out buttons that can never work.

## Media handle

The provider does not decode and does not download in its own way. It returns one of these:

1. a local file path;
2. an HTTP address with headers, an expiry time and a renewal function;
3. a segmented or live stream description.

A shared transport layer handles ranges, retries, buffering and caching. Limits then apply equally to all providers.

## Failure as data

Errors are a closed list, never free text:

| Reason | What the player does |
|---|---|
| Not found | Try the next reference, then skip and explain |
| Needs sign-in | Pause, offer to sign in |
| Not permitted (region, licence) | Skip and explain; **never try to get around it** |
| Offline | Use a local reference if there is one; otherwise wait |
| Busy, retry later | Respect the time the server gave |
| Unsupported format | Skip, and record it for diagnostics |

## Matching recordings

| Evidence | Result |
|---|---|
| Same MusicBrainz recording ID or ISRC | Certain |
| Same acoustic fingerprint, if the user turns this on | Certain |
| Title, artists and length agree, version words agree | Likely: link automatically, can be undone |
| Title agrees, length differs by more than 3 seconds | Unsure: keep separate, offer to link |
| Version words differ (live, remix, acoustic) | Different recordings |

Version words must never be thrown away while cleaning titles. A live version silently replacing a studio version is a very noticeable error.

**Decision:** providers are built in, behind one interface. There is no plug-in system in version 1.

## Test plan for providers

- One shared test suite runs against every provider.
- A fake provider can be slow, can fail, can return wrong lengths and can expire addresses.
- Recorded server answers are used so that tests do not need the network.

