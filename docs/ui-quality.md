# rmdv UI quality checklist

What "good UI" means for rmdv, written as questions with a yes or no answer.
Use it to review any change that touches the interface, and update the score
when an item changes state. MDV-062 introduced it on 2026-12-22.

"Before" is `main` at `7a4f0f4`. "Now" is the state after MDV-062. "Checked by"
says how you can repeat the check. Items marked **Mac** need a person to look at
a Mac: they are built and type-checked, but no one has seen them run there yet.

| # | Question | Before | Now | Checked by |
| --- | --- | --- | --- | --- |
| **Colour** | | | | |
| 1 | Is text at 4.5:1 or more on its page, and secondary text at 4.5:1 or more in bundled themes and 3:1 or more in presets? | No: 7 of 29 bundled themes fell below the presets' floors | Yes | `every_bundled_theme_meets_the_presets_contrast_floors`, `every_preset_meets_the_contrast_floors` |
| 2 | Is the sidebar a separate surface from the page in every bundled theme? | No: 0 of 29 | Yes | same test |
| 3 | Do file names in the sidebar use the full text colour? | No, they were dimmed | Yes | screenshot |
| 4 | Are code comments at 3:1 or more in every theme? | No | Bundled themes yes, 7 of 12 presets no | first test above for bundled themes; see "Still open" |
| 5 | Is there a theme that matches the system's own colours and accent? | No | Yes: macOS Light and macOS Dark | screenshot; accent: **Mac** |
| **Light and dark** | | | | |
| 6 | Does the app change when the system switches while it is open? | Not on macOS | Yes | unit tests; **Mac** |
| 7 | Can you choose which light and which dark theme it switches between? | No | Yes, in Settings | `app::pointer_tests::native_look` |
| 8 | Does HTML export with `--theme auto` use the same two themes? | No | Yes | `auto_uses_the_themes_picked_for_light_and_dark` |
| **Window and menus** | | | | |
| 9 | Does the sidebar selection turn grey, and the toolbar dim, when the window is inactive? | No | Yes | screenshot |
| 10 | Does the close button show a dot while there are unsaved edits? | No | Yes | **Mac** |
| 11 | Does a double-click on the title bar follow the system setting (zoom, minimize, nothing)? | No | Yes | unit test; **Mac** |
| 12 | Do show/hide menu items name what a click will do ("Hide Sidebar")? | No, they used a checkmark | Yes | `show_and_hide_items_name_what_a_click_does` |
| **Pointer** | | | | |
| 13 | Do buttons keep the arrow cursor, with the hand only on links? | No | Yes | `app::pointer_tests::native_look` |
| 14 | Do toolbar tooltips wait before they appear? | No, they opened at once | Yes, 600 ms | pointer test |
| **Accessibility settings** | | | | |
| 15 | Does Reduce Motion stop the scroll glide and the sidebar slide? | No | Yes | unit tests; **Mac** |
| 16 | Does Reduce Transparency make the sidebar opaque? | No | Yes | unit test; **Mac** |
| 17 | Does Increase Contrast strengthen secondary text and borders? | No | Yes | unit test; **Mac** |

No animation was added, in line with the decision in MDV-031.

## Pictures

Taken at 2x on Linux with `rmdv screenshot`.

![Catppuccin Latte before and after: secondary text is readable and the sidebar is a separate surface](assets/ui-quality/themes-before-after.webp)

![Settings before and after: a switch to match the system, with a sun and a moon on the two chosen themes](assets/ui-quality/settings-before-after.webp)

![The macOS Light and macOS Dark themes](assets/ui-quality/macos-themes.webp)

![An active and an inactive window: the selection turns grey and the toolbar dims](assets/ui-quality/inactive-window.webp)

## Still open

- **Code comments in seven presets** are below 3:1: One Dark 2.1, One Light 2.3,
  Solarized Light 2.3, Solarized Dark 2.5, Nord 2.2, Dracula 2.7 and Tokyo
  Night 2.1. These presets keep the colours of the palettes they are named
  after, so changing them is the owner's choice.
- **Secondary text in four presets** is above 3:1 but below 4.5:1, for the same
  reason: Solarized Dark 3.4, Nord 4.0, Solarized Light 4.1 and One Light 4.49.
- **The Mac items** above need one trial on a Mac.
- **Long theme names** are cut off on their Settings cards.
