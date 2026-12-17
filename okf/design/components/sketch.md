---
type: Design
title: Sketch - images with markers
description: Sketch draws an image with arrows, circles and rectangles on a canvas (ANF-07); markers as numbers per mille, listed as text, entered by fields or by clicks.
tags: [ui, components, images, accessibility, requirements]
status: draft
generated: { by: claude-code/opus-5.5, at: 2026-12-15T17:00:00Z }
sources:
  - id: anf-07
    resource: /requirements/source-2026-12-08.md
    title: "ANF-07 Bilder mit Markierungen in Beschreibungen: „pfeile und kreise sind auch gut“"
---

# Why

Stakeholders mark problems and alternatives in pictures of a requirement
([anf-07]): arrows, circles and rectangles with a short label.

# Component **[V]**

| Component | Role |
|---|---|
| `Sketch` (`resources/js/ui/Sketch.tsx`) | paints the image and its markers on one `<canvas>` (`role="img"`, the image's description as its name); with `onPoint` a click gives a point per mille of the image |
| `Marked` (`resources/js/requirements/Marked.tsx`) | a requirement's image: `Sketch` plus the markers as a numbered text list |

* Markers are numbers per mille (0 to 1000) of width and height and a
  label; the server checks them (`ulb_bundle_requirements`) and they are
  never markup, so nothing of a document reaches the page as HTML or SVG.
  A canvas, not an `<svg>`: icons stay the only drawings in the DOM
  (DS-ICO-01).
* A click is a pointer shortcut only. Every marker can be entered with
  number fields (start and end, shape, label), which the AI bridge and the
  keyboard reach like any field.
* Colour: one red of sufficient contrast on light images; the text list
  carries the meaning, not the colour (WCAG 1.4.1).
