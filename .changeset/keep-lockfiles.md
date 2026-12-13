---
"purge-deps": major
---

Keep lockfiles by default. `pnpm-lock.yaml`, `yarn.lock`, `package-lock.json`, `bun.lock` and `bun.lockb` are deleted only with the new `--lockfiles` flag, because deleting them re-resolves every dependency version.

Also safer matching:

- Preset names only match folders, so a `build` script file is no longer deleted. `--lockfiles` only deletes files.
- `dist` and `build` inside `android/` or `ios/` are kept even when you run `purge-deps` from inside those folders.
- `-i` and `--replace-ignore` reject paths such as `./vendor` or `vendor/`, which used to match nothing.
