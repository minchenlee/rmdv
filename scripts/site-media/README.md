# Website pictures and film

These scripts make the app pictures in `site/assets/` from a real rmdv window.
The film on the home page is drawn; see [below](#the-film). The scripts run on
Linux with a virtual display, so nothing opens on your screen.

Needs: `Xvfb`, `xdotool`, `ffmpeg` (with libwebp), a software Vulkan driver
(`mesa-vulkan-drivers`, `libxkbcommon-x11-0`), and a CJK system font.

    cargo build --release --no-default-features
    export OUT=/tmp/site-media VAULT_PARENT=/home/ada/notes
    scripts/site-media/shots.sh     # about two minutes
    scripts/site-media/encode.sh
    scripts/site-media/docs.sh      # the pictures in the documentation, about a minute

- `operator-guide-changed.md` replaces a note of the folder for the change marks picture.
- `station-visit.md` is the note in the picture of callouts, wikilinks and toggles.
- `week-report.html` and `week-chart.svg` are the web page in the picture of other files.
- `vault/` is the sample folder in the pictures. Tidepool is made up.
- `VAULT_PARENT` is where the folder is copied to. The app shows this path.
  **A `tidepool` folder that is already there is replaced.**
- `SIDES` and `THEMES` limit `shots.sh` to some pictures, for example
  `SIDES=dark THEMES=nord`.
- Look at every picture before you commit it.

## The film

`film/` is a [Mografy](https://github.com/mografy/mografy) project: the rmdv
window redrawn in TypeScript, 1920 x 1200, 60 frames a second, 24.1 seconds. It
has no words of its own, so both languages share it, and it ends on its first
frame.

    scripts/site-media/film/render.sh dev   # open it in the player
    scripts/site-media/film/render.sh       # about ten minutes, writes site/assets/film.*

- Needs Node 22 and `ffmpeg` with libsvtav1 and libx264.
- `scenes/main.ts` is the film: camera, timing and the five steps. `STEPS` at the
  top holds the start of each step; copy the numbers to the `data-at` attributes
  in `site/index.html` and `site/zh-tw/index.html`.
- `scenes/window.ts` draws the window and the notes, `scenes/ui.ts` the diagram,
  the formula, the code and the map.
- `scenes/palettes.json` holds the 12 presets of `src/theme.rs`, and
  `palettes16.json` the 29 themes of `assets/themes/base16` as the app shows
  them. A new theme goes there and into `GRID` in `main.ts`.
- The fonts are copied from `src/assets/fonts` when it renders.
