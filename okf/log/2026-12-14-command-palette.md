---
type: log-entry
date: 2026-12-14T22:45
kind: Feature
issues: [285, 394]
---

The owner asked for a command palette like VS Code and Obsidian on
2026-12-14. Ctrl+K (Cmd+K) or the button "Befehle" opens it on every page:
commands are the page's own actions from the UI registry, pages the
navigation, items come from the new search sources of the bundles
(`search.index`). Every bundle declares a source or why it has none, and a
test opens every hit as the account that found it
([command palette](/design/components/command-palette.md)). Files, workflow
documents and chat follow with #394.
