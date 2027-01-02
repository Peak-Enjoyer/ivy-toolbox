# IVY Toolbox

One program with these parts:

- **IVY Light** replaces SyncLight 2.19.1 for the 71-lamp strip behind the 34" monitor
  (Robobloq controller, USB `1A86:FE07`, model `000501`, firmware 1.7.3).
- **Side Monitors** lets the other monitors carry on the colors of the main one.
- **IVY Frost** replaces TRCC 2.1.4 for the 320 x 320 screen of the Thermalright Frozen Warframe Pro 360
  (USB `87AD:70DB`, calls itself `SSCRM-V2`, model 32).
- **IVY Glow** replaces SignalRGB for the RGB lights inside the PC.
- **IVY Halo** replaces the phone app HappyLighting for the LED strip on the walls (Bluetooth, `QHM-9A1C`).
- **IVY Gear** (IVY Mouse) replaces "Inphic IN9 GM.exe" for the Inphic IN9 mouse (USB `248A:5B2F`).
- **IVY Touch** shows the Android phone in a window and lets mouse and keyboard work on it, over wireless debugging.
- **IVY AI** holds the window of the Claude app.

- `app/IVY Toolbox.exe` is the program. Its settings are in `app/data/config.json`,
  files added to IVY Frost in `app/data/frost/`.
- `app/media/ivy` holds our own loops, `app/media/trcc` everything from TRCC (artwork by Thermalright, for own use only).
- `src/modes.rs` holds every light mode: the list at the top, the behavior below.
- `ui` is the window, see below. `src/page.rs` puts it together.

- `src/side.rs` draws the glow on the other monitors ("Side Monitors"). The user's rule (2027-01-02): every switch of a preset leaves them off, only Screen Ambience has them on
  (`presets::side_along`, `/side_auto` is its switch). Alt+W is for the moment and never written down; `side.when` belongs to the page of the side monitors, no personal preset carries it. Test: `only_screen_ambience_brings_the_side_monitors`.
- `src/gpu.rs` reads the graphics card (AMD driver, and Windows' own counter for VRAM).
- `src/heat.rs` and `src/bin/ivy_heat.rs` read the CPU temperature, see below.

## CPU temperature

The Gigabyte board hands it out through its BIOS (WMI `GSA1_ACPIMethod.ZFCGetCurrentTemp`, sensor 2,
found by loading the CPU), but only to administrators. So a helper is installed once, after Windows asks:
`C:\Program Files\IVY Light\IVY Light Temperature.exe` and a task of the same name in Task Scheduler.
It has no schedule, runs only while a mode needs the temperature and stops a few seconds later.
"Stop reading the temperature" in the program removes both.

## Building

    cargo build --release --bin ivy_light --bin ivy_heat --bin ivy_ram --bin ivy_bar

then, with the program closed, copy `target/release/ivy_light.exe` to `app/IVY Toolbox.exe` and
`target/release/ivy_heat.exe` to `app/IVY Light Temperature.exe`, `target/release/ivy_ram.exe` to
`app/IVY Glow Memory.exe` and, with the bar closed (`IVY Bar.exe --quit`), `target/release/ivy_bar.exe` to `app/IVY Bar.exe`.

Rust writes the full paths of the source into the programs, and with them the name of the Windows user. Before a release, build in Git Bash with

    CARGO_ENCODED_RUSTFLAGS="--remap-path-prefix=$(cygpath -w "$HOME")=home"$'\x1f'"--remap-path-prefix=$(cygpath -w "$PWD")=ivy" cargo build --release --bin ivy_light --bin ivy_heat --bin ivy_ram --bin ivy_bar
`cargo test --lib` runs all modes at extreme settings. `cargo run --bin sheet -- out.bmp [mode ids]`
draws every mode over time, `cargo run --bin probe -- info|screen|sound` checks the hardware.

## The window

One page, built into the program: `ui/index.html` (the frame), `ui/style.css`, `ui/themes.js` (colors and drawings),
`ui/app.js` (what it does), `ui/keyboard.js`, `ui/touch.js` and `ui/ai.js` with `ui/ai.css` (the pages of those three).

- The page sends `{cmd, ...}` to `App::page` in `src/main.rs` and gets answers through `window.ivy`.
- `window.UI` (theme, day, zoom, sizes) is there before the page runs, so the window opens in the right colors.
  It is `ui` in `config.json` (`UiCfg`). Changes go through `Shared::look`, which saves them without telling the
  lights or the personal presets. Commands: `ui` (look) and `zoom`.
- A theme is nine colors for night and nine for day: menu top and bottom, background top and bottom, panel, text,
  first, second and third color. `palette()` works out the rest and moves colors until text can be read: at least
  4.5 : 1 for text on buttons and in the menu, 7 : 1 for the main text. To add a theme, add a line to `THEMES` and its landscape to `SCENES` in `ui/art.js`; the test `every_theme_is_whole` says what is missing.
- Pictures of lights stay on dark ground by day too (class `room`), or their colors could not be judged.
- The background (`Deco`) is drawn thirty times a second from ready-made stamps, and only while the window is in
  front. The drawings are our own; from the ponies come names and colors only.
- `ui/art.js` paints the landscapes: `SCENES` names the things from back to front, `THINGS` paints them in the colors of the theme. All of it is our own
  (landscapes and rooms, no characters). `sceneOn` paints only when theme, day or size changed.
- Liquid glass (`ui/glass.js`, `ui/glass.css`, settings `ui.more.glass`: `on`, `clear`, `thick`, `frost`, `flow`) goes over every theme:
  `applyGlass` switches the class `glass` of the body and puts see-through colors in place of those of the theme (`glassColors`).
  - Water: WebGL2. A wave equation on a grid of 288 cells (`WAVES`), then the landscape bent by it with lights and glints (`LOOK`).
    Without WebGL2 the plain background stays. Sixty pictures a second while the pointer moves, thirty otherwise, also behind another program (twelve looked like stuttering there); none when covered. The wandering light (`shine`) is an animation of the graphics card at the full rate of the monitor. What costs is the bent edge of the glass, not the water: tiles split the light into two colors, big panes into three.
  - **One clock** (`tick` in `ui/app.js`): a picture of the window costs the same whatever is new in it, because all glass is bent again. So everything that moves goes along with it:
    the water, the drawings, the two animations of the style sheet (`streak`, `bob`: paused, `sway` sets their time) and the small pictures the program sends (`later`). Never start an
    endless CSS animation: it alone makes the window draw as often as the monitor turns. `sys::covered` tells the page when other windows hide it completely; then all of it rests.
    `App::js` bundles what one round has to say, and only what changed is sent. Measured in a test window of 1096 x 1936: 8.2 % of the processor before, 1.3 % now in the background; 8.8 % and 3.0 % in front.
  - Panes: `backdrop-filter` with an SVG displacement map from Snell's law, one filter for each size, shared (`bends`). Chromium only. The map is put together from small pictures (`bendPiece`:
    four corners and one line out of each edge), because the browser hands all of them on with every picture; one map in full size cost twice as much.
    An ancestor with opacity, a filter or a mask cuts the glass off from the background: pages must come in with `transform` only.
    New kinds of panels belong into `PANES` and into the long list in `glass.css`.
  - Readable at any setting: `glassColors` looks at 2400 places of the landscape and darkens (night) or brightens (day) what is seen
    through the glass until text has 6 : 1 and side notes 4.6 : 1; only then does the glass get more color.
  - `pace` makes it simpler in three steps when pictures come too late.
  - `cargo run --release --bin look -- page.html 10 script.js` opens a page in WebView2 on its own, to look at and to measure.
