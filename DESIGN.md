---
name: Proofwrite Website
description: Interactive draft examples for proofwrite.app. The desktop editor follows Write_On.
colors:
  paper: "#f7f7ff"
  sheet: "#ffffff"
  ink: "#1c2147"
  body-ink: "#383e61"
  secondary-ink: "#535878"
  pencil: "#4e3db9"
  pencil-dark: "#4837ad"
  pencil-light: "#e6e4ff"
  highlighter: "#ffda57"
  rule: "#cccee4"
  ruling: "#dfdef5"
  sentence: "#994585"
  paragraph: "#964415"
  cut: "#be1746"
  midnight-ink: "#050a1c"
  midnight-paper: "#0a0f1f"
  midnight-popover: "#121522"
  warm-cream: "#f5d1c0"
  cream-bright: "#fff2eb"
  rose-ash: "#a8999e"
  ghost-ink: "#96868b"
  indigo-muted: "#9a96ab"
  indigo-accent: "#817cd4"
  indigo-hover: "#9792e4"
  indigo-ink: "#b8b4f7"
  hover-tint: "rgba(152, 168, 226, 0.12)"
  mauve-sentence: "#c29abe"
  terracotta-paragraph: "#c88d6c"
  proof-crimson: "#c81042"
  proof-ink: "#f08da7"
  proof-blush: "#ffdce5"
  edge-hairline: "#1f2334"
  edge-lit: "#2e3450"
typography:
  display:
    fontFamily: "\"IBM Plex Mono\", monospace"
    fontSize: "68px"
    fontWeight: 700
    lineHeight: 1.05
    letterSpacing: "-0.045em"
  display-sm:
    fontFamily: "\"IBM Plex Mono\", monospace"
    fontSize: "36px"
    fontWeight: 700
    lineHeight: 1.05
  headline:
    fontFamily: "\"IBM Plex Mono\", monospace"
    fontSize: "32px"
    fontWeight: 700
    lineHeight: 1.25
    letterSpacing: "-0.022em"
  headline-sm:
    fontFamily: "\"IBM Plex Mono\", monospace"
    fontSize: "28px"
    fontWeight: 700
    lineHeight: 1.28
  handwritten:
    fontFamily: "\"Caveat\", cursive"
    fontSize: "23px"
    fontWeight: 550
    lineHeight: 1.39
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
    backgroundColor: "{colors.ink}"
    textColor: "{colors.sheet}"
    rounded: "{rounded.md}"
    padding: "15px 22px"
  button-primary-hover:
    backgroundColor: "{colors.pencil}"
  specimen-card:
    backgroundColor: "{colors.paper}"
    textColor: "{colors.ink}"
    rounded: "{rounded.xs}"
    padding: "32px"
  command-box:
    backgroundColor: "{colors.midnight-ink}"
    textColor: "{colors.warm-cream}"
    rounded: "{rounded.lg}"
    padding: "10px 10px 10px 14px"
---

# Proofwrite website

These rules apply to `site/`. Keep the desktop editor in `src/` faithful to Jason Fried's `Write_On`.

## Color and type

Use dark blue ink on pale lavender paper. Reserve yellow for pencil strokes and the selected opening. The demo, Markdown examples and shell commands use the desktop editor's midnight background and cream text. Keep text contrast at 4.5:1 or higher, including faded passages.

Use self-hosted IBM Plex Mono for prose and controls. Use Caveat for handwriting on the headline, example notes, Guide menu and demo. Keep headings in sentence case and UI text at least 11.5px.

## Homepage

- Keep the header and introduction within 1120px. Pair the headline with a short, interactive draft. Let readers change the opening, try another word and revive a ghosted line. Stack the draft below the introduction at 760px.
- Keep the demo within 980px. Place the handwritten prompt above the control it describes and the credits below the demo. Only the editor window casts a shadow.
- Pair each explanation with a draft excerpt. Align the 32px line height with the rules on the paper. Use indigo for words, mauve for sentences, brown for paragraph dots and crimson for Proof cuts. Stack examples below their explanations at 860px.

## Guide

Use the same annotated draft in the introduction. Use a 250px sticky table of contents and a reading column up to 700px wide. Mark the active section with a dot and an indigo tint. At 860px and below, collapse the table of contents above the title. Keep it open if JavaScript is unavailable.

## Shared controls

- **Header**: Use an 82px header with a 44px icon and a 21px wordmark. Link to Tour, Guide, Source and Download.
- **Footer**: The 30px logo and Proofwrite name link home together. The first navigation link leads to Guide on the homepage and Home on the Guide and Tour pages, followed by the remaining page link, Shortcuts, Source, Releases, and MIT License. Center the affiliation note 24px below the links.
- **Buttons**: Use a solid ink button for downloads and an underlined link for the demo.
- **Workbench**: Interactive story with a left alternatives panel (including `? <cue>` steering and an inline `Diff` toggle), an editable Overflow panel on the right, and edge controls for Read, Ghost line, and a sample Proof pass (switching between reversible trim cuts and a read-only argument mark). Stack panels at 760px. Show one in-place sentence swap on first view unless the visitor interacts or prefers reduced motion.
- **Command Box**: Flex row with scrollable `<code>` and non-overlapping `Copy` button.
- **Downloads**: Put the detected platform first and select it. Keep macOS and Linux as the only tabs. Group Arch and Omarchy under Linux. Show checksums only when the release includes a checksum file.
- **Guide shortcuts**: Use the download tab styling for the macOS, Linux, and Both radio options. Default to Both when the platform is unknown or mobile. Apply the selection to tables and inline shortcuts throughout the Guide.
