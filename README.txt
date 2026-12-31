IVY TOOLBOX
===========

Version 3.1.0


WHAT IT IS
----------

One program for the lights and screens of the PC, with four apps in it:

  IVY Light       light modes for the LED strip behind the main monitor
  Side Monitors   the other monitors glow in the colors of the main one
  IVY Frost       loops, pictures and live numbers on the screen of the
                  water cooler
  IVY Glow        the RGB lights inside the PC (fans, cooler, graphics
                  card, mainboard, memory), in place of SignalRGB

The Sync Presets tab sets the strip, the PC and the cooler screen together.


NEW IN 3.1
----------

  - Sync Presets: one set of controls for all four apps.
  - PC Load & Heat: one click picks what everything shows, including video
    memory temperature, and a second cooler picture that is pure color.


NEW IN 3.0
----------

  - IVY Glow, the lights inside the PC.
  - Sync Presets: Screen Ambience, PC Load & Heat, Thunderstorm, Fireplace
    and more, each with its own settings for all four apps.
  - One shortcut (Alt+C) for the screen's colors everywhere.
  - The cooler screen can show the colors of your screen, or the load and
    temperature gauges.
  - Calmer light effects, with a Smoothness setting against flicker.


WHAT YOU NEED FIRST
-------------------

  - Windows 11 (that is what it was made and tested on)
  - IVY Light: the 71-lamp Robobloq strip that came with SyncLight
  - Side Monitors: two or more monitors
  - IVY Frost: a Thermalright Frozen Warframe Pro 360 with its 320 x 320
    screen
  - IVY Glow: a Gigabyte mainboard with RGB Fusion 2. Memory lights need the
    free PawnIO driver (pawnio.eu) and two sticks of one known kind; anything
    else is left alone.

You can use one app without having the hardware of the others.


HOW TO INSTALL
--------------

  1. On GitHub, open this project, click "Releases" on the right and
     download the .zip file of the newest version.
  2. Unzip it into a folder where it can stay, for example
     Documents\IVY Toolbox. Keep all the files together.
  3. Open "IVY Toolbox.exe". Windows may warn about an unknown program,
     because it is home-made and not signed.
  4. Close SyncLight, TRCC and SignalRGB, the programs it replaces. Two
     programs cannot drive the same lights.

Your settings are kept in the folder app\data (in the zip: data), next to
the program.


HOW TO USE IT
-------------

  Pick an app on the home screen, or a tab at the top.

  Alt+W   switches the side monitors on and off (you can change the key).
  Alt+C   puts the screen's colors on the strip, the PC and the side
          monitors. Press it again and everything is as before.

  IVY Glow: click a part in the picture to change just that one. If a color
  looks wrong, change "Color order" at the bottom. For the memory lights,
  install PawnIO, then press "Allow" under "RAM lights".

  Sync Presets: click a card to start it. "Edit" on a card changes its
  settings for all four apps; they are remembered for that preset only.
  "Back to how it was" undoes a preset.

  "Edit" opens with "Everything at once": one set of controls for all four
  apps. PC Load & Heat there has one choice, such as CPU or video memory
  temperature, and the strip, every PC part and the cooler all show it.
  The buttons under its card pick that in one click.
  "Cooler: Color" there turns the cooler screen into one green-to-red color
  like the lights in the PC.

  If lights flicker: Settings, Smoothness. If the strip still flashes white:
  Settings, "Save USB power".


UPDATE
------

Close the program (right-click its icon next to the clock, then quit).
Copy the new files over the old ones, but keep your "data" folder.


REMOVE
------

Switch off "start with Windows" in the program. If you let it read the CPU
temperature or set the memory lights, press "Stop reading the temperature"
and "Stop controlling the RAM" first: that removes the two helpers. Then
close the program and delete its folder.


WHAT IS IN THIS PROJECT
-----------------------

  src, ui, assets     the source code
  app\media\ivy       the 27 loops made for IVY Frost
  app\data            your settings and your own animations
  tools               a script that copies changes to the single apps
  README.md           technical notes: how the hardware is spoken to

  To build it yourself: install Rust (https://rustup.rs), then run
      cargo build --release --bin ivy_light --bin ivy_heat --bin ivy_ram
  and copy from target\release to app:
      ivy_light.exe   as  IVY Toolbox.exe
      ivy_heat.exe    as  IVY Light Temperature.exe
      ivy_ram.exe     as  IVY Glow Memory.exe

  NOT in here: the videos and frames of TRCC (app\media\trcc). They belong
  to Thermalright. If you reinstall on this PC, copy that folder from your
  old installation. Without it, IVY Frost only lacks those videos and
  frames.

  The memory helper contains PawnIO's SmbusPIIX4 module by namazso (LGPL 2.1,
  source: github.com/namazso/PawnIO.Modules). Its license is in
  assets\SmbusPIIX4.COPYING.