- The picture of a theme (`picOf` in `ui/app.js`): `ui.more.pics[theme]` is an id of the IVY Frost library, `own`, or empty for none; without it the user's own
  file, then `pic` of the theme. Own files are in `data/pictures` (`src/pictures.rs`, `ivy://theme/<id>`) and are **never uploaded**. Commands: `theme_pick`, `theme_unpick`.
  Size and place in the round frame are `ui.more.fits[theme]` = [size, right, down] in hundredths of the frame (`fitPic`, `setFit`, `fitter`); a new picture starts without.
- A logo of one's own: pictures `logo-<size>.png` in `data/logo` are used for the window, the taskbar, the tray and the page (`icon::own`). The one on the user's PC is made from a picture by the artist Lollipony
  and is **never uploaded**; the program file and the releases keep the built-in logo from `icon.rs`.
- The title bar takes the color of the theme through `DwmSetWindowAttribute` (`sys::frame_color`).

## Adding a mode

1. Add an entry to the list in `src/modes.rs` (id, name, group, what it needs, text, sliders, colors).
2. Add a branch with the same id in `make`. It gets the time, sliders, colors, sound and screen in `c`
   and fills `o`, one color per lamp: up the left side, across the top, down the right side.

## IVY Glow (the lights inside the PC)

- `src/glow.rs` places every part and works out its colors; `src/fusion.rs` talks to the mainboard;
  `src/ram.rs` and `src/bin/ivy_ram.rs` set the memory lights.
- Mainboard: Gigabyte RGB Fusion 2, ITE IT5701/5702, USB `048D:5702`, plain HID feature reports of 64 bytes,
  no administrator rights. `0x58`/`0x59` colors the two addressable headers (GRB), `0x20`..`0x27` plus `0x28`
  the onboard zones. `0x5E` and `0x33` write to flash and are refused by `send`.
- On this PC header 1 is the fans; header 2 is the cooler's lights and the graphics card together.
- Memory: ENE controller of two sticks at SMBus `0x71`/`0x73` through PawnIO's SmbusPIIX4 module. Only the
  "show this color now" registers are written; the one that saves to the stick is not.

## Sync presets

`src/mine.rs`: the fifteen personal places. `Shared::change` writes every change into the place in use; not while
a ready-made preset or the ambience shortcut has taken over. What belongs to the PC (LED counts, color order, how
the cooler is mounted, shortcuts) stays when a place is loaded.

"End task" in the menu of an icon (`apps::end`): ends the processes that own its windows, never their children, and never what belongs to Windows (Explorer windows are only closed). Store apps are found inside
their frame or by their name. Steam goes with its helper. Refused by Windows: the page says so (`cannot`).

