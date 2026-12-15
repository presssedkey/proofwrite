---
name: Proofwrite Website
description: Editorial dark-paper design system for proofwrite.app (site/ only; web/ is locked to Write_On)
colors:
  midnight-ink: "#050a1c"
  midnight-paper: "#0a0f1f"
  midnight-popover: "#121522"
  warm-cream: "#f5d1c0"
  cream-bright: "#fff2eb"
  rose-ash: "#a8999e"
  indigo-muted: "#9a96ab"
  indigo-accent: "#817cd4"
  indigo-hover: "#9792e4"
  indigo-ink: "#b8b4f7"
  hover-tint: "rgba(152, 168, 226, 0.12)"
  mauve-sentence: "#c29abe"
  terracotta-paragraph: "#c88d6c"
  proof-crimson: "#c81042"
  proof-blush: "#ffdce5"
  edge-hairline: "#1f2334"
  edge-lit: "#2e3450"
typography:
  display:
    fontFamily: "\"IBM Plex Mono\", monospace"
    fontSize: "54px"
    fontWeight: 700
    lineHeight: 1.12
    letterSpacing: "-0.028em"
  display-sm:
    fontFamily: "\"IBM Plex Mono\", monospace"
    fontSize: "34px"
    fontWeight: 700
    lineHeight: 1.15
  headline:
    fontFamily: "\"IBM Plex Mono\", monospace"
    fontSize: "32px"
    fontWeight: 700
    lineHeight: 1.25
    letterSpacing: "-0.022em"
  headline-sm:
    fontFamily: "\"IBM Plex Mono\", monospace"
    fontSize: "24px"
    fontWeight: 700
    lineHeight: 1.28
  handwritten:
    fontFamily: "\"Caveat\", cursive"
    fontSize: "20px"
    fontWeight: 400
    lineHeight: 1.45
  title:
    fontFamily: "\"IBM Plex Mono\", monospace"
    fontSize: "19px"
    fontWeight: 700
    lineHeight: 1.35
  body:
    fontFamily: "\"IBM Plex Mono\", monospace"
    fontSize: "15.5px"
    fontWeight: 400
    lineHeight: 1.85
  body-sm:
    fontFamily: "\"IBM Plex Mono\", monospace"
    fontSize: "14px"
    fontWeight: 400
    lineHeight: 1.75
  label:
    fontFamily: "\"IBM Plex Mono\", monospace"
    fontSize: "13px"
    fontWeight: 500
    lineHeight: 1.4
  micro:
    fontFamily: "\"IBM Plex Mono\", monospace"
    fontSize: "11.5px"
    fontWeight: 500
    lineHeight: 1.4
rounded:
  xs: "4px"
  sm: "6px"
  md: "8px"
  lg: "10px"
  xl: "12px"
  window: "14px"
  pill: "999px"
spacing:
  xs: "8px"
  sm: "12px"
  md: "20px"
  lg: "32px"
  xl: "58px"
components:
  button-primary:
    backgroundColor: "{colors.indigo-accent}"
    textColor: "{colors.midnight-ink}"
    rounded: "{rounded.md}"
    padding: "14px 28px"
  button-primary-hover:
    backgroundColor: "{colors.indigo-hover}"
  button-secondary:
    backgroundColor: "{colors.midnight-popover}"
    textColor: "{colors.warm-cream}"
    rounded: "{rounded.md}"
    padding: "12px 22px"
  specimen-card:
    backgroundColor: "{colors.midnight-paper}"
    textColor: "{colors.warm-cream}"
    rounded: "{rounded.lg}"
    padding: "20px 22px"
  command-box:
    backgroundColor: "{colors.midnight-ink}"
    textColor: "{colors.warm-cream}"
    rounded: "{rounded.lg}"
    padding: "10px 10px 10px 14px"
---

# Design System: Proofwrite Website

## Overview

**Creative North Star: "Midnight Notebook"**

Governs `site/` (`proofwrite.app`) only. Does **not** govern `web/`, which preserves Jason Fried's `Write_On` spec (`web/**` is excluded in `.impeccable/config.json`).

**Key Characteristics:**
- `700px` prose column (`960px` outer wrapper, `820px` workbench).
- Self-hosted `IBM Plex Mono` for prose/UI; `Caveat` only for hero accent, Overflow, Guide title, and specimen notes.
- Flat tonal surfaces, `1px` full borders, no side stripes or nested cards, WCAG AA (`>= 4.5:1`) everywhere.

## Colors

**The Scoped Accent Rule.** Use `indigo-accent` / `indigo-ink` for words, primary actions, and focus rings; `mauve-sentence` for sentence underlines; `terracotta-paragraph` for paragraph margin dots; `proof-crimson` / `proof-blush` strictly for Proof trim passes. Neutral surfaces step from `midnight-ink` to `midnight-paper` to `midnight-popover` with `warm-cream` body ink and `rose-ash` / `indigo-muted` secondary inks (`>= 6:1`).

## Typography

Self-hosted `IBM Plex Mono` (`400`, `700`, italic) matches the desktop editor; `Caveat` (`400` to `700`) stays strictly on handwritten accents. Use sentence case headings with `text-wrap: balance`, `text-wrap: pretty` on paragraphs, and `tabular-nums` on word counts and shortcut tables.

## Layout

Homepage chapters sit in a `700px` column (`58px` padding, `1px` top dividers). The Guide uses a `230px` sticky sidebar and `700px` reading column (`44px` gap), collapsing at `860px`. Below `560px`, gutters tighten to `14px` and the header scales to fit `390px`.

## Elevation & Depth

Flat tonal layering with `1px` borders. Only `.workbench-shell` carries a shadow (`0 24px 64px rgba(0, 0, 0, 0.52)`).

## Shapes

Use `xs` (`4px`) for micro badges, `sm` (`6px`) for keycaps and chips, `md` (`8px`) for buttons, `lg` (`10px`) for specimens, callouts, and command boxes, `xl`/`window` (`12px` to `14px`) for panels, and `pill` (`999px`) for pills.

## Components

- **Header**: Unpinned `74px` bar (`44px` icon + `19px` brand, 3 links: `Guide`, `Source`, bordered `Download`).
- **Buttons**: `button-primary` for main CTAs; `button-secondary` for secondary actions.
- **Workbench**: Simulated editor with `PROOF`/`Overflow` chips, `[data-text]` underlines, margin-dot paragraph group, ghost line, and Overflow drawer.
- **Command Box**: Flex row with scrollable `<code>` and non-overlapping `Copy` button.

## Do's and Don'ts

### Do:
- **Do** restrict this design system to `site/` (`proofwrite.app`).
- **Do** keep all text and badge contrast at or above `4.5:1`.
- **Do** use sentence case headings, plain periods instead of em-dashes, and full `1px` borders instead of side stripes.
- **Do** scope workbench underlines to `[data-text]` and keep `.ai-pill[hidden]` hidden.

### Don't:
- **Don't** redesign or restyle `web/`. The desktop app preserves Jason Fried's `Write_On` visual spec.
- **Don't** add decorative kickers above `<h2>` headings (only the hero attribution pill above `<h1>` is intentional).
- **Don't** nest bordered cards, drop UI text below `11.5px`, or add external font CDNs or build steps to `site/`.
