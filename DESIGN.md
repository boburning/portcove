---
name: Portcove
description: Install, update, and play native game ports.
colors:
  play-red: "#c9322b"
  play-red-hover: "#a92b25"
  play-red-pressed: "#7c211d"
  signal-red: "#e23b32"
  selection-cobalt: "#2d5da8"
  selection-cobalt-subtle: "#293b56"
  link-sky: "#a8c7ff"
  focus-gold: "#f2c94c"
  ready-green: "#27995b"
  ready-green-text: "#9bcfb3"
  caution-amber-text: "#edcf88"
  danger-red-text: "#ef8179"
  danger-red-strong: "#f9d8d5"
  graphite: "#17191d"
  graphite-navigation: "#131519"
  graphite-elevated: "#202328"
  graphite-raised: "#282c32"
  graphite-hover: "#30353c"
  graphite-inset: "#191a1d"
  bone-text: "#f2f1ee"
  ash-text-secondary: "#b1b5be"
  ash-text-muted: "#9a9fa9"
  seam-border: "#34383f"
  seam-border-strong: "#535b67"
  control-border: "#606975"
  plastic-paper: "#f5f4ef"
  plastic-elevated: "#fffefa"
  plastic-navigation: "#eae9e3"
  plastic-text: "#262824"
  plastic-border: "#d8d9d0"
  plastic-link: "#285797"
  plastic-focus: "#84691d"
typography:
  display:
    fontFamily: "Geist Variable, Aptos, Segoe UI Variable, Segoe UI, system-ui, sans-serif"
    fontSize: "2.25rem"
    fontWeight: 600
    lineHeight: 0.9
    letterSpacing: "-0.08em"
  headline:
    fontFamily: "Geist Variable, Aptos, Segoe UI Variable, Segoe UI, system-ui, sans-serif"
    fontSize: "1.875rem"
    fontWeight: 600
    lineHeight: 1.2
    letterSpacing: "-0.035em"
  title:
    fontFamily: "Geist Variable, Aptos, Segoe UI Variable, Segoe UI, system-ui, sans-serif"
    fontSize: "1.375rem"
    fontWeight: 600
    lineHeight: 1.15
    letterSpacing: "-0.025em"
  subtitle:
    fontFamily: "Geist Variable, Aptos, Segoe UI Variable, Segoe UI, system-ui, sans-serif"
    fontSize: "1.125rem"
    fontWeight: 600
    lineHeight: 1.15
  body:
    fontFamily: "Geist Variable, Aptos, Segoe UI Variable, Segoe UI, system-ui, sans-serif"
    fontSize: "0.875rem"
    fontWeight: 400
    lineHeight: 1.45
  label:
    fontFamily: "Geist Variable, Aptos, Segoe UI Variable, Segoe UI, system-ui, sans-serif"
    fontSize: "0.8125rem"
    fontWeight: 400
    lineHeight: 1.4
  label-strong:
    fontFamily: "Geist Variable, Aptos, Segoe UI Variable, Segoe UI, system-ui, sans-serif"
    fontSize: "0.8125rem"
    fontWeight: 600
    lineHeight: 1.4
  mono:
    fontFamily: "JetBrains Mono, Cascadia Code, SFMono-Regular, Consolas, monospace"
    fontSize: "0.875rem"
    fontWeight: 400
    lineHeight: 1.45
rounded:
  sm: "6px"
  md: "8px"
  lg: "12px"
  round: "999px"
spacing:
  "1": "4px"
  "2": "8px"
  "3": "12px"
  "4": "16px"
  "5": "20px"
  "6": "24px"
  "8": "32px"
  "10": "40px"
  "12": "48px"
components:
  button-default:
    backgroundColor: "{colors.graphite-raised}"
    textColor: "{colors.bone-text}"
    typography: "{typography.label-strong}"
    rounded: "{rounded.sm}"
    padding: "0 14px"
    height: "40px"
  button-default-hover:
    backgroundColor: "{colors.graphite-hover}"
  button-primary:
    backgroundColor: "{colors.play-red}"
    textColor: "{colors.bone-text}"
    typography: "{typography.label-strong}"
    rounded: "{rounded.sm}"
    padding: "0 14px"
    height: "40px"
  button-primary-hover:
    backgroundColor: "{colors.play-red-hover}"
  button-primary-active:
    backgroundColor: "{colors.play-red-pressed}"
  button-selected:
    backgroundColor: "{colors.selection-cobalt-subtle}"
    textColor: "{colors.link-sky}"
    rounded: "{rounded.sm}"
    padding: "0 14px"
    height: "40px"
  button-ghost:
    textColor: "{colors.bone-text}"
    rounded: "{rounded.sm}"
    padding: "0 14px"
    height: "40px"
  button-ghost-hover:
    backgroundColor: "{colors.graphite-hover}"
  input:
    backgroundColor: "{colors.graphite-inset}"
    textColor: "{colors.bone-text}"
    typography: "{typography.body}"
    rounded: "{rounded.md}"
    padding: "8px 12px"
    height: "40px"
  chip:
    backgroundColor: "{colors.graphite-elevated}"
    textColor: "{colors.ash-text-muted}"
    typography: "{typography.label}"
    rounded: "{rounded.md}"
    padding: "4px 8px"
  button-destructive:
    textColor: "{colors.danger-red-strong}"
    typography: "{typography.label-strong}"
    rounded: "{rounded.sm}"
    padding: "0 14px"
    height: "40px"
  button-destructive-hover:
    backgroundColor: "{colors.play-red-hover}"
    textColor: "{colors.bone-text}"
  cover-card:
    backgroundColor: "{colors.graphite-raised}"
    rounded: "10px"
  nav-item-current:
    backgroundColor: "{colors.selection-cobalt-subtle}"
    textColor: "{colors.link-sky}"
    typography: "{typography.body}"
    rounded: "{rounded.md}"
