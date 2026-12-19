---
type: Design
title: Chart
description: "The chart of a dashboard tile: SVG drawn from the tile's chart block and rows, with the data as a table."
tags: [ui, components, bi]
status: draft
generated: { by: claude-code/opus-5.5, at: 2026-12-16T23:30:00Z }
---

# `Chart` (`resources/js/ui/Chart.tsx`)

The chart of a tile in bi-platform (#414, BI-07,
[BI platform](/architecture/bi-platform.md)). `resources/js/bi/chart.ts`
turns the tile's chart block (`kind`, `x`, `y`, `color`) and the rows the
server bound into plain shapes; `Chart` draws them as SVG. Nothing from the
spec or the rows is evaluated: names pick columns, values become numbers or
text. Besides `Icon` the only component that draws an `<svg>`; unlike an
icon it is content, so it has `role="img"` with the tile's title as name and
the rows as a table under "Daten als Tabelle".

Series differ by colour and by dash pattern or opacity, never by colour
alone (WCAG 1.4.1). Only colour classes the client already uses (sky and
zinc with their dark counterparts), so the CSS budget DS-PERF-01 holds.

| State | Look | Check |
|---|---|---|
| line, area, bar, stacked bar, scatter, pie, heatmap | SVG with axis labels, legend below when coloured | `chart.test.ts` snapshot per kind from the crate's spec examples |
| kpi | the value large, the measure beside it | `chart.test.ts` |
| table | a plain table | `chart.test.ts` |
| no rows | "Keine Daten im gewählten Zeitraum." | `chart.test.ts` |
| tile without answer | the reason by status (hidden model, broken query, warehouse) | `Tiles.tsx`, E2E dashboards |
