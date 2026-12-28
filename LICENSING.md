# Licensing and independence

**A technical summary, not legal advice.** A lawyer should review it before Melofy is distributed.

## Independence rules

Melofy is an original work. A GPL-3.0 music player was studied beforehand by a separate research effort. **Its source code and assets must not reach this folder.**

1. Work only from the files in this folder, public documentation, published standards and the documentation of dependencies.
2. The reference source, screenshots of it and the research about it live outside this repository. Do not add, open or link them here.
3. Do not look up the source of other music players, either online or on this disk. This includes build and cargo folders outside this one.
4. Names, structure, constants, shaders, icons and texts are our own. Where a number matters, write down why it was chosen: a measurement, a standard or a calculation.
5. If something can only be answered by looking at another player, write the question in `docs/DECISIONS.md` and go on. It is answered in words by someone else.
6. The only third-party code is in declared dependencies. Do not paste code from them or from examples; if a short official example is followed, name it in `docs/DECISIONS.md` with its licence.

## Licence of Melofy

**Not decided yet:** open source, free or paid. Until then every dependency must allow all of these options.

| Allowed | Not allowed |
|---|---|
| MIT, Apache-2.0, BSD, ISC, Zlib, Unicode, MPL-2.0, CC0, public domain, **BSL-1.0 (Boost)** | GPL, AGPL, or any package without a licence |
| LGPL only after a note in `docs/DECISIONS.md` | Patched forks |
| Fonts: SIL Open Font License 1.1 | Fonts of Windows as part of our files |

The owner approved Boost on 28 December 2026, for `clipboard-win` and `error-code`, which Slint needs on Windows.

Slint is available under GPL-3.0, a **royalty-free licence**, or a commercial licence. We plan with the royalty-free one. It needs an "About Slint" element in the app or a badge on the public download page.

Run a licence listing over all dependencies and save it as `reports/dependencies.md`.

| Dependency | Licence | Obligation |
|---|---|---|
| Slint | Royalty-free 2.0 | See above |
| Symphonia | MPL-2.0 | Publish changes to its files; notices |
| cpal | Apache-2.0 | Notices |
| egui, if used | MIT or Apache-2.0 | Notices |
| **Archivo** (font, inside the program) | SIL Open Font License 1.1 | Ship copyright line and licence text; do not sell the font on its own; changed versions stay under the same licence |

## Open legal points

| Point | State |
|---|---|
| **AAC patents** | A patent pool still administers AAC. Whether a shipped decoder needs a licence is open. Keep the AAC decoder replaceable; the one built into Windows is the alternative |
| Opus, FLAC, Vorbis | Designed as royalty-free formats |
| Fonts | **Solved.** Titles and texts use Archivo. Its licence is confirmed, and no font name is reserved. Other scripts use the fonts of Windows by name; none of them is shipped |
| Lyrics | Only from the user's files or server. Test lyrics must be our own text |
| Covers | Use invented covers only. No real artwork in screenshots |
| Name and logo | "Melofy" was not checked against trademark registers. No logo file was supplied |

## Content rules

YouTube Music is searched, browsed and played through its undocumented interface, which YouTube's terms do not allow. The owner decided this on 28 December 2026. The code is our own; none was copied from other players. What was read: [DECISIONS.md](docs/DECISIONS.md#sources). No bypassing of bot checks, of access protection, region limits or DRM: [STREAMING.md](docs/STREAMING.md).
