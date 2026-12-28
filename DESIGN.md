# Tarnish design

The document gets the main workspace. A white active tab meets the white toolbar, and a single address field takes focus on a new tab. The centered list below it offers **Open local file**, **Run engine demo** and **Bookmarks**. Shortcuts align right and disappear when the label needs the space.

## Browser controls

Dimensions are egui points. [Navigation and inspection](crates/browser/src/ui.rs) use a 42-point tab strip and a 52-point toolbar. The 34-point address field turns white on focus and gains a 1.7-point blue outline. [Toolbar buttons](crates/browser/src/icons.rs) place a 19-point icon in a 31-point square with a tooltip and a 1.6-point keyboard focus ring.

| Color | Value | Use |
| --- | --- | --- |
| Ink | `#1e2632` | Labels and enabled icons |
| Muted | `#4e5a6b` | Shortcuts, hints and secondary text |
| Accent | `#1956bb` | Focus, primary actions and the latest demo node |
| Hover | `#deeafc` | Hovered commands and the latest node background |
| Selection | `#cde1ff` | Selected text |
| Strip | `#e4e8ee` | Tab strip, borders and inactive buttons |
| Field | `#f2f4f7` | Unfocused address field |
| Panel | `#f8f9fb` | Inspector and library |
| White | `#ffffff` | Toolbar, active tab and workspace |

Proportional type runs from 13 for shortcuts to 14 for commands, 14.5 for addresses and 20 for headings. [Library panels](crates/browser/src/ui/library.rs) use a 22-point title, 14-point inset and full-width blue actions. Below 720 points, the library fills the workspace and the inspector docks below the document.

## Engine demo and README

The [local demo](crates/browser/src/tour.html) centers a 740 CSS pixel column with a 32px heading and 1.5 line spacing for paragraphs. At 500px or narrower the heading drops to 26px and side padding halves to 16px.

**Add paragraph** inserts a pale blue row. The inspector shows the console event above the element list and highlights the newest paragraph. Both use monospace. The [README](README.md) places a [capture of this state](docs/inspector.png) between the pre-alpha limits and the steps to reproduce it.
