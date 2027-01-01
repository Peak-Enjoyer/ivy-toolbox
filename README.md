# IVY Toolbox

One Windows program for the lights, screens and mouse of the PC, the lights of the room and your Android phone, in place of SyncLight, TRCC, SignalRGB, HappyLighting, a brightness app, a volume scroller and the program of the mouse.

**[Download the newest version](../../releases/latest)** · [Full guide](README.txt) · [Technical notes](TECHNICAL.md)

## The twelve apps

| App | What it does |
| --- | --- |
| **IVY Light** | Light modes for the LED strip behind the main monitor: screen, music, scenes, motion |
| **Side Monitors** | The other monitors glow in the colors of the main one |
| **IVY Frost** | Loops, pictures and live numbers on the screen of the water cooler |
| **IVY Glow** | The RGB lights inside the PC: fans, cooler, graphics card, mainboard, memory |
| **IVY Halo** | The LED strip in the room, over Bluetooth, with a repair mode for damaged strips |
| **IVY Bright** | One brightness for all monitors |
| **Floating Taskbar** | A taskbar and a Start menu of liquid glass on every monitor: they bend and soften what is behind them, with your programs, search, live window previews and 13 looks |
| **Taskbar Fix** | A taskbar that hides by itself opens a few pixels sooner on every monitor, glides up and fades out smoothly, and makes no jump when the monitor below has another scaling |
| **IVY Volume** | The mouse wheel at the bottom of a monitor turns the volume |
| **IVY Gear** | The mouse (IVY Mouse): buttons, DPI, macros, profiles, battery and light. Optional: the keyboard on its cable (IVY Keyboard): light for every key, changed keys, layers, macros, game mode |
| **IVY Touch** | Your Android phone in a window, over Wi-Fi: tap with the mouse, type with the keyboard. Floats, or snaps into the program |
| **IVY AI** | The real Claude app inside the window, with your chats and Claude Code. Only its window moves in; nothing in it is read. If you like, it wears your theme and the liquid glass while it is in there |

**Sync Presets** set the light strip, the PC, the cooler screen and the side monitors together with one click. IVY Halo stands on its own.

The window can be made of liquid glass, with moving water behind panels that bend the light, and has 52 themes (ponies, Claude, places, pastels, classics), each for day and night and with its own landscape, a picture of your choice for each, a zoom, parts you can pull to any size, and a search for everything.

## What you need

- Windows 11
- For each app its own hardware; an app without its hardware simply does nothing:

| App | Made for and tested with |
| --- | --- |
| IVY Light | the 71-lamp Robobloq strip that came with SyncLight |
| Side Monitors | two or more monitors |
| IVY Frost | Thermalright Frozen Warframe Pro 360 with its 320 x 320 screen |
| IVY Glow | a Gigabyte mainboard with RGB Fusion 2; memory lights also need the free PawnIO driver |
| IVY Halo | Bluetooth in the PC and a strip that works with HappyLighting (`QHM-9A1C`) |
| IVY Gear | the Inphic IN9 mouse with its wireless receiver (USB `248A:5B2F`); the CIY X79 keyboard on its cable (USB `258A:0049`) (optional) |
| IVY Touch | an Android phone with wireless debugging in the same Wi-Fi; tested with a POCO X8 Pro on Android 17 |
| IVY AI | the [Claude app](https://claude.com/download) for Windows, signed in by yourself |

## Install

1. Download the `.zip` from [Releases](../../releases/latest) and unzip it into a folder where it can stay.
2. Open **IVY Toolbox.exe**. Windows may warn, because it is home-made and not signed.
3. Close the programs it replaces: two programs cannot drive the same lights.

To update, copy the new files over the old ones and keep your `data` folder.

## Shortcuts

| Keys | What they do |
| --- | --- |
| Alt+C | The colors of the screen everywhere; again to go back |
| Alt+W | Side monitors on or off |
| Alt+X | The glow over the main monitor on or off |
| Alt+H | Room lights on or off |
| Alt+T | The phone's window opens or closes |
| Ctrl+K | Search, in the window |
| Ctrl and +, - or the mouse wheel | Everything in the window bigger or smaller; Ctrl+0 for 100% |
| Ctrl+B | Small or wide menu |

## Also in this project

- [README.txt](README.txt): the full guide, with what is new in every version
- [TECHNICAL.md](TECHNICAL.md): how the hardware is spoken to
- To build it: [Rust](https://rustup.rs), then `cargo build --release --bin ivy_light --bin ivy_heat --bin ivy_ram`

The phone app for the room strip is a project of its own, `ivy-halo-phone`. The videos and frames of TRCC belong to Thermalright and are not included.

IVY Touch is built on [scrcpy](https://github.com/Genymobile/scrcpy) by Genymobile (Apache License 2.0). It is not included: the program fetches the official release when you ask it to, and checks it.