Staying on the screen: `BarCfg::stay` lies over `hide`, so the way it hides is kept. The pin, the menu, the page and the shortcut (`stay_key`, `RegisterHotKey` in the bar's own program) switch it.
The window property `IvyNoKey` tells the Toolbox that the shortcut belongs to somebody else.

Looks (`src/outfit.rs`): every ready-made preset but Screen Ambience and PC Load & Heat (they wear the own look until something is chosen for them) brings a theme, glass for the floating taskbar and a layout for
its Start menu (`SETS`); what the user chose instead is in `sync.looks`, for personal places in `Place::dress`. **The own look is never written over:** the
preset's lies on top, `UiCfg::worn` for the theme and `BarCfg::worn` in `data/bar/bar.json`. So a crash cannot lose it. `ui.theme` is always one's own, `ui.shown()` what is seen;
in the page `UI.mine` and `UI.theme`. A thread of its own (`outfit::run`) is woken by every `Shared::change`, waits until it is quiet for 50 ms, because a preset goes and comes in several
steps, and compares. So it does not matter who starts a preset. Changes by hand go into what is worn (`BarCfg::set`, `try_theme`) until the user says what they are for (`keep`).
A personal place (`mine.places[i].dress`) is never asked about: it takes every change like the lights do. `put_on` gives the bar a `worn` with `takes` and the id of the place even when
the place only has a copy of the own look, so the bar knows where its changes belong; `take_in` stores them under that id, also when another place is on by then. `outfit::ONE` keeps
the two programs and the page from writing in between. A place without a look gets one in `begin` at its first use; "no look" is `-`, not empty. `mine::edit` changes one setting of a
place for the page "Edit" (`mine_set`), which is `drawPreset` with `place`.
Only glass, roundness, the three drops, the layout and fill of Start may be part of a look. A new preset needs a line in `SETS`; a test misses it otherwise.

`src/presets.rs`: each preset names a light effect and what the cooler plays. A preset's own settings are kept
as "where in the settings file" to value (`/side/style`), applied when it runs and taken back afterwards.

"Colors of your screen" is a switch of the Equalizer (`screen` in its settings, `modes::mixes`). The effect is then
played in white, which leaves only its light (`Player::beat`), and the colors come from elsewhere: on the strip from
Screen Sync, in the PC and on the cooler from the ambience (`side::Ambient`), on the side monitors from their own look
at the screen (`Lens::dance`). `color::dye` joins the two: a color at full strength, or the screen's main color
(`modes::main_color`) where it is dark or grey. `presets::apply` borrows the looks of Screen Ambience for it (`LENT`),
and `frost::dyed` colors the preset's own loop, but no picture chosen instead of it.
The cooler picture `screen:glow` (`GLOW_ITEM`) is `Glow::on_cooler`: the colors and the light of the PC's lights on a
12 x 12 grid. Each place looks softly at the lamps around it, as if the strip ran round the cooler's screen. Not one
lamp for each place, as the LEDs have it: that draws hard rays round the middle, which was "Color" in 4.2.0. It
follows the strip while the PC's lights are off. **A screen is not a lamp:** taking over the light of the LEDs as it is
made the whole screen jump by up to 54 % from one picture to the next, which looks broken. So its light goes through
`disco::Swell`, which never jumps, and its colors glide.
`screen:disco` (`src/disco.rs`) draws fog with laser beams behind it. `Ears` listens with the lights, sixty times a
second, and hands over `Levels`; `Disco::draw` makes the picture from them and from `Glow::cooler`, the same colors at
full strength. Only the thin beams flicker, the fog swells. The user finds it perfect: do not change it. "Smoothing"
(`frost.calm`, `FrostCfg::slow`) is for `screen:glow` alone and stretches its rise and fall times: as first built at 20,
about twice as long at 50 (the default), seven times at 100. Both get about forty pictures a second; one takes about 4 ms.

`mic` is the twin of `sound`: same effect, same page, settings copied at its first use (`SyncCfg::copy_for`). It alone
sets `/sound/mic` (`presets::MIC`); that key is not `allowed`, so no other preset or setting can, and
`Config::tidy` must keep it in `before.extra`, or the microphone would stay on afterwards. `presets::hears_mic` decides, and the engine
opens the microphone (`audio::Listener::microphone`) only then. IVY Halo always gets the PC's sound. A room is never silent, so
`Analyser::boost` raises all floors (ten times those of the PC at 50, the same at 100) and takes away steady noise.
Only Windows' id of the microphone is saved, not its name, because `config.json` is public.

How the Equalizer moves (`feel`, `modes::FEELS`): `Audio::punch` is the range of the kick drum (35 to 130 Hz), not as loud
as it is but measured between its own quietest and loudest of the last seconds, because pressed music is loud all the
time. Every band is stretched the same way (`contrast`). A hit reaches all lamps, wherever they are (`hit`), and the rest
steps back between hits (`duck`). "Classic" is exactly the Equalizer up to 4.2.0. Everything goes through the strip's
`Player::beat`, so the PC, the cooler and the side monitors move alike. Measured with made-up techno at 132 beats a
minute and full sensitivity, the lamp that swings least (10th to 90th percentile) moves by 2 % in Classic, 32 % in
Dynamic, 55 % in Big bass and 75 % in Techno.

## IVY Bright and IVY Volume

- `src/bright.rs`: one brightness for every monitor, and what single ones differ from it (`screen.own`, by the hardware name of the monitor; `level_of` adds them up). DDC/CI (VCP code `0x10`) where the monitor answers,
  otherwise a black layered window that clicks go through, moved on a thread of its own so it glides. Here the
  portable 1920 x 1080 screen (`RTK0039`) does not answer. A monitor that answered once never gets a layer.
- `src/scroll.rs`: a low-level mouse hook. Wheel over a taskbar or in the bottom 48 pixels (scaled) of any
  monitor: volume keys (Windows shows its own bar). It goes by place, not by window, so full-screen programs do
  not matter. Pointer hidden and clipped means a game is being played: its wheel is left alone, except with Alt.
  Wheel over the program's tray icon: brightness. The icon's place comes from the tray events.
  Windows does not call the hook while a program with administrator rights is in front.
- Alt+X is a third kind of window in `src/side.rs`: the glow over the main monitor, hidden from screen capture
  so it does not mirror itself.
- Testing with simulated input: move and turn the wheel in one `mouse_event` call, or a hand on the mouse moves
  the pointer in between.

## IVY Halo (the strip on the walls)

What was read from the real controller on 2026-12-31:

- Bluetooth Low Energy, advertises as `QHM-9A1C`, no services in its advertisement, public address type.
  Connects without pairing; connecting and listing everything takes about 2 seconds.
- Service `FFD5`: `FFD9` (write, write without reply) and `FFDA` (notify).
- Service `FFD0`: `FFD1` (write without reply) and `FFD4` (notify).
- Service `1800`: the name. No battery, firmware or update service.

That is the layout of the "Triones" controllers. Commands go to `FFD9`; each of these was sent to the real strip and the
user saw it do the right thing (2026-12-31):

| What | Bytes |
| --- | --- |
| On, off | `CC 23 33`, `CC 24 33` |
| One color | `56 RR GG BB 00 F0 AA` |
| "What do you show?" | `EF 01 77` |

The answer comes on `FFD4`: `66 E3 23 41 20 01 RR GG BB 00 03 99`. Byte 3 is `23` for on, byte 4 is `41` for one fixed color.
One built-in effect, `BB 25 08 44`, was played for 20 seconds: the strip took it and reported mode `25`, speed `08`. The user
saw the whole strip change color together. The program does not use the built-in effects.
No brightness command is known, so the color is scaled. **The strip is not addressable:** it changes color as a whole
(seen by the user), and its status holds one color. Single LEDs cannot be switched off.

- `src/ble.rs` finds the controller and carries the bytes, `src/halo.rs` decides what to show and when to send it. All in one
  thread of its own ("halo"), so slow Bluetooth never holds up the window or the other lights.
- At most 20 colors a second, always the newest one; once it settles, it is sent again with confirmation (`Sender`).
- It accepts one connection. Every service and the device must be closed, or Windows keeps the strip from the phone.
- The phone app (`ivy_halo_phone`) takes the strip over without a network: it calls out a Bluetooth advertisement with
  manufacturer data `FFFF` `"IVYH"`, `01` (take) or `00` (give back) and two random bytes. `ble::Ear` listens for it all the
  time (passive, filtered by Windows) and switches `halo.link`, the same as the switch on the page. Each call counts once.
- On its own by the user's wish: sync presets, personal presets and Alt+C never touch it. Settings from the test version
  that did are cleared away in `Config::tidy`. The looks "Gaming" (screen) and "Party" (sound) are its own.
- The user's strip: red works everywhere, green is dead in 3 LEDs, blue in a number of spots (most of the strip is fine).
  An LED with a dead part shows a wrong color only when that part is mixed with another. Repair mode (`Repair`, on by
  default) lets red and green mix and shows blue alone, so there it is right or dark, and dips to dark in between. Each
  of the three can be set to mix, alone or never.
- A sync preset can carry `/screen/level` (IVY Bright).

## IVY Gear: the mouse

Inphic IN9, sensor PixArt PMW3325, receiver USB `248A:5B2F`. All of this was read out of the code of its original program
(nothing guessed, no code copied). Its firmware commands and the channel `FFEF` (MI_02) are left alone.

Channel: HID feature report `0C`, 33 bytes, usage `FF00:0001` on MI_01. A message is `0C 01 command 00 counter` and then:

| Command | Contents |
| --- | --- |
| `04` button | `01 04 place b0 b1 b2`; places: left 0, right 1, wheel 2, **back 3, forward 4**, DPI 5 |
| `05` DPI | `01 12`, (stage in use + 1) * 16 + number of stages, on/off bits, then per stage the number of the step, 2 bytes, low first. Steps are the 59 values in `mouse.rs` times 50, counted from 1. The stage in use is counted among the ones that are on |
| `06` DPI colors | `01 18`, 8 x R G B |
| `07` polling | `01 01`, 8 / 4 / 2 / 1 for 125 / 250 / 500 / 1000 Hz |
| `08` light | `01`, length, mode, (brightness 1-4) * 16 + (speed 1-3), then colors or direction. Modes: 0 off, 1 streaming, 2 breathing (count, colors), 3 steady, 4 neon, 5 snake, 6 color bands (7 colors), 7 flicker (2), 8 stars, 9 wave |
| `09` lift-off | `01 02`, 1 or 2 mm |
| `0A` debounce | `01 01`, ms, even, 0 to 30 |
| `0B` sleep | `01 02`, minutes, light off while moving |
| `0C` wake by moving | `01 01`, 0 or 1 |
| `0E` macro | part * 16 + number of parts, length + 1, slot from 1, 25 bytes. Three bytes a step: kind (`30` key, `20` Ctrl/Shift/Alt/Win as a bit, `10` mouse button as a bit) + `80` when let go + top 4 bits of the pause, pause in ms, code |
| `0F` factory settings | `01 01 FF` |
| `20` status | nothing. Read the report back after 10 ms: byte 15 sensor, 18 battery %, 19 charging (1) or full (2); byte 6 is 0 when the mouse does not answer |

What a button does, three bytes: `10 bit 00` clicks (1 left, 2 right, 4 middle, 8 back, 16 forward), `30 pause times` rapid fire
(0 times = while held; triple click is `30 32 03`), `40 01/02/03` DPI round / up / down, `50 n` DPI (n + 1) * 100 while held,
`70 modifiers key` a shortcut in USB numbers, `80 low high` a media key by its consumer usage, `90 kind*16+slot times` a macro
(kind 1 while held, 4 until pressed again, 2 a number of times), `00 00 00` nothing.

The mouse tells by itself when its DPI button was pressed: input report `05 06 .. polling stage` on usage `0001:0000`.
Nothing reads the settings back, so `app/data/mouse.json` remembers what was sent, and only what differs is sent. Each
message is followed by 60 ms of rest, as in the original.

- `src/mouse.rs`: the bytes above. `src/gear.rs`: settings, profiles, actions, macros, when to send. `src/keys.rs`: keys by place.
- What the mouse can do alone is kept in it. A button that needs the program (double press, hold, open, Toolbox actions,
  long macros) sends one of four media keys: mail `018A`, media player `0183`, My Computer `0194`, calculator `0192`, one for each
  of the wheel, forward, back and DPI buttons. `sys.rs` takes these four with RegisterHotKey, only while a button uses them.
  So there is no keyboard hook and no new mouse hook, and no added delay for clicks.
- `Profile::tidy` and `plan` make sure one button is always a plain left click, whatever the settings file says.
- Before anything is sent: the original program must be closed and the mouse awake (status). Only what
  differs from the last message is sent.
- **The mouse keeps a color for every effect.** A message with another effect than before brings that effect's old color back and
  ignores the color in the message (seen by the user: steady purple, off, steady orange showed purple). So a change of the
  effect goes out twice, 60 ms apart (`mouse::light_before`). `STAND_IN` is a mouse for the tests, and `seen` in `engine.rs` shows
  what one would see on it.
- The sender (`Gear::tend`) looks 20 times a second whether a setting changed. The light goes after 0.1 s, or 0.35 s when a color or slider moves;
  buttons, DPI and the rest after 0.8 s.
- Which color the mouse follows (`followed` in `gear.rs`): effects with fixed colors are played for two minutes in no time and
  the hue with the most light wins (`Hues` in `color.rs`). Effects that depend on the screen, the heat or the hour are watched
  while they shine (`gear_ask`, `gear_live`, ten looks a second in `engine.rs`). `Pace` lets a live color through when it differs clearly, has
  stayed for three seconds, and not more than six at once plus one every two minutes, to spare the mouse's memory.
  How many writes that memory stands is not known. `-- --ignored --nocapture preset_colors` lists the color of every preset.
- `TONES` in `gear.rs`: the mouse shows half of a color far brighter than a monitor, so every color goes through a curve
  (gamma 1.4 to 2.2) and a level before it is sent. The user found the uncorrected colors too bright.
- Macros are in `app/data/macros.json`, which Git ignores, because people record passwords. The recorder is part of the
  page and hears only what is typed into the window between Record and Stop.
- `cargo test --lib -- --ignored --nocapture real_mouse` asks the real mouse for its battery; `-- --ignored carriers` presses the
  four media keys; `IVY_SAMPLE=file cargo test --lib -- --ignored sample` writes what the page gets.

## IVY Gear: the keyboard

CIY X79 (69 keys, French), SinoWealth chip, over its cable USB `258A:0049`. Many keyboards share this number, so
`board.rs` first looks whether the channels of MI_01 have exactly the sizes 42, 379, 505 and 1921 and whether the answer
to `0A` makes sense. All are HID feature reports on usage `FF00:0001`. The meaning of `0A` and `0B` comes from public
notes about this model, was confirmed on the user's keyboard, and read again on 2026-12-31 out of the maker's own program
("CIY X79 Setup V1.0.5" from ciy.ink; read, never run, no code copied). That program also gives the effects their names
(`EFFECTS` in `board.rs`).

| Report | Size | Contents |
| --- | --- | --- |
| `0A` light | 42 | byte 1 effect (0 off, 1 to 18 its own, 19 the colors of `0B`), 2 stored color group from 1, 3 slowness 0 to 4, 4 brightness 0 to 5, 5: 8 = all colors, else 0, 6 to 8 red, green, blue. Can be read back, a little late. Kept by the keyboard, so it is written only when it changes, with 100 ms of rest |
| `0B` colors | 379 | 126 reds, 126 greens, 126 blues. A lamp sits one place after its number in the key table. One takes 52 ms, and the keyboard needs 50 ms of rest after it, or it shows pieces of several pictures: about nine a second |
| `09` key table | 505 | 126 x 4 bytes. The maker's program reads it, puts its changes in and writes it back. **Here it is only read so far** |
| `05`, `0C` | 6, 1921 | firmware, and unknown. **Never touched** |

- `src/keyboard.rs`: settings, a color for every key (inside the light engine), and the thread that sends. Effects run on the
  strip's layout and each key takes the color of the strip's place above it; flames, rain, snow and the equalizer are drawn for the keys.
- **Every `0B` makes the keyboard blink**, even the same picture again (seen by the user on 2026-12-31 with `board_flicker`).
  So the keys stand still: `Show::stand` makes one picture out of the colors of an effect and sends another only when something
  else is to be shown; the screen and temperatures go along every ten seconds at most. `moving` (three a second) is switched off.
- Mode 19 is set once, then only `0B` goes out. The report the keyboard had before is `keyboard.own` and goes back when the
  program ends. If the mode is another one twice in a row, somebody used the Fn keys: hands off until something is set here.
- `src/remap.rs`: what keys do. `Machine` decides without Windows, so the tests try everything, also at random.
  A low-level keyboard hook feeds it, only while a key is changed or game mode is on; keys typed by programs pass.
  Nothing typed is kept. Esc for five seconds switches it all off (`WAY_OUT`).
- The keyboard remembers palette and speed for each of its effects: a `0A` that changes the effect brings the remembered ones
  back, so it is sent again until the answer matches (three times at most). Confirmed by the user on 2026-12-31.
- Whether `0B` goes into memory that wears out is not certain, so there is no stream of pictures any more: one for each preset.
- Only the cable: nothing is ever sent to the keyboard's wireless receiver. `keyboard.active` is off at first; then the part is not in the
  menu, no listener is started and no thread of it wakes up. Changed keys count only while the keyboard is on its cable (`board_found`).
- `cargo test --lib -- --ignored --nocapture board_reads` only asks; `board_shows` (needs `IVY_STOP`) and `board_speed` show colors
  and put the light back.

## IVY Touch (the phone in a window)

scrcpy 5.2 by Genymobile shows the phone and passes on mouse and keyboard. IVY Touch pairs, finds, connects, watches and
explains. The connection is Android's wireless debugging only; `--one-device` with a name no phone has keeps our adb off cables.

- `src/adb.rs` fetches scrcpy and runs it. **Neither scrcpy nor adb is part of a release.** scrcpy is under the Apache License 2.0,
  but its zip also holds FFmpeg and libusb (LGPL 2.1), SDL and Google's adb, each with terms of its own for passing it on. So the program
  gets the official zip from GitHub on the user's click, compares its SHA-256 with the published one and unpacks it into
  `data/touch/scrcpy-5.2`. For another version change `VERSION`, `URL`, `SHA256` and `BYTES` together.
- Our adb listens on port 5137, not 5037: other programs bring an adb of their own (here Camo Studio), and two different ones on one port keep
  ending each other. It runs only while the phone is wanted, 15 seconds longer (60 with the page open), and it, scrcpy and all they start
  sit in a job object, so nothing is left behind if IVY Toolbox ends badly.
- `src/mdns.rs` finds the phone. adb's own search and Windows' found nothing on this PC: both need port 5353, which Camo Studio holds. We ask
  from a port of our own with the "answer me directly" bit set. Such answers pass the firewall without a rule, and they are live: a
  phone that is found is there now, at this address and port.
- The phone is known by the name it advertises (`adb-…`), which stays the same when address and port change. It is in
  `data/touch/phone.json`, which Git ignores: **never put it into `config.json`, that file is public.**
- `src/touch.rs`: one thread (`Worker`) with everything in it. Nothing wanted: it sleeps without a timer. `want` means the window should be there;
  as long as it is set, a lost phone is looked for, four times a second at first, every six seconds after ten minutes, for an hour.
- An adb shell stays open next to the picture (`Line`). It presses the buttons of the bar and asks for a sign of life every two seconds. It shares the
  connection with the picture, so slow answers mean the picture is too much; no answer for 5.5 seconds means the phone is gone, long before Windows
  notices. scrcpy cannot change its quality while it runs, so a lower one means a new window in the same place.
- Not found, but its last address answers a ping: wireless debugging is off (`debug_off`). No ping either: `gone`.
- Xiaomi: `persist.security.adbinput` is 1 when "USB debugging (Security settings)" is on. Without it the phone ignores input.
- `src/dock.rs`: the bar is a window owned by scrcpy's window, so Windows keeps it in front of it and closes it along; it never takes the keyboard.
  It is drawn only when something changes. The card stands in for the window while the phone is looked for.
- Inside the window of IVY Toolbox: the page keeps a place free (`#tplace`) and tells the program where it is in real pixels (`slot`). The bar's
  thread lays scrcpy's window exactly on it, without a frame and owned by our window, so it moves, minimizes and stays in front along with it. It is not made
  a child window, because SDL gives the keyboard only to a window that is in front itself (read in its source, not tried). Nothing of the page can lie in front of it, so for the search and other pages the place is taken
  away and the window hides. **Windows destroys owned windows with their owner:** `dock::let_go` has to run before ours closes.
- While our window is moved or resized, Windows paints the phone's live picture into it (`DwmRegisterThumbnail`, `ride_on`), and the real window waits beside the monitors: two
  windows of two programs never move in the same picture of the monitor. Measured with the test `sticks`: 4 to 13 pixels behind before, 0 now.
- Dragged in: `EVENT_SYSTEM_MOVESIZESTART` and `END` of scrcpy's window, with the pointer over ours and nothing in between. Pulled out: the page cannot hand a mouse
  button that is down to another window, so the bar's thread carries the window after the pointer until the button is up (`carry`).
- Picture: H.265, as it needs a good third less than H.264. A start that fails is tried again with H.264 (`plain`). Recordings are always H.264, which every player knows.
- `ADB_BURST_MODE=1` makes adb faster (41 instead of 26 Mbit/s here) but after a stream was cut off nothing came through any more. **Do not use it.**
- Measured on 2027-01-01 with a POCO X8 Pro (Android 17, HyperOS 4), the PC in 2.4 GHz Wi-Fi: adb carries about 26 Mbit/s, pings take 2 to 200 ms. At 1920 pixels, 15 Mbit/s and up to
  120 pictures a second scrcpy takes 0.17 % of the processor (Ryzen 7 9800X3D) and 126 MB, each adb 4 MB and about 0.1 %.
- Phone Wi-Fi off for 15 seconds, measured on the same phone: the loss is noticed after 5 to 6 seconds, and the picture is back 4 seconds after the Wi-Fi is. Android 17 leaves wireless debugging
  on meanwhile (`adb_wifi_enabled` stays 1); older versions may switch it off, then the page says so.
- The camera app and the Wi-Fi scanner take the code for pairing for a Wi-Fi network and try to join it, which cuts the Wi-Fi off for a while. Only the scanner inside "Pair device with QR code" is right.
- Sound: with scrcpy's own 50 ms in reserve it ran dry again and again in 2.4 GHz Wi-Fi, and its speed was changed by up to several percent to get back to 50 ms (heard as distortion). With 120 ms
  it was dry in 5 of 9 seconds, with 200 ms only 33 ms were missing in 29 seconds, at 1920 pixels and 15 Mbit/s with the whole picture moving. To look at it: `-Vverbose`, lines `[Audio] Buffering`.
- "Its own screen stays dark" is switched while the picture runs, with scrcpy's own shortcuts sent to its window (`Dock::dark`): hold + O for dark, hold + Shift + O for on. So scrcpy knows and puts the screen on
  again in the end. SDL drops a Shift that Windows does not know to be down, so it is set in the shared key state for 60 ms. **Do not use `cmd display power-off`:** it switches off one level deeper, scrcpy does
  not undo it, and the phone stays black until `cmd display power-reset 0`.
  **"On" for Android is not light:** scrcpy's command switches the display on past Android's brightness control, and on phones by Xiaomi, OPPO and vivo the backlight then stays at 0 until the brightness changes
  (scrcpy issue 6570). `dumpsys SurfaceFlinger` says `powerMode=On` all the same. So the brightness goes one step up and back half a second later (`light` in `adb.rs`), and a small watcher on the phone (`guard`) does it when the
  line to the PC ends. Every two seconds the PC touches a file there; when that stops for ten seconds, the watcher ends scrcpy's part on the phone, which puts the display on. Measured until there is light: IVY Toolbox ended
  like in the Task Manager 2.8 s, shutdown signal 3.3 s, everything on the PC frozen at once 11.7 s. Use `settings put system screen_brightness`, whole numbers: `cmd display set-brightness` does not give the old value back on HyperOS. To see real light on a Xiaomi:
  `logcat | grep MI_DISP_EVENT_51_BRIGHTNESS`. Switching the display holds the picture for 0.2 to 0.3 seconds; that is the phone's hardware. When a window is opened anew, the old one puts the screen on a moment after the new one put it out, so dark is said once more after 1.8 seconds.
- Keeping the phone's Wi-Fi from napping (`cmd wifi force-hi-perf-mode`) is refused without root.
- The page draws the settings anew only when something in them changed, and nothing while a mouse button is down: otherwise clicks land on a switch that is just being replaced.
- `src/lock.rs`: the power button with a code. The code is kept by Windows' own encryption (DPAPI, with the phone's name mixed in) in `data/touch/code.bin`, goes to the phone through the shell's input and never through a command line,
  a log, the settings or the page's state. One `script` does it all on the phone: awake and open means sleep; otherwise wake, `wm dismiss-keyguard`, look once more that the lock screen shows (`dumpsys window policy`, `showing=true`) and
  nothing lies in front of it, then `input text`. `code.tried` is written before and removed after, so a code that failed is never tried twice. `cmd lock_settings verify --old` tells whether a code is right when it is saved.
  The test `rehearsal` plays all cases on the real phone with stand-ins for every command that does something. **Never test with the user's code.**
