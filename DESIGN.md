---
name: PinShot
description: Windows screenshot and annotation tools with adaptive light and dark themes.
colors:
  accent: "#0c58ab"
  accent-dark: "#80c4ff"
  selection: "#dcebff"
  selection-dark: "#203a5b"
  bg: "#fcfcfd"
  bg-dark: "#24262c"
  panel: "#f3f4f7"
  panel-dark: "#32343c"
  text: "#242428"
  text-dark: "#ecedf0"
  muted: "#6c6e76"
  muted-dark: "#a4a6ae"
  border: "#ced0d6"
  border-dark: "#52545c"
  hover: "#ecf1f7"
  hover-dark: "#445c80"
  tool-selected: "#1267ca"
  tool-edge: "#287ad2"
  tool-ink: "#ffffff"
  thumb-dark: "#122131"
typography:
  title:
    fontSize: "22px"
  brand:
    fontSize: "18px"
  label:
    fontSize: "14px"
  progress:
    fontSize: "12px"
rounded:
  tool: "4px"
  menu: "5px"
  control: "6px"
  navigation: "7px"
  switch: "10px"
spacing:
  tool-gap: "4px"
  bar-inset: "6px"
  form-gap: "12px"
  content-margin: "26px"
components:
  action:
    backgroundColor: "{colors.panel}"
    textColor: "{colors.text}"
    rounded: "{rounded.control}"
    padding: "6px 10px"
  action-hover:
    backgroundColor: "{colors.hover}"
  field:
    backgroundColor: "{colors.bg}"
    textColor: "{colors.text}"
    rounded: "{rounded.control}"
  navigation-current:
    backgroundColor: "{colors.selection}"
    textColor: "{colors.accent}"
    typography: "{typography.label}"
    rounded: "{rounded.navigation}"
    height: "36px"
  switch-on:
    backgroundColor: "{colors.accent}"
    rounded: "{rounded.switch}"
    width: "36px"
    height: "20px"
  tool-active:
    backgroundColor: "{colors.tool-selected}"
    textColor: "{colors.tool-ink}"
    rounded: "{rounded.tool}"
    size: "30px"
---

# Design System: PinShot

## Overview

**Creative North Star: "A Windows tool within reach"**

PinShot keeps the selected pixels in view. Compact tools sit close to the image so users can annotate, copy, save or pin it in one pass.

Preferences use a quieter rhythm. A fixed rail anchors the current page while aligned controls and short explanations share a single scrolling column.

**Key Characteristics:**
- One-step access to common actions
- Automatic light and dark palettes
- Blue selection paired with a visible state cue

## Colors

The base palette follows light mode. Substitute matching `-dark` values in dark mode. Use the deeper blue on light surfaces and sky blue on charcoal for links, enabled switches and current navigation. The active tool keeps its blue face and white icon across themes.

**The Selection Rule.** Use tinted rows for location and solid blue for the active drawing tool.

Use `bg` for the working surface, `panel` for the rail and resting buttons, and `border` for separators. Reserve muted text for supporting details such as folder paths and autosave status.

## Typography

Preferences use egui proportional text with CJK support. Sizes here represent logical units at 1×. Strong page titles lead the eye, followed by the PinShot name beside the application icon. Navigation and switch labels share a size. Progress text fits inside its control.

## Layout

Preferences are 734 logical units wide and 540–760 high. Keep the 164-wide rail and 48-high footer fixed while the page scrolls. Within the content margins, allow 152 for labels, then the form gap and the control. Form rows target 32 in height.

The toolbar uses square cells with the same gap between neighbors. A wider interval (12px) separates groups. Inset the painted active face by 1px inside its hit area.

## Elevation & Depth

Preferences separate regions with tonal changes and fine lines. Floating chrome uses a 1px outline over five translucent black layers. The native renderer offsets each successive layer down by 0.35px and expands its sides by about 0.25px each.

**The Floating Toolbar Rule.** Keep the shadow on the floating surface and leave individual tools flat.

## Shapes

Small rounded rectangles distinguish toolbar tools, menus and standard controls. Navigation has a slightly larger radius. Switch tracks have semicircular ends and a circular thumb.

## Components

- **Actions and fields** use a fine neutral outline. Hover brings the accent outline to buttons and tints their fill. Text entry uses the window background.
- **Navigation** pairs a line icon with a localized label. Hover fills the row. The current row uses selection tint and accent ink.
- **Switches** place the thumb on the right when enabled. In dark mode the enabled thumb uses dark ink. Hover enlarges the thumb and keyboard focus outlines the track with a 3px gap.
- **Tools** use a lighter blue edge around the active face. Keep annotation colors independent of the interface palette.

## Do's and Don'ts

### Do

- Do keep the selected page title visible above its controls.
- Do pair switch color with thumb position.

### Don't

- Don't use the toolbar selection fill behind navigation labels.
- Don't hide common capture actions in preferences.
