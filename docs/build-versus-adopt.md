# 02. Build versus adopt analysis

**Status: approved on 27 December 2026 as the basis for Phase 1.** Which parts Melofy writes itself, and which it takes from others.

## The rule

> **Build** what people would notice as Melofy, or what must be exact. **Adopt** what has a standard and what is dangerous to get wrong.

Four questions decide each case:

1. Would a user notice if ours were better?
2. Is there a mature library with a suitable licence?
3. How bad is an error: a visual fault, lost data, or a security hole?
4. Can it be replaced later?

## Overview

| Part | Verdict | Main reason |
|---|---|---|
| Playback session and queue | **Build** | The behaviour is the product |
| Deck, joiner, ring buffer control | **Build** | Exact joins, testable |
| Decoders | Adopt: Symphonia, an Opus decoder | Large, risky, standardised |
| Resampling | Adopt: rubato | Solved mathematics |
| Equaliser and limiter | **Build** | Small, published formulas, part of our signal tests |
| Loudness measurement | Adopt: EBU R128 library | Standard with test files |
| Device output | Adopt: cpal | Many device details |
| Provider interface and matching | **Build** | Specific to Melofy |
| OpenSubsonic client | **Build**, thin | Small HTTP interface; our error types |
| HTTP, TLS | Adopt: reqwest, system TLS | Security |
| Range reading and retries | **Build** | Closely tied to buffering and limits |
| Database | Adopt: SQLite | Data safety |
| Scanner and library rules | **Build** | Moved files and missing drives need our rules |
| File watching | Adopt: notify | System details |
| Tag reading | Adopt: lofty | Many old formats |
| Interface framework | Adopt: Slint | Enormous effort otherwise |
| Components and layout | **Build** | Identity |
| Atmosphere effect | **Build** | Identity, and avoids licence questions |
| Lyrics display | **Build** | Signature feature |
| Lyrics file parsing | **Build** | Small formats; needs fuzz tests |
| Icons | Adopt an open set, draw a few | Consistency at low cost |
| Typeface | Adopt, Open Font License | Type design is a profession of its own |
| Media controls, taskbar | **Build**, thin adapters | Direct system calls are enough |
| Tray, global shortcuts | Adopt | Solved, low visibility |
| Secrets | Adopt: Credential Manager | Security |
| Installer and updater | Adopt: Velopack | Security, and difficult to test |
| Encrypted pairing with a phone | Adopt a complete protocol library | **Never assemble cryptography ourselves** |
| Translations | Adopt a format and tools | Plural rules and tools exist |
| Crash capture | Adopt | Difficult in detail |

## The close calls

### Audio engine: own or rodio?

| | Own engine | rodio |
|---|---|---|
| Time to first sound | Longer | Short |
| Gapless and crossfade | One mechanism | Must be added around it |
| Protection against slow sources | Built in | Decoding happens on demand of the callback |
| Tests by sample | Designed for it | Possible, less direct |

**Build**, but in small steps. Phase 1a needs only two decks, a join of length zero, pause and seek. Effects come in Phase 2. If the signal test does not pass by the end of Phase 1a, a player based on rodio is good enough for the first releases, and the own engine follows.

### Interface components: own or ready-made?

Slint includes standard controls. They suit settings at the beginning. Rows, covers, scrubber, transport and lyrics are ours from the start, because these form the look of Melofy.

### Updater: own or Velopack?

An updater replaces a program on other people's computers. An error can break every installation at once. Adopting is clearly right here, even though Velopack is young. The fallback is the Microsoft Store.

### Media controls: own or souvlaki?

The library helps when several platforms are supported. On Windows alone, the direct calls are manageable and avoid dependence on its release schedule. If a second platform is planned, look at it again.

## Conditions for adopting a library

| Check | Minimum |
|---|---|
| Licence | On the list of permitted licences, see [LICENSING.md](../LICENSING.md) |
| Activity | A release or answered issues within a year, or a finished standard |
| Size | Effect on program size and on the number of packages is recorded |
| Safety | No open, relevant security advisory |
| Exit | It sits behind our own interface, and an alternative is named |
| Forks | None. Corrections go to the original project |

## Dependency risks

| Dependency | Risk | Protection |
|---|---|---|
| Slint | One company, licence could change for new versions | Interface contains no logic; three named fallbacks |
| Symphonia | Small group of maintainers | Decoders are replaceable; Media Foundation as a reserve |
| cpal | Shared mode is the usual path | Output behind one interface |
| Velopack | Young project | Store channel; standard installer as reserve |
| SQLite | Very low | – |

## Effort, relative

No estimates in days are given, because the team is unknown. The comparison shows where attention will go.

| Size | Own parts |
|---|---|
| Very large | Interface components, lyrics and Stage |
| Large | Audio engine, library and scanner |
| Medium | Session and queue, matching, OpenSubsonic |
| Small | Adapters, lyrics parsing, atmosphere, equaliser |