- The slider with the sun: a black window over scrcpy's (`veil` in `dock.rs`), see-through and invisible to the mouse. scrcpy has no brightness of its own, so it only gets darker. While our window is moved, the painted picture
  (`ride_to`) gets darker instead.
- The page's browser part goes into economy mode (`App::thrift`) while the window is minimized or covered. Not merely behind another program: it throws away what the glass needs for the next picture.
- On this PC the phone picture over 2.4 GHz Wi-Fi made the wireless mouse stutter (2027-01-01: 20 stops of 13 to 42 ms in 53 seconds of movement, processor and drivers idle). In the 5 GHz Wi-Fi it was gone, seen by the user.
- Measuring the mouse: Windows 11 hands raw input to programs in the background only every 8 ms, so a recorder there always sees 125 Hz. A low-level hook sees every report.
- The pin: `top` keeps the phone's floating window in front, `front` keeps ours in front while the phone sits in it (`App::pinned`). Windows takes owned windows along. Both are the program's to change, like the side, because the bar has the button too.
- To measure: run scrcpy by hand with `-Vverbose --print-fps` while the notification shade goes up and down. Single runs differ a lot; compare several in turn, and read what the phone answers to every command.
- Recording is a second scrcpy without a window, ended with Ctrl+C on its hidden console, or the film would have no end and not play.
- The settings are saved with `Shared::aside`: no light is told, and presets do not carry them.
- `cargo test --lib -- --ignored --nocapture network` asks the network, `engine_works` fetches scrcpy and starts our adb, `bar_shows` shows the bar on a stand-in.
  `IVY_SAMPLE=target/preview/sample.json cargo test --lib -- --ignored sample` also writes the whole page as `.html`, to open in a browser.

