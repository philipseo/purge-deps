---
"purge-deps": major
---

Keep lockfiles by default. The `js` preset no longer deletes `pnpm-lock.yaml`, `yarn.lock`, `package-lock.json`, `bun.lock` and `bun.lockb`, because deleting them re-resolves every dependency version. Pass the new `--lockfiles` flag to delete them as before.

Also safer matching:

- Preset names only match folders, so a `build` script file is no longer deleted. `--lockfiles` only deletes files.
- `dist` and `build` inside `android/` or `ios/` are kept even when you run `purge-deps` from inside those folders.
- `-i` and `--replace-ignore` reject paths such as `./vendor` or `vendor/`, which used to match nothing.
