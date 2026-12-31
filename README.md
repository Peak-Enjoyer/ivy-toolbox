# IVY Toolbox

One program with four parts:

- **IVY Light** replaces SyncLight 2.19.1 for the 71-lamp strip behind the 34" monitor
  (Robobloq controller, USB `1A86:FE07`, model `000501`, firmware 1.7.3).
- **Side Monitors** lets the other monitors carry on the colors of the main one.
- **IVY Frost** replaces TRCC 2.1.4 for the 320 x 320 screen of the Thermalright Frozen Warframe Pro 360
  (USB `87AD:70DB`, calls itself `SSCRM-V2`, model 32).
- **IVY Glow** replaces SignalRGB for the RGB lights inside the PC.

- `app/IVY Toolbox.exe` is the program. Its settings are in `app/data/config.json`,
  files added to IVY Frost in `app/data/frost/`.
- `app/media/ivy` holds our own loops, `app/media/trcc` everything from TRCC (artwork by Thermalright, for own use only).
- `src/modes.rs` holds every light mode: the list at the top, the behavior below.
- `ui/index.html` is the window.

- `src/side.rs` draws the glow on the other monitors ("Side Monitors").
- `src/gpu.rs` reads the graphics card (AMD driver, and Windows' own counter for VRAM).
- `src/heat.rs` and `src/bin/ivy_heat.rs` read the CPU temperature, see below.

## CPU temperature

The Gigabyte board hands it out through its BIOS (WMI `GSA1_ACPIMethod.ZFCGetCurrentTemp`, sensor 2,
found by loading the CPU), but only to administrators. So a helper is installed once, after Windows asks:
`C:\Program Files\IVY Light\IVY Light Temperature.exe` and a task of the same name in Task Scheduler.
It has no schedule, runs only while a mode needs the temperature and stops a few seconds later.
"Stop reading the temperature" in the program removes both.

## Building

    cargo build --release --bin ivy_light --bin ivy_heat --bin ivy_ram

then, with the program closed, copy `target/release/ivy_light.exe` to `app/IVY Toolbox.exe` and
`target/release/ivy_heat.exe` to `app/IVY Light Temperature.exe` and `target/release/ivy_ram.exe` to
`app/IVY Glow Memory.exe`.
`cargo test --lib` runs all modes at extreme settings. `cargo run --bin sheet -- out.bmp [mode ids]`
draws every mode over time, `cargo run --bin probe -- info|screen|sound` checks the hardware.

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

`src/presets.rs`: each preset names a light effect and what the cooler plays. A preset's own settings are kept
as "where in the settings file" to value (`/side/style`), applied when it runs and taken back afterwards.

## IVY Bright and IVY Volume

- `src/bright.rs`: one brightness for every monitor. DDC/CI (VCP code `0x10`) where the monitor answers,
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

## IVY Halo (the strip on the walls), being built

What was read from the real controller on 2026-12-31, without sending it a command:

- Bluetooth Low Energy, advertises as `QHM-9A1C`, no services in its advertisement, public address type.
  Connects without pairing; connecting and listing everything takes about 2 seconds.
- Service `FFD5`: `FFD9` (write, write without reply) and `FFDA` (notify).
- Service `FFD0`: `FFD1` (write without reply) and `FFD4` (notify).
- Service `1800`: the name. No battery, firmware or update service.

That is the layout of the "Triones" controllers, whose commands go to `FFD9`. The commands themselves are not
confirmed yet.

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