## Floating Taskbar

A program of its own, `IVY Bar.exe` (`src/bin/ivy_bar.rs`, `src/bar`, page in `ui/bar`), so neither it nor IVY Toolbox goes down with the other.

- It stands in for the taskbars of Windows (`taskbar::Curtain`): they are kept layered at alpha 0 with clicks going through, and go on working unseen, so the Windows key does what it always does. The
  property `IvyHolds` on the window `IvyBarDesk` says so; while it is there Taskbar Fix lets go of them (`bar::stands_in`). Three ways back: the bar lifts the curtain when it ends; a second copy of the program
  (`--guard`) waits for it to end in any other way, or to stop answering; and Taskbar Fix frees any it finds unseen that nobody holds. Checked by killing the bar: back within two seconds.
- Another look glides (`Press::glide`): numbers and colors of the glass move a part of the way in each picture of the monitor. While the bar is hidden it changes at once.
- One window per bar (`view.rs`), made with Windows.UI.Composition: Windows' acrylic (`CreateHostBackdropBrush`), then the glass, then the page, all on one hook that slides and fades.
  WebView2 is hosted without a window of its own (`ICoreWebView2CompositionController`), so the mouse is handed on by hand and the keyboard never goes to the bar. That also makes the
  click the last input of our process, without which Windows refuses `SetForegroundWindow`.