---

# Design System: Portcove

This file records the visual system of the Portcove desktop app as shipped in
`apps/desktop/src/styles/` and `apps/desktop/src/components/ui/`. The tokens
in `apps/desktop/src/styles/tokens.css` stay normative; where this file and
that stylesheet disagree, the stylesheet wins and this file needs a refresh.
Behavioral and composition contracts live in
[DESIGN-SYSTEM](docs/DESIGN-SYSTEM.md), [THEME](docs/THEME.md) and
[Integrated UI design](docs/INTEGRATED-UI-DESIGN.md); THEME owns the semantic
color roles. The public catalog site (`scripts/public-catalog/catalog.css`)
defines its own small graphite palette with Geist type and is not covered by
these tokens.

## Overview

**Creative North Star: "The Controller Shelf"**

Portcove is a tidy shelf of games in graphite and warm controller plastic.
Surfaces are calm, dark and close in value, so the cover art and the game's
next action carry the screen. Four console color families carry meaning, never
decoration: red for the signature action and for failure, blue for selection
and information, gold for focus and warnings, green for success and checked
readiness.

Controls feel physical but restrained. Buttons carry a small drop shadow and
press down one pixel into an inset shadow when clicked. Nothing glows. Density
is that of a desktop tool: 14px body text, 40px controls and a sidebar that
narrows with the window, enlarging through the native size preference rather
than separate layouts.

The dark theme is the default identity. The light theme is warm
controller-plastic gray with graphite text, never pure white paper. Both
themes carry the same roles and contrast qualifications.

**Key Characteristics:**

- Graphite dark and warm-plastic light themes with identical roles.
- Four meaning color families: red, blue, gold and green, as THEME assigns them.
- Whole-image 2:3 cover frames with metadata outside the artwork.
- Tactile controls: small drop shadow, one-pixel press, no glow.
- One sans family (Geist) at two weights, plus a monospace for paths and codes.
- Lucide line icons at 16px beside labels.

## Colors

A low-contrast graphite stage with four saturated console colors held back for
meaning.

### Primary

- **Play Red** (play-red): the signature primary action (Play, Install or
  Apply). Hover darkens to Play Red Hover; press darkens to Play Red Pressed.
- **Signal Red** (signal-red): the base red. In the dark theme it is the danger
  border on destructive buttons and invalid fields, and a decorative motif
  color. The favorite heart uses lighter red tints, not Signal Red.

### Secondary

- **Selection Cobalt** (selection-cobalt): selected state, the current
  navigation destination, active segmented choice, text selection and the
  hover border on default buttons. Its subtle tint backs selected items. Blue
  also marks informational, staged and running facts.
- **Link Sky** (link-sky): links and selected-item text on dark surfaces;
  Plastic Link replaces it in the light theme.

### Tertiary

- **Focus Gold** (focus-gold): a 3px outline at 3px offset around anything
  with keyboard or controller focus. Plastic Focus is the light-theme value.
  Gold also carries warning facts (attention, setup, available updates) as
  tinted text, and rare emphasis.
- **Ready Green** (ready-green): checked readiness ("Ready to play") and other
  confirmed success, shown quietly as tinted text with an icon.

### Neutral

- **Graphite** (graphite): the workspace background.
- **Graphite Navigation** (graphite-navigation): the sidebar, one step darker.
- **Graphite Elevated / Raised / Hover** (graphite-elevated, graphite-raised,
  graphite-hover): cards, secondary buttons and hovered surfaces, each one
  small step lighter.
- **Graphite Inset** (graphite-inset): input wells, sunk below the surface.
- **Bone Text**, **Ash Secondary**, **Ash Muted** (bone-text,
  ash-text-secondary, ash-text-muted): primary, supporting and tertiary text.
