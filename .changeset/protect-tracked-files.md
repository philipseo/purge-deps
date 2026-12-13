---
"purge-deps": major
---

Keep files tracked by git. Inside a git repository, a matched folder that contains a committed file (for example a `dist` folder you commit) and a matched file that is committed are skipped with a message instead of being deleted. Folders that hold their own `.git`, such as a worktree, are kept as well. Lockfiles chosen with `--lockfiles` are still deleted.