- Clicks beside the glass go through: `WS_EX_TRANSPARENT` is switched with the place of the pointer, every 12 ms near the bar, otherwise every 50.
- The glass (`glass.rs`): DXGI desktop duplication, a copy of the strip behind the window, blur by halving and doubling, then one shader with distances to rounded boxes. Pieces that come
  close flow together. `WDA_EXCLUDEFROMCAPTURE` keeps the bar out of its own picture, **and so out of every screenshot**; "Show in screenshots" uses the acrylic instead.
- **The very first duplicated picture can be empty** (`LastPresentTime` 0): it is skipped, or the glass is black until something moves.
- **Windows reports our own drawing as a change of the monitor**, although the bar is left out of the picture. The glass then drew itself 165 times a second over a still picture. So the new
  copy is compared with the old one on the card (`differ`, an occlusion query) and nothing is drawn when they are the same.
- An upright monitor is copied lying down: `upright` for the shader, `lying` for the changed places; a test checks that both mean the same.
- The page moves everything with springs (`bar.js`) and sends the places of the glass in every picture while something moves; when all is still no script runs.
- Writing is dark or light by what is behind it, for the left end, the middle and the right end alone (`Pane::brightness`, a few times a second).
- Live previews are DWM thumbnails; Windows paints them over the glass and the page.
- `data/bar/bar.json` holds the settings and which programs are pinned. **Never put it into `config.json`, that file is public.** The pins are taken over once from the Windows taskbar.
  IVY Toolbox writes that file and sends `reload` (`bar::change`, `WM_COPYDATA` to the window `IvyBarDesk`).
- A page that fails or never answers is made anew with a new browser part. It happens when the bar is started while another one is just ending.
- Measured on 2027-01-01 with a bar on each of the three monitors, browser part included: 0.3 % of the processor while they show and a wallpaper moves, about 1.4 % for the program alone while much moves behind all three, and about 180 MB (54 MB its own). Measure by cycles (`QueryProcessCycleTime`): many short naps hardly show up in the usual processor time.
- A window has to exist for a moment before it gets an icon (`Steady` in `apps.rs`). A test that opened and closed a window all the time kept three pages moving and took 7 %.
- A page that was never shown has to be sent to sleep as well, or it goes on drawing unseen.
- To look at it: `cargo build --bin ivy_bar`, then with `IVY_BAR_TEST=1` `--stay` never hides it, `--seen` lets it be photographed (the glass then looks behind itself only once), `--look frost`, `--for 20`,
  `--say "{\"cmd\":\"test\",\"what\":\"looks\"}"` (also `start`, `type calc`, `all`, `looks icons`, `looks start`, `looks place`, `menu`, `peek`, `mouse`). Development builds read `ui/bar` from the project, so the page changes without building.
- **Always set `IVY_BAR_TEST=1` for tests.** Only one bar runs at a time, and without it the orders of a test go to the one the user has open and change or close it. Orders with `test` go to
  the main monitor only: a Start menu on each of three monitors would take the keyboard from the others.
