---
type: Requirement
title: "PIP-01 Pipeline-Gesundheit wöchentlich messen"
description: "Requirement PIP-01 (ci) from a conversation of 2026-12-17: a local script measures conflict hotspots, queue wait and run times; a weekly job opens an issue."
tags: [requirements, pip, ci, pipeline, queue]
generated: { by: claude-code/opus-5.5, at: 2026-12-17T09:40:00Z }
x-ulb-issue: 667
x-ulb-origin: conversation
x-ulb-system: ci
x-ulb-aspects: open
sources:
  - id: owner
    resource: project thread "Measure pipeline health weekly", 2026-12-17 09:26 UTC
    title: "Bitte als Anforderung im OKF-Bundle festhalten ... bitte doch bauen, sobald sinnvoll und möglich. ggf. einreihen"
  - id: shared-files
    resource: /architecture/patterns/shared-files.md
    title: "cargo xtask shared-files: files that many of the last merges edited"
---

# PIP-01 Pipeline-Gesundheit wöchentlich messen

The owner's text, word for word ([owner]). Points 3 and 4 are standing
rules of the way of working ([way of working](/ops/way-of-working.md));
they stand here because they came with this requirement.

> Anforderung: Pipeline-Gesundheit wöchentlich messen
>
> 1. Ein deterministisches Skript im Repo (lokal ausführbar, auch durch die KI) misst:
>    - Konflikt-Hotspots: welche Dateien in den letzten N Merges/PRs am häufigsten Merge-Konflikte hatten bzw. von vielen parallelen PRs geändert wurden.
>    - Queue-Wartezeit: wie lange PRs von "bereit/Auto-Merge an" bis zum Merge in der Merge-Queue warten.
>    - Durchlaufzeiten: Dauer und Runner-Minuten von PR-CI, Queue-Lauf und täglichem Volllauf.
> 2. Ein CI-Job führt das Skript wöchentlich aus. Überschreitet ein Wert eine Schwelle (Schwellen konfigurierbar), eröffnet er ein Issue mit den Messwerten.
> 3. Allgemeine Regel: So viele Prüfungen wie möglich als deterministische Skripte, die lokal laufen. Kein freies Urteil der KI, wo ein Skript messen kann.
> 4. Die Durchlaufzeiten werden regelmäßig per Skript geprüft. Die KI (Koordinator) entscheidet selbst über Maßnahmen, um sie zu senken, möglichst ohne Qualitätsverlust (z. B. Hotspot-Dateien aufteilen, Register per Ordner-Scan, schwere Jobs in den täglichen Lauf verschieben), und hält jede Entscheidung als OKF-Eintrag fest.

Origin: a conversation with the owner, so the issue carries `gespräch`
and ranks after the main task. The owner asked to build it once
sensible and possible ([owner]).

## Criteria

- **PIP-01.1** One command (`cargo xtask pipeline-health`) prints the
  measurements as Markdown and, with `--json`, as JSON; it runs locally
  with `gh` signed in and gives the same answer for the same snapshot
  (`--save-snapshot`, `--snapshot`, as `cargo xtask queue`)
- **PIP-01.2** Conflict hotspots: for each file, how many of the last N
  merged pull requests edited it, and how many of them had a merge
  conflict in it; sorted, the top entries printed
- **PIP-01.3** Queue wait: per merged pull request of the window, the time
  from auto-merge on (or added to the merge queue) to the merge; median,
  90th percentile and the slowest pull requests
- **PIP-01.4** Run times: wall clock and runner minutes (sum of the job
  durations) of the pull request CI, the merge queue run and the nightly
  full run; median and 90th percentile per kind
- **PIP-01.5** Thresholds live in a file in the repository; a value above
  its threshold is marked in the output and makes the command exit
  non-zero with `--check`
- **PIP-01.6** A workflow runs the command weekly (and by hand); when a
  threshold is exceeded it opens one issue with the measurements, or
  comments on the open one instead of opening a second

## Decisions

* **[D]** Reuse, no second history reader: the hotspot count is the one of
  `cargo xtask shared-files` ([shared-files]) over the same merges; the
  new command adds the conflict count and the other two measures.
* **[D]** A conflict in a file counts when a pull request of the window
  had a failing "Merge conflicts" check naming the file, or a merge of
  `main` into its branch whose commit changed the file beyond both
  parents. **[U]** The build thread checks which of the two GitHub can
  give without logs and records the choice.
* **[D]** Window: the last 40 merges (as `shared-files.txt`) for hotspots
  and queue wait, the last 7 days for run times. Both are values of the
  threshold file.
* **[D]** Threshold file `pipeline-health.json` next to `budgets.json`:
  window sizes, maximum queue wait median and p90, maximum wall clock and
  runner minutes per kind, the number of merges in the window above which
  a file counts as a hotspot. Raising a threshold needs the label
  `owner-review`, as a budget.
* **[D]** Workflow `pipeline-health.yml`: Monday 05:23 UTC and
  `workflow_dispatch`; the issue carries the label `pipeline-health`
  and lists every value with its threshold. It changes no code.
* **[D]** Measures after an issue: the coordinator decides them
  (rule 4) and records each as an `okf/log` entry of kind Decision that
  names the issue; the issue closes when the next weekly run is below the
  thresholds.
