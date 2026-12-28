# Design rules

How Melofy looks and behaves, as built in Phase 2. The idea behind it is in the [creative direction](creative-direction.md). To see everything:

```powershell
.\dev.cmd run -p melofy-window -- --sheet controls
```

Pages: `colours`, `controls`, `rows`, and as designs with example data `playlist`, `add-to-playlist`, `sound`, `servers`, `offline`.

## The idea

Music stands on a shelf. An album is a **spine**; the one that plays is pulled out and stands on the **Stage**.

- **Square holds something, round moves something.** Covers, spines, panels, fields and menus have square corners. Only what is pressed to make something happen or slides along a line is round.
- **Words before symbols.** A symbol is used only if everyone knows it. Everything else is a word.
- **Cover colours belong to the music.** They colour spines and the background of the lyrics, never a control.

## Colours

All values are in `crates/melofy-ui/ui/tokens.slint`. A component gets a set of *tones* as `p`.

| Tone | Use | Dark | Light |
|---|---|---|---|
| `ground` | Behind everything | #270D20 | #FFF0F6 |
| `raised` | Panels, menus, fields | #34152B | #FBE0EB |
| `raised2` | Under the pointer, messages, lines | #421C37 | #F5CDDD |
| `select`, `on-select` | Chosen | #7B2857, #FFF0F6 | the same |
| `ink` | Text | #FFF0F6 | #270D20 |
| `muted` | Quiet text | #C9A3B6 | #5C1D41 |
| `soft` | An action, or the song that plays | #F3ADC9 | #8F2459 |
| `now` | Lines and signs for "now", never text | #D95B96 | #C23C7A |

- **`Tokens.room`** follows the appearance. Collection, menus, queue and messages use it.
- **The Stage, the lyrics and the compact window are always dark** and use `Tokens.night`.
- Text has a contrast of **4.5 or more** on every tone, on spines and on lyrics. A test calculates it.
- Colour is never the only sign: the playing song also has a triangle, a chosen album a check mark, a switch the place of its knob.

## Type

Archivo for text, Archivo Condensed for titles. Other scripts come from Windows.

| Token | px | Use |
|---|---|---|
| `page` | 72 | Name of an artist, a playlist, the settings |
| `title` | 44 | Song on the Stage, empty places |
| `heading` | 28 | Sections, search field |
| `spine` | 21 | Albums, playlists, names |
| `lead`, `place` | 19, 17 | The one action of a page; places in the header |
| `body`, `label`, `detail`, `mark` | 15, 14, 13, 11 | Text; words that act; numbers and notes; marks on the rail |

- A title that does not fit becomes smaller in steps before it is cut (`FlexTitle`).
- Tall scripts need room: text boxes are higher than their line, never exactly as high.

## Space and size

- Margin 32, in a narrow Collection (below 640) 24. Rows: spine 40 with a gap of 3, song 36, artist 44, setting 48 or more. Gap between covers 16.
- Everything that can be pressed is at least 32 high.
- Smallest window 480×560. Below 900 the Stage is a strip at the foot, otherwise a column of 340 to 560.

## States

| State | Sign |
|---|---|
| Pointer | `raised2` behind a symbol, `raised` behind a row, brighter letters, a little light on a spine or cover |
| Focus | Line of 2 px in the colour of the text, **only while the keyboard is used** |
| Pressed | `select` |
| On, chosen | `select` with `on-select`; a dot under a symbol; a frame and a check mark on an album |
| Playing | Triangle, and the title in `soft` |
| Unavailable | 40 to 45 % opacity, no reaction. If a function can never work here, it is **missing** instead |

## Movement

- 420 ms for the sleeve, 280 ms for the change of size, 220 ms for things that open, 160 ms for fades, 80 ms for colours. One curve: `cubic-bezier(0.16, 1, 0.3, 1)`.
- Nothing moves without a reason: no pulsing, no spinning. A progress without a known end stands still.
- *Less movement* turns slides into fades and stops the background.

## Behaviour

- **Click opens, double click plays.** Enter plays; on names it goes there. Space is always play and pause.
- **Several rows:** Ctrl, Shift, Shift with arrows, Ctrl+A. The second line then says what can be done with them. Esc clears.
- **Menus** always have the same order: Play, Play next, Add to queue, then ways to other places.
- **Back** (word, Alt+Left, back button of the mouse) returns to the same position, with the same album open. Esc closes the topmost thing and leaves an inner page, but never a main place.
- **What can be undone is not asked first.** It happens, and a message offers *Undo* for nine seconds.
- **Search** (Ctrl+K, or just typing) finds music, places and commands. A new command belongs into `search.rs`.
- **Empty places** say what is missing and offer the one step that helps.

## Words

Short, plain, no exclamation marks. Say what happened and what one can do: "Your music is away. Connect the disk that holds it, then look again." No technical terms and no blame.

## Brand

- The star on its rose ground is the logo of Melofy, traced from the existing picture (`assets/brand`). The wordmark is that of the website, unchanged.
- They appear at the first start, in Settings under About, and as the icon in Windows. Nowhere else: the music is the decoration.

## Adding something

1. Use the components of the sheet. If one is missing, add it to `components.slint` or `forms.slint` with all states, and to the sheet.
2. No literal colours or text sizes outside `tokens.slint`; a test refuses them.
3. Name every control for screen readers, and reach it by keyboard.
4. Take new pictures in both appearances and in the smallest window.