- The Start menu (`start.rs`, `ui/bar/start.js`) is one more piece of the same glass. What it finds is in `find.rs`, looked up by a thread of its own; pictures are asked for when they can be seen.
  Apps: `shell:AppsFolder`, then the lists of Steam (`appmanifest_*.acf`), shortcuts of the desktop and the Start menu, and Windows' list of installed programs for what has no shortcut (games of Epic by their address; others by a program with a window in their folder). Keys with a path in them are written like those of the windows in the bar, or a pin would not find its window; `same_keys` renames the ones of older versions.
  Files: SQL to the index of Windows Search over OLE DB (`Index`), about 0.2 s; folders of the user the index is told to skip are read by ourselves. The page may only open files it was shown (`Clerk::file`).
  Uninstall: `remover` finds the entry by folder or icon **and** name, and offers nothing when that is not clear; then Windows' own list opens. Apps of the Store go through `PackageManager`. Tests: `real_find`, `real_open` (IVY_OPEN), `real_remove` (only a package called IvyRemoveTest).
  While it is open the window has the keyboard (`View::take_keys`), on closing it goes back to the window before. It closes on `WM_ACTIVATE` of another window.
  Enter opens the first hit, so the search must not guess: letters that are left out count only close together and from the start of a word.
- `data/bar/used.json` holds which apps are opened how often. Like `bar.json` it is never uploaded.
- A message posted while the bars are being made is lost (WebView2 waits with a loop of its own), so what the thread found is also fetched with the timer.
- Hidden, a bar comes up when the pointer is `reach` pixels from the bottom of its monitor; `pace` stretches the springs, `linger` is how long it stays.
- The panels (`ui\/bar\/panels.js`, `panels.css`) are more pieces of the same glass. `quick.rs` (radios, power, media, sound), `wifi.rs`, `sound.rs`, `notes.rs` (notifications, do not disturb, focus) each have a thread that sleeps while its panel is closed.
  Undocumented but long stable: `IPolicyConfig` chooses the speakers, `IQuietHoursSettings` switches do not disturb, `IRadioManager` airplane mode. A network that could not be joined is forgotten again, unless Windows knew it before.
- `data\/bar\/focus.json` holds a running focus timer, so do not disturb is switched back off also after a crash. What notifications say is never written anywhere.
- Icons next to the clock (`tray.rs`): programs send them to the first window called `Shell_TrayWnd`. While the Windows taskbar is hidden, one of ours lies above Explorer's, reads along and **hands everything on**, so Explorer's own list stays whole.
  It starts once Explorer has run for 25 s, and ends itself when Explorer's taskbar is gone. Whoever looks for the real taskbar has to use `tray::of_explorer`. Never with `IVY_BAR_TEST`. The order `tray_report` writes what it has to `data\/bar\/tray.json`; delete that afterwards.
- Brightness: the bar asks IVY Toolbox (`WM_LIGHT`), which alone talks to the monitors.
- Tests against the real PC, all ignored: `real_profiles`, `real_sound`, `real_quick`, `real_notes`. None switches Wi-Fi or airplane mode.

## IVY AI (the Claude app in the window)

`src/claude.rs` moves the window of the real Claude app onto the place the page keeps free (`#aiplace`, command `claude`/`slot`, in real pixels).
Nothing in that window is read and nothing is sent to it. A Claude sign-in or chat of our own is out: Anthropic's terms do not let other
programs offer one (code.claude.com/docs/en/legal-and-compliance).

- Found by class `Chrome_WidgetWin_1`, edges to pull at, no owner, and the path of its program: `WindowsApps\Claude_…` or `AnthropicClaude`. Claude Code
  in a terminal is called `claude.exe` too. Opened through `shell:AppsFolder\Claude_pzs8sxrjxfjjc!Claude`.
- **Claude's window is not owned by ours**, unlike the phone's. Windows destroys owned windows with their owner, so a crash here would take
  Claude's window along. The test destroys our window and checks that the other one lives on.
- So the order of the two is kept by hand. `together` sits in front of our window's own procedure (`SetWindowSubclass`): when Windows is about to bring ours to
  the front (`WM_WINDOWPOSCHANGING`), Claude is put into that very place and ours right behind it, in the same step. `hwndInsertAfter` is a real
  window there, not `HWND_TOP`; using `HWND_TOP` instead is refused to programs in the background. The other way round the event `EVENT_SYSTEM_FOREGROUND` does it.
- Its frame stays. Windows with edges to pull at have about 7 invisible pixels left, right and below; `around` adds them, so that the visible part fits exactly.
- Another page, or our window minimized: hidden with `SW_HIDE`. Shown by its user meanwhile (icon beside the clock): `News::Called`, and the page opens.
  Hidden by Claude itself means closed. Maximized, or carried away by its title bar: it floats again (`News::Left`).
- The magnet: one hook for all windows listens to `EVENT_SYSTEM_MOVESIZESTART` and `END` (rare, so it may always run). Is it Claude's main window, a timer looks every 30 ms whether it is
  carried (`carried`: pulling at an edge is not) with the pointer over ours and nothing in between (`dock::above_at`). `State.over` opens the page and lets the place glow; `News::Came` means dropped. It
  flies in with the curve of the phone (`fly`), then `landed` counts up and the page throws sparks. Carried around inside and let go there, it snaps back. While it is in the hand it is never docked.
- Moved by hand, our window takes Claude's painted picture along (`DwmRegisterThumbnail`, as with the phone). Resized, Claude follows by itself: beside the monitors Chromium may
  stop drawing after a moment, and needs about 250 ms to go on, measured with Edge.
- Claude cannot get smaller than 616 x 408 with its edges (asked with `WM_GETMINMAXINFO`). For less room the page says so.
- An idle worker has no timer and only the hook of the magnet. It looks for Claude twice a second only while the page is open and there is no window.
- `config.json` has three switches about it (`ai`), nothing else. Presets do not carry them.
- `IVY_EDGE=<empty folder> cargo test --lib -- --ignored --nocapture lies_in_ours` plays everything with a window of Edge, which is built like Claude's.
  `the_real_one` does it with the real Claude for about three seconds. Tell the user before: it moves their window.

**Claude in the theme ("Sync theme").** Claude Code lets add-ons ("mods") set a session's theme: colors, a scene behind the whole window, and how its panels frost it.
That is the official way; the app itself is never changed and nothing is put into it from outside.

- `assets/claude-mod` is the add-on. `src/wear.rs` lays it into `~/.claude/skills/ivy-look` when the switch is turned on for the first time (with `where.json`, which says where our files are).
  Turned off it stays, because a session only takes on an add-on when it starts; `remove` deletes it. New sessions load it by themselves, open ones after a restart. It themes Code sessions; other pages of the app are not reached.
- Two files in `data/claude` (never uploaded): `look.json`, written when something about the look changed, and `now.json` with `inside`, `rev` and `beat`. The add-on reads the small one every
  0.3 s. The page sends a new parcel at most 120 ms after a change, also while a slider is pulled (measured over all 59 themes: 76 ms in the middle, 92 ms at most, none missed). `beat` is renewed every 10 s while Claude is docked; older than 35 s means we crashed, and Claude gets its own look back.