- **Seam Border** and **Seam Border Strong** (seam-border,
  seam-border-strong): dividers and card edges; **Control Border**
  (control-border) outlines inputs to meet non-text contrast.
- **Plastic Paper / Elevated / Navigation / Text / Border**: the light-theme
  counterparts of the graphite neutrals.

Status text uses tinted foregrounds (Ready Green Text, Caution Amber Text,
Danger Red Text) on near-black tinted backgrounds, never full-strength fills.

### Named Rules

**The Role Colors Rule.** Red is the signature action and failure, blue is
selection and information, gold is focus and warning, green is success and
checked readiness. THEME owns this table; a new use needs one of these
meanings, not a mood.

**The Quiet Readiness Rule.** Success is quiet green text with an icon. It
never becomes a filled green button or banner competing with Play.

**The No Affiliation Rule.** The CSS primitives are prefixed `--n64-`, but the
palette is described and extended by role. Never present it as a console
brand's colors.

## Typography

**Body Font:** Geist Variable (bundled), falling back to Aptos, Segoe UI
Variable, Segoe UI, system-ui.
**Mono Font:** JetBrains Mono, falling back to Cascadia Code, SFMono-Regular,
Consolas.

**Character:** One neutral geometric sans carries everything, at only two
weights (400 and 600). Hierarchy comes from size and tight negative tracking
on headings, not from weight contrast.

### Hierarchy

- **Display** (600, up to 2.25rem, 0.9, -0.08em): generated initials inside
  fallback artwork only, sized to the frame; not a page heading.
- **Headline** (600, 1.875rem, 1.2, -0.035em): page titles such as
  "Your library".
- **Title** (600, 1.375rem, 1.15, -0.025em): section headings (h2).
- **Subtitle** (600, 1.125rem, 1.15): card titles and h3.
- **Body** (400, 0.875rem, 1.45): default interface text and navigation.
- **Label** (400 or 600, 0.8125rem, 1.4): buttons, chips, counts, captions
  and metadata.
- **Mono** (400, 0.875rem): file paths, hashes, commands and keyboard hints.
  Paths stay left to right and selectable.

Sizes are the default size. The native size preference enlarges every role
together; layouts reflow rather than clip.

### Named Rules

**The Two Weights Rule.** Only 400 and 600 exist. All bold tokens resolve to
600; do not add 700 or 800.

**The Exact Path Rule.** A real path, hash or command uses the mono face and
forced left-to-right direction. Ordinary messages about paths do not.

## Layout

- **Shell:** a 12rem sidebar (Library, Discover, Activity, then Collections,
  then library location and Settings at the foot), a top bar with breadcrumb
  and the command search, and one scrolling workspace. The shell responds to
  the app window's width: between 47.5rem and 56.25rem the sidebar narrows to
  10.25rem; at 47.5rem or less (with a viewport of at least 672px) it becomes a
  60px icon rail; below 42rem navigation moves into a sheet.
- **Workspace:** content is capped at 100rem. Reading and form columns are
  constrained inside it; the scrollbar stays at the workspace edge.
- **Collection:** covers sit in an auto-filling grid of 2:3 frames with title,
  port name and status/action rows beneath. A compact Rows view shares the
  same status, focus and action variants.
- **Spacing:** a 4px base (4, 8, 12, 16, 20, 24, 32, 40, 48). Page headers
  take 20px below; toolbars and filters use 8 to 12px gaps.
- **Breakpoints:** window container widths of 47.5rem and 56.25rem drive the
  shell; viewport queries at 360px, 480px, 672px, 42rem, 65rem (brand lockup
  and some controls) and 75rem adjust details. 1280×800 is a design reference
  size.

## Elevation & Depth

Depth is mostly tonal: each surface step is a slightly lighter graphite.
Shadows are few and physical rather than atmospheric.

### Shadow Vocabulary

- **Button** (Tailwind `shadow-sm`): the small drop shadow on default and
  primary buttons at rest.
- **Control** (`box-shadow: 0 1px 0 rgba(245, 243, 238, 0.06)`): a hairline
  top highlight on small icon badges.
- **Raised** (`box-shadow: 0 1px 0 rgba(245, 243, 238, 0.06), 0 5px 14px rgba(0, 0, 0, 0.18)`):
  lifted cards and grouped controls.
- **Floating** (`box-shadow: 0 22px 70px rgba(0, 0, 0, 0.42)`): dialogs,
  menus, popovers, tooltips, the command palette, and Discover/collection art
  under the pointer.
- **Pressed** (`box-shadow: inset 0 2px 4px rgba(0, 0, 0, 0.3)`): the active
  state of a button, paired with a 1px downward shift.
- **Cover hover** (`box-shadow: 0 13px 26px rgb(0 0 0 / 33.3%)`): a Library
  cover under the pointer, with a soft blue-gray border.

