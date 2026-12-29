# Design rules

How Melofy looks and behaves since the new interface of 28 December 2026. The owner chose **light glass**, with the main menu **at the left or floating**. Pictures of every screen: [tests/pictures](../tests/pictures).

## The idea

**The cover that plays lights the room.** It lies blurred behind everything, and all panels are frosted glass above it.

- **Panels with round corners** lie on the background with a space between them: menu, page, side panel, player.
- **Real covers everywhere:** in lists, tiles, search, queue and menus. Frosted glass with a note, tinted in the colour of the cover, stands in until the picture is there; then the picture fades in.
- **One strong colour is enough.** Chosen things and the play button are ink on light, white on dark. The rose belongs to the star.

## Light and small

Melofy must need little memory and draw little. These rules keep it so:

- **The processor draws the window, not the graphics card,** except on screens above 2560×1600. The driver of a graphics card takes about 80 MB inside the program, more than all of Melofy.
- **The blur is made once for each song,** from the small cover (`backdrop.rs`). Nothing is blurred while the window is drawn.
- **Covers are loaded with exactly the pixels that are shown,** only for rows and tiles that can be seen. The renderer does not smooth what it has to scale, so another size looks jagged. Tiles may use 16 MB, small covers 3 MB; the oldest go first (`art.rs`).
- **The large cover** exists only while the full player or the mini player is open.
- **Corners are cut in the picture itself.** The renderer cannot clip round corners, and a graphics card would need a layer for each cover. Only what lies over other text has a shadow.
- **Nothing moves by itself.** Without a click only the progress line and the words of a song change. Everything that fades is at full strength when it rests, so nothing needs a layer then.

Measured on 28 December 2026 with `melofy.exe` at 1440×900 on the development computer (Ryzen 5 4600H, GTX 1650):

| | Old look, graphics card | Light glass |
|---|---|---|
| Private memory, at rest | 71 MB | **22 MB** |
| Private memory, playing | 75 MB | **24 MB** |
| Window appears, middle of five starts | 482 ms | **125 ms** |
| Scrolling 50,000 songs, full redraw | not measured | about 155 pictures per second; 107 at 1920×1080 |

One run each for memory. The slowest computers have not been tested.

**The round of polish of 29 December 2026 costs nothing.** Installed version before and after, in turn, same data and size: playing 26.8 and 25.2 MB, 2.3 and 2.1 % of one processor core (three runs each); at rest 23.5 and 20.4 MB, no processor time (one run each).

## Colours

All values are in `crates/melofy-ui/ui/tokens.slint`. `Tokens.room` holds those of the appearance in use.

| Tone | Use | Light | Dark |
|---|---|---|---|
| `glass-top`, `glass-bottom` | The glass, from corner to corner | White, 72 to 52 % | #1A1824 48 % to #14121C 60 % |
| `edge` | Bright line around it | White, 69 % | White, 22 % |
| `ink` | Text and signs | #1B1A24 | #FFFFFF |
| `muted` | Quiet text | #45434F | #DCDAE4 |
| `soft` | Words of a song that are not sung now; large and bold only | #5F5D6C | #B3B1BF |
| `hot` | The star, and what needs a look | #B5174F | #FF9DBD |
| `field`, `hover`, `fill` | At rest, under the pointer, chosen | White, 50, 47, 78 % | White, 9, 9, 14 % |
| `primary`, `on-primary` | The one strong button, a chosen tab. Drawn as `Tokens.strong-ink`, which a theme can colour | #1B1A24, #FFFFFF | #FFFFFF, #17161F |
| `pop` | Menus and messages, solid | #FBFAFD | #24222E |

- Text has a contrast of **4.5 or more** whatever cover plays: the background is lightened or darkened until it fits. Tests calculate it.
- Colour is never the only sign: the playing song has a loudspeaker, a chosen row a check mark, a switch the place of its knob.

## Type

Segoe UI Variable, the text face of Windows 11; nothing is shipped. Windows 10 takes its own. Other scripts come from Windows as well.

| Token | px | Use |
|---|---|---|
| `page`, `title` | 46, 34 | Name of an artist or a playlist; greeting, settings, empty places |
| `heading`, `lead` | 21, 18 | Shelves and groups; groups of results |
| `body`, `label`, `detail`, `mark` | 15, 14, 13, 11 | Names; buttons; what stands below a name; marks on the rail |

