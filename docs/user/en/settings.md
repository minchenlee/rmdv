---
title: Settings and themes
description: What each setting does, and how to add your own theme.
---

Press <kbd>⌘,</kbd> to open Settings. Changes apply at once.

## Appearance

| Setting | Does |
|---|---|
| Match system appearance | Uses one theme in light mode and another in dark mode |
| Theme | Click a theme to use it |
| Soft syntax colors | Makes the colors in code calmer, in any theme |
| Window glass, Glass opacity | Lets the desktop show through the window (macOS) |
| Font size | Same as <kbd>⌘+</kbd> and <kbd>⌘-</kbd> |
| Line spacing | Compact, Default or Relaxed |
| Text font | The font for the words of a document, from the fonts on your computer. Code and math keep their own. Bold text stays in the default font when yours has no bold |
| Chinese font | The font for Chinese characters, in code too. Characters it lacks use the default font |
| Chinese characters | In the default font, the shapes of characters that Simplified and Traditional Chinese share, such as 芯 and 片. Auto follows the first Chinese language in your system settings; without one, the shapes are Traditional |
| Toolbar | Always there, or only when the pointer is at the top edge |

## Reading

| Setting | Does |
|---|---|
| Reading width | Narrow, Default, Wide or Full |
| Smooth scrolling | Makes jumps glide; off while the system reduces motion |
| Link previews | Shows the first lines of a note when you rest on its link |
| Mark what changed | [Marks](changes.md) what is new since you last read; off deletes the record |
| Status footer | Shows word count and reading time |
| Show hidden files | Same as <kbd>⌘⇧.</kbd> |
| Mindmap auto-center | Keeps the selected box in view |
| Scroll pans the mind map | Scrolling moves the map instead of zooming |

## Agent & CLI

| Setting | Does |
|---|---|
| Focus window on agent navigation | Brings rmdv to the front when a [command](cli.md) opens a file |
| Command-line tool | Installs the `rmdv` command (macOS and Linux) |

## Advanced

| Setting | Does |
|---|---|
| Themes folder | Opens the folder for your own themes |
| Preferences file | Shows where rmdv keeps these settings |

## Themes

rmdv has 41 themes. The 12 main ones come first in Settings: One Light and Dark, macOS Light and Dark, GitHub Light and Dark, Solarized Light and Dark, Gruvbox Dark, Nord, Dracula, and Tokyo Night. The other 29 follow, such as Catppuccin, Rosé Pine and Everforest.

## Add your own theme

Run `rmdv theme dir` to see where themes go. Save a file there that ends in `.toml`:

```toml
name = "My Theme"
dark = true
extends = "one-dark"

[ui]
bg = "#1f2430"
accent = "#e5a06b"

[syntax]
keyword = "#c678dd"
```

`extends` names one of the 12 main themes. Anything you leave out comes from that theme. rmdv shows the new theme in Settings, and follows the file while you change it.

You can also bring a theme from VS Code or Base16:

```sh
rmdv theme import my-theme.json
rmdv theme import my-base16.yaml
```
