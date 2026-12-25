# Website pictures and recording

These scripts make the screen recording and the app pictures in `site/assets/`
from a real rmdv window. They run on Linux with a virtual display, so nothing
opens on your screen.

Needs: `Xvfb`, `xdotool`, `ffmpeg` (with libsvtav1, libx264 and libwebp), a
software Vulkan driver (`mesa-vulkan-drivers`, `libxkbcommon-x11-0`), and a CJK
system font.

    cargo build --release --no-default-features
    export OUT=/tmp/site-media VAULT_PARENT=/home/ada/notes
    scripts/site-media/shots.sh     # about two minutes
    scripts/site-media/tour.sh      # about 45 seconds, in real time
    scripts/site-media/encode.sh
    scripts/site-media/docs.sh      # the pictures in the documentation, about a minute

- `operator-guide-changed.md` replaces a note of the folder for the change marks picture.
- `vault/` is the sample folder in the pictures. Tidepool is made up.
- `VAULT_PARENT` is where the folder is copied to. The app shows this path.
  **A `tidepool` folder that is already there is replaced.**
- `tour.sh` writes the start of each step to `$OUT/tour.txt`. Copy the numbers
  to the `data-at` attributes in `site/index.html` and `site/zh-tw/index.html`.
- `SIDES` and `THEMES` limit `shots.sh` to some pictures, for example
  `SIDES=dark THEMES=nord`.
- Close other heavy programs while `tour.sh` runs: the recording is not sped up.
- Look at every picture before you commit it.