Names are 600 heavy, headings 700. A title that does not fit becomes smaller in steps before it is cut (`FlexTitle`). Tall scripts need boxes higher than their line (`Line`).

## Places

- **Menu, left:** a rail of 78 px with signs. The star opens it with names, new albums, music folders and the mini player.
- **Mini player:** a card with the cover, or a strip of 400×76 px. The line that is sung now stands in place of the artist.
- **Menu, floating:** a pill at the top with names. Library opens a panel below it. Settings, Appearance, Main menu changes the place.
- **Page:** search field on top, then the parts of the library, then the list.
- **Last played,** on Home: the newest song on a wide card, then one cover for each album before it. It appears with the shelves and does not change while one looks at it. *Clear* can be undone.
- **Side panel:** lyrics or what plays next. From 1080 px of width on it stands beside the page and is remembered; below that it lies over the page and is closed at first. Without a song it stays closed, because it would be empty.
- **Window buttons** have a plate of their own. The side panel begins below it, with the same space as between all panels.
- **Lyrics from the internet** have a quiet line below them: the source, and "−" and "+" for their timing. Lyrics from the user's own files have none. While they are looked for, nothing moves; words about waiting appear only after 0.4 s.
- **Settings:** nine parts as tabs, one of which is open. While something is searched, all parts are searched and show their names.
- **Player:** always at the foot. Its cover opens the full player with the lyrics.
- Smallest window 480×560. Below 900 px the spaces are 10 instead of 16 and the rail is 58 wide; below 820 the player has two lines.
- Rows: songs 56 high, artists 60. Covers at least 148 wide with 20 between them. Corners: panels 28, menus 22, rows 15, covers 12 % of their side, small ones 22 %.

## States

| State | Sign |
|---|---|
| Pointer | `hover` behind it; a play button on a cover |
| Focus | Line of 2 px in `ink`, **only while the keyboard is used** |
| On, chosen | `fill`, or `primary` for tabs; a dot under a sign; a frame and a check mark on a cover |
| Playing | Loudspeaker, and `fill` behind the row |
| Unavailable | Pale, no reaction. If a function can never work here, it is **missing** instead |

## Movement

- 420 ms for a new cover and its background, 340 ms for the full player, 220 ms for things that open, 280 ms for covers that arrive, 160 ms for fades. Pages, menus, messages and panels rise a little while they appear. One curve: `cubic-bezier(0.16, 1, 0.3, 1)`.
- Lines of the lyrics become pale towards the edge while more of them follow.
- *Less movement* turns slides and growing covers into short fades.

## Behaviour

- **Click opens, double click plays;** the button on a cover plays at once. Enter plays; on names it goes there. Shift+Enter opens an album below its row. Space is always play and pause.
- **Several rows:** Ctrl, Shift, Shift with arrows, Ctrl+A. The first line then says what can be done with them. Esc clears.
- **Menus** always have the same order: Play, Play next, Add to queue, then ways to other places.
- **Back** (arrow, Alt+Left, back button of the mouse) returns to the same position, with the same album open. Esc closes the topmost thing and leaves an inner page, but never a main place.
- **What can be undone is not asked first.** It happens, and a message offers *Undo* for nine seconds.
- **Search** (Ctrl+K, or just typing) recommends music while it is empty. With text it suggests up to five searches, asks YouTube Music, then looks at this computer, then at places and commands. Enter searches at once, and then plays the first song. A new command belongs into `search.rs`.
- **Ctrl+J** shows what plays next, **Ctrl+L** the lyrics, **F11** the full player, **F1** all keys. A new key belongs into the list in `preferences.rs`.
- **The clock in the player** holds the sleep timer and the speed. A dot below it says that one of them is at work.
- **Empty places** say what is missing and offer the one step that helps.

## Words

Short, plain, no exclamation marks. Say what happened and what one can do: "Your music is away. Connect the disk that holds it, then look again." No technical terms and no blame.

## Brand

The star and the wordmark are the existing ones, unchanged (`assets/brand`). The star opens the menu; the logo on its rose ground appears at the first start, in Settings under About, and as the icon in Windows.

## Adding something

1. Use the parts in `components.slint`, `forms.slint` and `rows.slint`. If one is missing, add it there with all states.
2. No literal colours or text sizes outside `tokens.slint`; a test refuses them.
3. Name every control for screen readers, and reach it by keyboard.
4. Take new pictures: `node tools/pictures.js target/release/examples/preview.exe target/pictures`.
