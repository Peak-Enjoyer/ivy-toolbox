# IVY Toolbox

Windows program (Rust) with twelve apps: IVY Light, Side Monitors, IVY Frost, IVY Glow, IVY Halo, IVY Bright, Floating Taskbar (`IVY Bar.exe`, a program of its own), Taskbar Fix, IVY Volume, IVY Gear (IVY Mouse and IVY Keyboard), IVY Touch (the phone) and IVY AI (the Claude app in the window). `TECHNICAL.md` has the technical notes, `README.md` is the front page on GitHub, `README.txt` the full guide.

## Backup rules (set by the user, always follow them)

- **Every change:** commit it and push it to GitHub right away, with a short message in plain words. Do not wait to be asked.
- **Every finished version:** update the version number in the code and in `README.txt`, commit, tag it (`v1.2`), push the tag, and make a GitHub release with an installable `.zip` attached. Always make it a normal release that GitHub shows as "Latest", never a pre-release, and say in its notes what has not been tested.
- **Never upload** passwords, keys, tokens or sign-in files, or original game files. Look through `git status` and `git diff --staged` before every commit. If something like that shows up, stop and tell the user.
- The repository is **public** (set by the user on 2026-12-31): every commit, push and release is visible to anyone, so keep personal data out too. Never change that, never force-push and never delete tags or releases unless the user asks for it.
- To go back to an older version, never rewrite history: bring the old files back with `git restore --source=<tag> -- .` and commit that as a new change.
- Keep `README.txt` correct: what it is, how to install it, how to use it.

## Working on it

- This is the main copy. After every change run `tools/sync-apps.ps1`. It copies the source to `ivy_light_app`, `ivy_side_monitors` and `ivy_frost` next to this folder. Then commit and push all four, and release a new version in all four.
- Never upload `app/data/touch` (scrcpy, which phone is paired, and the encrypted code of its lock screen), never use or write down that code, and never put anything about the phone into `config.json`.
- Never upload `app/data/bar` (which programs are pinned to the floating taskbar and opened how often, and its browser cache). Never put any of it into `config.json`. Test the bar with `IVY_BAR_TEST=1` only, or the orders go to the one the user has open.
- IVY AI only moves Claude's window. Never read what is in it, never touch Claude's sign-in or files (only our own folder `~/.claude/skills/ivy-look`, and only by the user's switch "Sync theme"), and never build a Claude sign-in of our own.
- Never upload `app/media/trcc` (artwork by Thermalright) or `app/data/web` (browser cache with login databases). `.gitignore` keeps them out.
- Never send the mouse or keyboard a command that is not in `TECHNICAL.md`, and never a firmware command. Never write to them for animations.
- Release zips hold the programs (`IVY Bar.exe` included), `media/ivy` and `README.txt`, never `data`.
- The installed program runs from `app/`. Do not move this folder: the desktop shortcut and the start with Windows point at it. Tell the user before closing the program.
