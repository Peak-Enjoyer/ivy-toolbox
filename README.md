# IVY Toolbox

One Windows program for the lights, screens and mouse of the PC and the lights of the room, in place of SyncLight, TRCC, SignalRGB, HappyLighting, a brightness app, a volume scroller and the program of the mouse.

**[Download the newest version](../../releases/latest)** · [Full guide](README.txt) · [Technical notes](TECHNICAL.md)

## The eight apps

| App | What it does |
| --- | --- |
| **IVY Light** | Light modes for the LED strip behind the main monitor: screen, music, scenes, motion |
| **Side Monitors** | The other monitors glow in the colors of the main one |
| **IVY Frost** | Loops, pictures and live numbers on the screen of the water cooler |
| **IVY Glow** | The RGB lights inside the PC: fans, cooler, graphics card, mainboard, memory |
| **IVY Halo** | The LED strip in the room, over Bluetooth, with a repair mode for damaged strips |
| **IVY Bright** | One brightness for all monitors |
| **IVY Volume** | The mouse wheel at the bottom of a monitor turns the volume |
| **IVY Gear** | The mouse (IVY Mouse): buttons, DPI, macros, profiles, battery and light. The keyboard (IVY Keyboard): live light for every key, changed keys, layers, macros, game mode |

**Sync Presets** set the light strip, the PC, the cooler screen and the side monitors together with one click. IVY Halo stands on its own.

The window has 34 themes (ponies, pastels, classics), each for day and night, a zoom, parts you can pull to any size, and a search for everything.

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
| IVY Gear | the Inphic IN9 mouse with its wireless receiver (USB `248A:5B2F`); the CIY X79 keyboard on its cable (USB `258A:0049`) for the light, any keyboard for changed keys |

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
| Ctrl+K | Search, in the window |
| Ctrl and +, - or the mouse wheel | Everything in the window bigger or smaller; Ctrl+0 for 100% |
| Ctrl+B | Small or wide menu |

## Also in this project

- [README.txt](README.txt): the full guide, with what is new in every version
- [TECHNICAL.md](TECHNICAL.md): how the hardware is spoken to
- To build it: [Rust](https://rustup.rs), then `cargo build --release --bin ivy_light --bin ivy_heat --bin ivy_ram`

The phone app for the room strip is a project of its own, `ivy-halo-phone`. The videos and frames of TRCC belong to Thermalright and are not included.
