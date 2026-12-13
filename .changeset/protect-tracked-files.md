---
"purge-deps": major
---

Keep files tracked by git. A matched folder that contains a file in a git index (for example a `dist` folder you commit) and a matched file in the index are skipped with a message instead of being deleted. Folders that hold a `.git` at any depth, such as a worktree, are kept as well. Tracked lockfiles are deleted only with `--lockfiles`.