- `ui/aiglass.js` makes the parcel. `Pen` has the commands of a canvas, but writes down an SVG: the same `paintScene` paints for both. Claude takes 131,072 characters at most (and writes it
  out longer), so tiny things (stars, rain, windows of a city, streaks) become long lines of points, glows become wide faint lines, letters stay letters, and are thinned out until it is below 88,000. Compared with the canvas for all themes: at most 5 of 255 apart on average.
- The scene is cut to the place Claude has in the window, so the landscape goes on behind it without a seam. Three stripes at its foot hold the colors of the lights; the water reads them there and never
  shows them (a mod may send a shader eight numbers only).
- `hooks/water.ts` is `LOOK` and `WAVES` of `ui/glass.js` in the shader language of Claude Code. Change both together.
- Our glass is darkened (`dim`) and colored (`a`); Claude's can only be tinted, so `claudeLook` works out one tint with the same result.
- `hooks/make-colors.js` and `.d.ts` come from Claude Code's skill `plugin-authoring` and stay as they are; copy them anew when Claude changed its design. It lists what is wrong with a theme; "Desktop won't paint
  this theme" must never appear (checked for all 59 themes, day and night). A new thing in `THINGS` that uses another command of the canvas needs that command in `Pen`.
- Checks: `claude plugin validate assets/claude-mod` and `claude plugin test assets/claude-mod`.

## IVY Frost

- `src/cooler.rs` talks to the screen, `src/frost.rs` plays and holds the library, `src/overlay.rs` draws the numbers,
  `src/media.rs` and `src/video.rs` turn any picture, GIF or video into a PNG or a looping MP4 (with Windows' own codecs).
- `src/loops.rs` draws our own animations. Add one there (everything must move in whole turns per loop, a test checks
  the seam), then `cargo run --release --bin mkloops -- write app/media/ivy <id>`.
- `trccframes` brought over TRCC's 120 frames, `clips` checks a folder of videos for visible jumps.

The screen, over WinUSB: write 64 bytes (`12 34 56 78`, byte 56 = 1) and read 64 bytes; byte 24 is the model.
A picture is a 64-byte header (`12 34 56 78`, byte 4 = 3, width at 8, height at 12, byte 56 = 2, length at 60,
all little endian) and 320 x 320 pixels of 16 bits (RGB 565, high byte first). About 80 pictures per second go through.
Without new pictures the screen soon shows its own logo again, so the last one is repeated every 0.3 s.
Only one program can hold the cooler; while TRCC runs, IVY Frost waits.
A program stopped in the middle of a picture leaves the screen counting pixels; `Cooler::open` hands it the rest.

## How the light is spoken to

Packets go out in 64-byte HID reports (report id 0). The checksum is the sum of all bytes before it.

| What | Bytes |
| --- | --- |
| Live picture | `S C` length (2 bytes) id `80`, then `first R G B last` per zone, checksum |
| Command | `R B` length id command, data, checksum |

Commands: `82` read info, `85` built-in animation (kind 2 = moving, 3 = sound; number 0 to 6),
`87` brightness, `8A` speed (0 = fastest), `8B` sound sensitivity, `93 00` stop the controller from typing its web address.
Lamp 1 is at the bottom right, lamp 71 at the bottom left. All 71 zones at 60 pictures per second work.

## Taskbar Fix

- `src/taskbar.rs`: one thread looks where the pointer is, every 5 ms in the lower 60 % of a monitor, otherwise every
  10 ms, and keeps a `Watch` for each taskbar. `step` decides (no Windows in it, so it is tested), `Bar` does. The settings
  are the same for all. "On every monitor" is `MMTaskbarEnabled` of Windows itself (`set_everywhere`).
- Opening and closing: message `0x05D1`, always to `Shell_TrayWnd`, with the monitor. Microsoft does not document it. For
  the main monitor 1 opens and 0 closes, and it stays open. For the others (`Shell_SecondaryTrayWnd`) 1 takes the taskbar
  away and 0 brings it back, so both are sent; Windows closes it itself half a second after the pointer left it. If a
  taskbar does not listen, the module leaves it alone for 5 seconds.
- `EnumWindows` never lists `Shell_TrayWnd`, and leaves the other taskbars out for up to ten seconds after they were
  opened. Going from one to the next with `FindWindowEx` can run in circles, because opening one changes their order.
  `Bar::all` uses both and keeps the ones it knows for as long as they exist.
- While a taskbar slides down, or just after, Windows may ignore the message to open. The module asks again (`TRIES`).
- Gliding (`Picture`, `glide`): the taskbar cannot be moved, so a live picture of it (a DWM thumbnail, which shows it also
  at alpha 0) moves up in a window that ends with the monitor. Then the real one comes in behind it in 90 ms and the
  picture goes in 80 ms, because the blur behind the icons is missing in the picture. Clicks are for the real taskbar
  from the start (alpha 1). `DwmFlush` keeps it in step with the monitor.
- Fading (`State::Fading`, `sink`): 200 ms after the pointer left, before Windows begins to close anything (220 ms at the
  earliest), a still picture takes the place of the taskbar, which is closed unseen underneath. Still, because Windows
  trims a taskbar it closes, and a live picture with it. It is taken from the screen, so it is the same to the pixel.
  Coming back turns it round, or opens the taskbar again when Windows is done closing it.
- Windows keeps the blur of a taskbar until something about it changes, so after a picture stood behind it the alpha is
  moved a little (`polish`). Without that the colors of the icons stay in the blur.
- Once it was unseen a taskbar stays layered until it is hidden: making it layered while it can be seen lets it blink.
- The jump: a hidden taskbar lies 2 pixels inside its monitor and 46 on the one below, so Windows counts it to that
  one and gives it its scaling (here 125 % instead of 100 %). Coming up it gets the right scaling back, and the icons
  slide to their new places for about 600 ms. That time does not depend on "Animations in the taskbar", and Explorer does
  not let the hidden taskbar be parked elsewhere (it is back within 7 ms).
- So it opens unseen (layered, alpha 0, clicks go through) as soon as the pointer is near or the Windows key goes down,
  and gets its alpha back after `SETTLE`. Only the main taskbar can wait unseen like that; the others
  open when they are reached. Without a difference in scaling and without gliding nothing is hidden at all.
- While it waits unseen, Windows holds it for open: a program that blinks for attention does not bring it up then.
- A program ended by force in just that moment leaves the taskbar unseen. `start` repairs that, `stop` prevents it.
- While something is full screen on its monitor, Windows takes the taskbar out of the front, even when another window
  covers that. `Do::Open` brings it to the front and puts it back after.
- Tests on the real taskbar take the pointer and cover the main monitor for some seconds:
  `cargo test --lib -- --ignored --nocapture --test-threads 1 taskbar::tests::real_`. Close IVY Toolbox first.
  `GLIDE_MS=300` and `FADE_MS=300` let them glide and fade, `OTHERS=1` leaves the main monitor out.
