# PinShot

## Platform
Windows desktop first. The Rust host also supports Unix builds.

## Stack
Rust, winit and tiny-skia for capture and pinned windows, egui for preferences.

## Users
People explaining work in screenshots, including office users and technical teams.

## Product Purpose
Capture a region, explain it with annotations, and copy, save or pin it in one pass.

## Positioning
A lightweight desktop utility with editable pins. Full builds include OCR and translation.

## Operating Context
Frequent mouse and keyboard use over arbitrary desktop content, with multiple monitors and display scales.

## Capabilities and Constraints
Preserve keyboard shortcuts, localized Chinese and English labels, the Lite feature boundary and privacy choices. The user requested automatic light and dark themes, blue accents and one-step access to common actions.

## Brand Commitments
Keep the PinShot name and existing application icon.

## Evidence on Hand
The README, settings and annotation implementations, rendering tests, and a user-confirmed Windows desktop direction.

## Product Principles
Keep the selection visible. Make edits reversible. Export the pixels users see. Identify actions that send data off the device.

## Accessibility & Inclusion
Pair highlight color with shape, position or a state mark. Support keyboard interactions and avoid clipping translated text.
