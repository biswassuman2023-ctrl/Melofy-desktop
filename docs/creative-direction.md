# 06. Melofy Desktop creative direction

**Status: history. The owner replaced this look on 28 December 2026 by light glass: [DESIGN.md](DESIGN.md).** It was approved on 27 December 2026 as the direction for the prototypes. The images are concept sketches made for this study, with invented albums and an original cover. They are not production code, and details will change.

## The idea: sleeve and spines

Think of someone playing records at home. One sleeve leans against the wall, large, because it is playing. Beside it stands the row of spines they choose from.

- **The Stage** is the sleeve: the current cover, edge to edge, with the controls directly under it. It is always there.
- **The Collection** is the row of spines: everything the user can choose from.

![Main window: Stage on the left, album spines on the right](concept/stage.png)

This answers a common weakness of music players. Usually the current song is either a small picture in a corner or a screen that hides everything else. In Melofy, **looking for music and enjoying music happen at the same time.**

There is no side panel, no bar at the bottom and no separate Now Playing screen.

## Signature elements

These are the parts that should make a screenshot recognisable without a logo.

| Element | Description |
|---|---|
| **Full-bleed sleeve** | The cover touches the window edges. No margin, no rounding, no shadow, no blur |
| **Spines** | Albums as horizontal spines in their cover's colour, with the title set in a condensed face |
| **Two shapes** | Square like a sleeve, round like a disc. Covers, spines, fields and panels have square corners. Play button, slider handles and switches are circles. Nothing in between |
| **Titles that flex** | A long title becomes narrower before it is cut, as on a printed spine |

## Layout

The Stage has three sizes. The user drags its edge or presses a key; it is one element, and never a different screen.

| Size | Window | Stage | Collection |
|---|---|---|---|
| **Strip** | Narrower than about 900 | 88 high, at the bottom | Full width |
| **Column** | Default | 36% of the width, between 340 and 560 | The rest |
| **Full** | Any | Whole window, with lyrics beside the cover | Hidden; one key returns |

![Narrow window with the Stage as a strip](concept/narrow.png)

- Window: 1280×800 by default, 480×560 at minimum.
- Places are words at the top of the Collection: Albums, Songs, Artists, Playlists. Servers and radio appear only after the user adds them.
- Queue opens over the Collection's right side, since that is where choices are made.
- Search is one field for everything, opened with Ctrl+K or by typing. It finds music, places, settings and commands.

### Information architecture

```mermaid
flowchart LR
  subgraph Stage
    C[Cover] --> CT[Controls]
    CT --> LY[Lyrics]
  end
  subgraph Collection
    AL[Albums] & SO[Songs] & AR[Artists] & PL[Playlists]
    AR --> AL
    AL --> OP[Album opens in place]
  end
  K[Search and commands] --> Collection
  Q[Queue] --> Stage
```

Two levels are enough. An album opens **in place** between its neighbours, so the user does not lose their position.

## Main screens

| Screen | Key decision |
|---|---|
| **Albums** | Spines by default, 40 high. A cover grid is one click away for those who recognise music by picture |
| **Album** | Opens in the list with its cover and songs. Large albums continue below the cover |
| **Songs** | Dense table, 36 per row. Columns can be chosen. No cover in each row |
| **Artist** | Name in very large condensed type, then spines in order of year. Works without an artist photo, which local libraries rarely have |
| **Playlists** | Spines with up to four colour bands from the albums inside |
| **Queue** | Next songs, grouped by origin: "You added" and "From *Album*" |
| **Lyrics** | Full Stage; see below |
| **Settings** | A place like the others, in one scrolling page with search. About 30 settings, not hundreds |
| **First run** | One question: "Where is your music?" The Collection fills while the scan runs |
| **Empty** | Says what is missing and offers the action, for example "No playlists yet. Select songs and press Ctrl+N" |

### Lyrics

![Full Stage with lyrics](concept/lyrics.png)

- The current line is set in the condensed title face at about twice the size of its neighbours. **Size, not glow, marks the current line.**
- Sung words turn from muted to off-white, from left to right.
- Only one previous line and a few coming lines are shown.
- Clicking a line jumps to it. Scrolling pauses following, and a "Back to now" button appears.
- With line timing only, the whole line changes. Melofy does not invent word timing.
- Without lyrics, the cover grows to fill the space.

### Compact window

![Compact window](concept/compact.png)

The sleeve on its own: cover, title, three controls and the progress line. One form only, 300 wide by default, always on top if wanted.

## Colour

### Brand palette in use

| Token | Value | Use | Contrast with Off-White |
|---|---|---|---|
| Stage | `#160711` | Behind the controls and lyrics | 17.8 |
| **Deep Plum** | `#270D20` | Collection background | 16.4 |
| Raised | `#34152B` | Open album, menus | 14.8 |
| Raised 2 | `#421C37` | Hover, tracks of sliders | 13.1 |
| **Plum** | `#7B2857` | Selection | 8.3 |
| **Rose Pink** | `#D95B96` | Play button, progress, active place | 3.2, so **text on rose is Deep Plum (5.1)** |
| **Soft Pink** | `#F3ADC9` | Artist names, the playing song | – |
| **Warm Off-White** | `#FFF0F6` | Main text | – |
| Muted | `#C9A3B6` | Secondary text (8.1 on Deep Plum) | – |

Bold names are the given brand colours. Stage, Raised, Raised 2 and Muted are additions derived from them. All contrast values were calculated with the WCAG formula.

### Rules

