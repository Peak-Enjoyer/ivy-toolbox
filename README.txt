IVY TOOLBOX
===========

Version 2.0.0


WHAT IT IS
----------

One program for the lights and screens of the PC, with four apps in it:

  IVY Light       light modes for the LED strip behind the main monitor
  Side Monitors   the other monitors glow in the colors of the main one
  IVY Frost       loops, pictures and live numbers on the screen of the
                  water cooler
  IVY Glow        the RGB lights inside the PC (fans, cooler, graphics card,
                  mainboard, memory)

The Sync Presets tab sets the strip, the PC and the cooler screen together:
Thunderstorm, Fireplace, Screen Ambience, PC Load & Heat and more.


WHAT YOU NEED FIRST
-------------------

  - Windows 11 (that is what it was made and tested on)
  - IVY Light: the 71-lamp Robobloq strip that came with SyncLight
  - Side Monitors: two or more monitors
  - IVY Frost: a Thermalright Frozen Warframe Pro 360 with its 320 x 320
    screen

  - IVY Glow: a Gigabyte mainboard with RGB Fusion 2. Memory lights need the
    free PawnIO driver; the program asks before it sets anything up.

You can use one app without having the hardware of the others.


HOW TO INSTALL
--------------

  1. On GitHub, open this project, click "Releases" on the right and
     download the .zip file of the newest version.
  2. Unzip it into a folder where it can stay, for example
     Documents\IVY Toolbox. Keep all the files together.
  3. Open "IVY Toolbox.exe". Windows may warn about an unknown program,
     because it is home-made and not signed.
  4. Close SyncLight and TRCC, the original programs. They cannot
     use the strip or the cooler at the same time as IVY Toolbox.

Your settings are kept in the folder app\data (in the zip: data), next to
the program.


HOW TO USE IT
-------------

  Pick an app on the home screen.
  Alt+W switches the side monitors on and off (you can change the key).
  Alt+C puts the screen's colors on the strip, the PC and the side monitors,
  and puts everything back when pressed again.
  Sync Presets: click a card; "Back to how it was" undoes it. "Screen
  Ambience" also shows the screen's colors on the cooler.
  "Edit" on a preset changes its settings for all four apps.
  PC Load & Heat lights every PC part green when idle and red when busy.
  The cooler follows the Look chosen in IVY Glow (for example "Carries on from
  the right side"); IVY Frost can give it a Look of its own.
  SignalRGB and IVY Glow cannot drive the PC's lights at the same time.
  If lights flicker, turn up Settings, Smoothness.


UPDATE
------

Close the program (right-click its icon next to the clock, then quit).
Copy the new files over the old ones, but keep your "data" folder.


REMOVE
------

Switch off "start with Windows" in the program, close it and delete its
folder. If you let it read the CPU temperature, press "Stop reading the
temperature" in the program first: that removes the helper.


WHAT IS IN THIS PROJECT
-----------------------

  src, ui, assets     the source code
  app\media\ivy       the 27 loops made for IVY Frost
  app\data            your settings and your own animations
  tools               a script that copies changes to the single apps
  README.md           technical notes: how the hardware is spoken to

  To build it yourself: install Rust (https://rustup.rs), then run
      cargo build --release --bin ivy_light --bin ivy_heat
  and copy target\release\ivy_light.exe to app\IVY Toolbox.exe and
  target\release\ivy_heat.exe to app\IVY Light Temperature.exe.

  NOT in here: the videos and frames of TRCC (app\media\trcc). They belong
  to Thermalright. If you reinstall on this PC, copy that folder from your
  old installation. Without it, IVY Frost only lacks those videos and
  frames.