Light-theme values swap to white highlights and softer graphite shadows.

### Named Rules

**The No Glow Rule.** Depth comes from tone, a hairline highlight or a cast
shadow. No colored glows, neon outlines or blurred color halos.

**The Rare Float Rule.** The Floating shadow belongs to overlays and hovered
Discover/collection art. Ordinary panels and cards never use it.

## Shapes

Gently rounded, never pill-shaped except for status dots and counts. Buttons
use 6px corners; inputs, chips and navigation items use 8px; Library cover
frames use 10px; Discover/collection art, panels and filter groups use 12px. Cover frames are fixed 2:3 with the whole image
contained, never cropped to fill. Borders are 1px seams; the selected tab and
selected button add a 2px underline in their own text color. Disclosure
summaries use a small drawn chevron that rotates on open.

## Components

### Buttons

Tactile and restrained: flat, hairline-lit, one-pixel press.

- **Shape:** 6px corners, 40px minimum height (36px small, 32px extra small),
  14px horizontal padding, label type at 600.
- **Default:** Graphite Raised fill with a Seam Border; on hover the border
  turns Selection Cobalt and the fill steps to Graphite Hover.
- **Primary:** Play Red fill and border for the signature action (Play,
  Install or Apply); Play adds a leading play icon. Darker red on hover and
  press.
- **Selected:** Selection Cobalt Subtle fill, Link Sky text and a 2px
  underline in the text color; used for segmented choices such as
  Covers / Rows.
- **Outline, Ghost, Secondary:** quieter variants for toolbars, card menus and
  secondary actions.
- **Destructive:** a 20% red tint with a red border and pale red text, turning
  solid red with light text on hover. It is visibly distinct from Play.
- **Focus:** a 3px Focus Gold outline at 3px offset, also shown under
  controller input. Forced-colors mode uses the system Highlight.
- **Disabled / Busy:** muted fill and text at 70% opacity; busy buttons are
  also disabled.

### Chips

- **Style:** 8px corners, a Seam Border, Graphite Elevated fill, Ash Muted
  label text and an optional 14px icon.
- **Identity tint:** a chip carrying a platform or edition color mixes about
  9% of it into the fill and 25% into the border.
- **Filter state:** unpressed filter chips are transparent; pressed chips
  show a check icon and a border in the text color.

### Cards / Containers

- **Cover card:** a 2:3 frame (10px corners in Library, 12px in Discover and
  collections), a Graphite Raised backing and a faint blue-gray border.
  The favorite and overflow buttons sit as round dark discs in the top
  corners. Title, port name and the status/action row sit below the art.
- **Panels:** 12px corners, a Seam Border, Graphite Elevated fill and 20px
  padding.
- **Missing artwork:** a controller-icon placeholder or generated initials on
  a neutral tile; never another game's image.

### Inputs / Fields

- **Style:** 8px corners, Control Border, a Graphite Inset well with a small
  inner shadow, 40px minimum height and 12px horizontal padding.
- **Search:** a leading magnifier and a trailing keyboard-shortcut hint in
  mono.
- **Focus:** the shared Focus Gold outline.
- **Error / Disabled:** a danger-red border; disabled fields are muted at 70%
  opacity.

### Navigation

- **Sidebar:** body-size labels with 16px Lucide icons and a count on the
  right. The current destination is a Selection Cobalt Subtle block with Link
  Sky text at 600 weight; others use muted text with a hover tint.
- **Tabs:** text tabs with a count badge; the current tab has Link Sky text
  and a 2px underline.
- **Compact:** the rail hides labels visually but keeps them for assistive
  technology.

### Status line

A small icon and tinted label ("Ready to play", "Game files missing") at the
foot of each cover, beside the one action that applies: Play when ready, or an
outline "Finish setup" when not.

## Do's and Don'ts

### Do:

- **Do** keep one signature red action per view (Play, Install or Apply).
- **Do** show focus with the 3px Focus Gold outline at 3px offset for
  keyboard and controller input.
- **Do** keep artwork whole in its 2:3 frame and put titles and status below
  it.
- **Do** step surfaces by tone (Graphite → Elevated → Raised → Hover) before
  reaching for a shadow.
- **Do** use the mono face only for exact paths, hashes, commands and
  shortcuts.
- **Do** check both themes, reduced motion and the enlarged size for every
  change.

### Don't:

- **Don't** use green as a filled action or banner; readiness is quiet text.
- **Don't** add glows, gradients on controls, or colored halos.
- **Don't** crop, recolor or overlay text on cover artwork to fit a layout.
- **Don't** introduce font weights other than 400 and 600, or a second sans
  family.
- **Don't** describe or extend the palette as a console brand's colors.
- **Don't** add a new palette for a feature; reuse the info, neutral, warning
  and failure roles.