1. **Rose means "now".** It marks what is playing and the main action, and nothing else.
2. **Covers bring the other colours.** The interface itself is only plum, pink and off-white, so any cover fits beside it.
3. **Cover colours stay in the Collection's spines and in the Stage's atmosphere.** They never recolour controls, so Melofy looks like Melofy with every album.
4. A spine takes the strongest colour of its cover. It is then darkened or lightened until its text reaches a contrast of at least 4.5. In the sketch, the values are between 5.3 and 12.5.
5. Colour is never the only sign. The playing song also has a symbol.

### Light appearance

Off-White background, Deep Plum text, `#5C1D41` for secondary text (11.2). The Stage stays dark in both appearances, because covers look best that way and the sleeve remains the constant element.

## Typography

One typeface family with **several widths** does all the work.

| Role | Size / line | Width | Weight |
|---|---|---|---|
| Artist page name | 72 / 68 | 75% | 600 |
| Current lyric line | 58 / 60 | 75% | 600 |
| Stage title | 44 / 44, down to 28 | 75–62% | 600 |
| Album title | 28 / 30 | 75% | 600 |
| Spine | 21 / 40 | 75–62% | 600 |
| Place names | 17 / 24 | 100% | 400 |
| Body, song rows | 15 / 20 | 100% | 400 |
| Times, details | 13 / 18, tabular figures | 100% | 400 |

- **First candidate: Archivo** (Open Font License, width and weight axes). Its licence and language coverage must be confirmed before use. The sketches use Bahnschrift, which is part of Windows, as a stand-in.
- **Use separate font files for two or three widths,** not a continuous axis. No public control for a font's width axis was found in the released version of Slint, the leading framework candidate. Titles then step through these widths.
- Many titles are not in Latin script. System fonts take over for Indian, Japanese, Korean, Chinese, Arabic and other scripts, and **line heights are chosen so that they are not cut**.
- Sentence case everywhere. Titles are shown exactly as tagged.

## Space, shape and depth

- Spacing steps: 4, 8, 12, 16, 24, 32, 48.
- Column margin 32; Stage text margin 28.
- Spines are separated by 3 pixels of background, not by lines.
- **Depth comes from tone, not shadow.** Only menus and the queue panel, which lie above other content, have a shadow.
- No glass effect. It costs an extra rendering pass and lowers contrast, and the full-bleed cover already gives richness.

## Icons

- Outline icons on a 24 grid with 1.8 strokes, and square geometry that suits the shapes above.
- About 40 icons. Lucide (ISC licence) is a possible base; transport symbols should be drawn for Melofy.
- Icons without a text label are used only for playback, shuffle, queue and volume. Everything else has words.

## Motion

One movement is memorable, and the rest is quiet.

| Moment | Movement | Duration |
|---|---|---|
| **Playing an album** | Its cover slides out of the Collection into the Stage, and the old cover leaves to the left | 420 ms, strong ease-out |
| Opening an album | Neighbours move apart | 220 ms |
| Next song, same album | Only the title changes, with a short cross-fade | 160 ms |
| Next song, other album | Covers change by the slide above, shorter | 280 ms |
| Lyrics | Line grows into place | 300 ms |
| Hover, press | Tone change | 80 ms |

- **Atmosphere:** in Full size only, two or three large colour fields from the cover drift very slowly behind the lyrics. They run at 15 frames per second at most, and stop when paused, covered or on battery saver.
- With reduced motion, slides become fades and the atmosphere stands still.
- Nothing moves just because the window is open.

## Interaction

| Input | Result |
|---|---|
| Click on a spine | Opens the album |
| Double click, or Enter | Plays |
| Typing anywhere in the Collection | Starts the search |
| Drag a song or spine to the Stage | Plays next |
| Scroll wheel on the volume symbol | Changes volume |
| Space | Play or pause |
| Ctrl+← / → | Previous or next song |
| ← / → on the Stage | 5 seconds back or forward |
| Ctrl+1 to 4 | Places |
| Ctrl+K | Search and commands |
| Ctrl+J | Queue |
| F11 | Full Stage |
| Ctrl+Shift+M | Compact window |

- Every action works with the keyboard, and the focus ring is a 2-pixel off-white line.
- Click targets are at least 32 pixels.
- Removing things can be undone; there are no confirmation dialogs for it.

## Components

| Group | Components |
|---|---|
| Collection | Spine, open album, cover tile, song row, place tab, sort control |
| Stage | Sleeve, title block, scrubber, transport, volume, lyric line, source label |
| Overlay | Menu, search, queue, message with undo |
| Form | Text button, disc button, switch, slider, equaliser, field, folder row |
| State | Scan progress, empty, error, offline |

Each component is specified with these states: normal, hover, focus, pressed, selected, playing, disabled, and unavailable.

## Performance built into the design

| Choice | Effect |
|---|---|
| Spines need a stored colour, not a decoded picture | A screen of albums loads almost no images |
| One large cover at a time | Small image memory |
| No glass, few shadows | Fewer rendering passes |
| Still by default | No frames when nothing changes |

These are expected effects, and Phase 1 has to measure them.

## Voice

Short, factual, friendly. "3 songs added to Night drive." "This file has moved. Find it." No exclamation marks, no jokes in error messages.

## What this direction avoids

- The usual layout of side panel, card shelves and bottom bar.
- Blurred covers behind everything, glass panels and purple gradients.
- Rounded cards inside rounded cards.
- A home page of recommendations that Melofy cannot honestly fill. The Collection opens on what was recently added or played.

## Open questions for the prototype

1. Do people understand spines at once, or should new users start with the grid?
2. Does a library with thousands of albums stay pleasant to browse in spines? A letter index will be needed.
3. How many fixed widths are needed so that long titles fit without visible jumps?
4. Very pale, very dark and non-square covers need rules. The proposal is to show non-square covers complete, on a background in their edge colour.
