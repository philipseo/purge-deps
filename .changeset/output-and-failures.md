---
"purge-deps": major
---

Clearer output and failure handling.

- A failed delete no longer stops the run: the rest are still deleted, each failure is printed as `Failed to delete <path>: <reason>`, and the command exits with status 1.
- A run that gets past the search ends with a summary line, e.g. `Done: 12 deleted, 1 skipped, 1 failed`. The six setting lines printed at start are gone.
- Paths are printed as plain text instead of quoted debug strings; control characters in names stay escaped.
- Flag names without dashes (`path .`) and `-gi` are no longer accepted. Use `--path` / `-p` and `-g` / `--gi` / `--gitignore`.
