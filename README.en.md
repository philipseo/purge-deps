# purge-deps

[한국어](README.md) | [English](README.en.md)

`purge-deps` deletes JavaScript dependency leftovers and frontend build caches in a repo or monorepo. React Native / Expo leftovers are opt-in. Lockfiles are kept by default; pass `--lockfiles` to delete them.

Run `--dry-run` first if you want to see what would be removed.

## Installation

```bash
npm install -g purge-deps
npx purge-deps --dry-run
```

The npm package ships prebuilt binaries for macOS (arm64/x64), Linux (x64/arm64, including Alpine), and Windows (x64). Node.js 22 or newer is required from 2.1.0 (2.0.0 accepts Node.js 18).

## Usage

```bash
npx purge-deps [options]
```

With no flags, it walks the current directory using the `js` and `frontend` presets. Preset names only match folders, so a `build` script file is left alone. A symlink that matches a target is deleted whether it points to a file or a folder; the link is not followed, and only the link itself is removed. Names in the ignore list are skipped. `.gitignore` globs under the search path are skipped unless the basename is also a target. `.git` is never deleted.

Matched paths that a git repository above them tracks are kept and reported: a `dist` folder with a committed file is skipped. Folders that hold a `.git` at any depth (a worktree, a clone inside `node_modules`) are kept too. If git cannot list a repository's tracked files, matched paths in it are kept. Only `--lockfiles` deletes tracked lockfiles; `--dry-run` marks them `(tracked by git)`.

## Upgrading from 1.x

2.0.0 changes what is deleted by default and how the command is called. A project or global install of 1.x keeps `npx purge-deps` on 1.x, so run `npx purge-deps@2` (or update the install) to get these changes, and `npx purge-deps@1` to stay on 1.x.

- Lockfiles are kept. The `js` preset no longer deletes `pnpm-lock.yaml`, `yarn.lock`, `package-lock.json`, `bun.lock` and `bun.lockb`. Pass `--lockfiles` to delete them as before; it only deletes files, and it is the only way to delete lockfiles that git tracks.
- Paths that git tracks are kept and reported as `Skipped`, e.g. a committed `dist` folder. Folders that hold a `.git` at any depth are kept too.
- Preset names only match folders, so a `build` script file is left alone. `dist` and `build` under `android/` or `ios/` are kept even when you run from inside those folders.
- `-i` and `--replace-ignore` reject paths such as `./vendor` or `vendor/`.
- Flag names without dashes (`path .`) and `-gi` are no longer accepted. Use `--path` / `-p` and `-g` / `--gi` / `--gitignore`.
- A failed delete no longer stops the run. Each failure is printed as `Failed to delete <path>: <reason>` after all deletes finish, and the command exits with status 1.
- Output changed: the six setting lines at start are gone, a `Done: …` line ends the run, paths are printed without quotes (control characters in names stay escaped), and `Deleting` lines can come in any order because up to four matches are deleted at once.

## Options

```text
-h, --help                         Show help
-p, --path <path>                  Directory to walk (default: .)
    --preset <presets>             Comma-separated presets (default: js,frontend)
-t, --targets <targets>            Replace delete targets; ignores presets
-e, --extends <targets>            Add names to the active preset targets
    --lockfiles                    Also delete lockfiles
-i, --ignore <folders>             Add folder names to the default ignore list
    --replace-ignore <folders>     Replace the ignore list entirely
-g, --gitignore, --gi <true|false> Read `{path}/.gitignore` (default: true)
    --dry-run                      List matches without deleting them
```

Matches are deleted up to four at a time, so the `Deleting` lines can come in any order. If a folder under the search path cannot be read, nothing is deleted and the command exits with status 1. A matched folder with something unreadable inside is skipped instead, since it might hide a `.git`. If a delete fails, the rest are still deleted, the failure is printed as `Failed to delete <path>: <reason>`, and the command exits with status 1; the failed folder may be partly deleted. A run that gets past the search ends with a count, e.g. `Done: 12 deleted, 1 skipped, 1 failed`.

`-t` and `-e` cannot be combined. `-t` and `--lockfiles` cannot be combined. `-i` and `--replace-ignore` cannot be combined.

`-i` and `--replace-ignore` take folder names, not paths: `vendor` works, `./vendor` and `vendor/` are rejected.

`-t` and `-e` match basenames exactly, files and folders alike. `-e dist` deletes every `dist` folder, including ones the `frontend` preset would leave alone (no `package.json`, or under `android/` / `ios/`).

## Presets

| Preset     | Default | What it matches |
|------------|---------|-----------------|
| `js`       | yes     | `node_modules` |
| `frontend` | yes     | `.next`, `.nuxt`, `.output`, `.nitro`, `.svelte-kit`, `.vite`, `.turbo`, `.parcel-cache`, `.vercel/output` |
| `mobile`   | no      | `.expo`, `.expo-shared`, `ios/Pods`, `ios/build`, `android/build`, `android/app/build`, `android/.gradle`, `android/.cxx`, `android/app/.cxx` |

`frontend` also uses path-aware rules so generic folder names are not deleted everywhere:

- `dist` / `build` — only when the parent directory has a `package.json`, and the path is not under `android/` or `ios/`
- `out` — only when a sibling `.next` or `next.config.*` exists
- `.vercel/output` — not the whole `.vercel` directory

`mobile` does not delete the `ios/` or `android/` source trees themselves.

## Lockfiles

`--lockfiles` also deletes the files `pnpm-lock.yaml`, `yarn.lock`, `package-lock.json`, `bun.lock` and `bun.lockb`. Without the flag, only names you pass with `-t` or `-e` delete them, and so does deleting a folder that contains them. They are kept by default because package managers recommend committing them: deleting a lockfile re-resolves every dependency version on the next install, which can bring new conflicts. To reinstall from the lockfile instead, run `pnpm install --frozen-lockfile` or `npm ci` after `purge-deps`.

## Defaults

| Option     | Default |
|------------|---------|
| `path`     | `.` |
| `preset`   | `js,frontend` |
| `ignore`   | `.changeset`, `.git`, `.github`, `.husky`, `src` |
| `gitignore`| `true` |

## Examples

```bash
# Preview default js+frontend matches
npx purge-deps --dry-run

# Delete default targets in a specific path
npx purge-deps -p ./apps

# JavaScript leftovers only (no .next / dist / .turbo)
npx purge-deps --preset js

# Also delete lockfiles
npx purge-deps --lockfiles

# Include Expo / React Native leftovers
npx purge-deps --preset js,frontend,mobile

# Replace targets entirely (presets are ignored)
npx purge-deps -t "coverage,.cache"

# Add extra names on top of the active presets
npx purge-deps -e "tmp,.cache"

# Also skip vendor/ (keeps the default ignore list)
npx purge-deps -i vendor

# Ignore only vendor/
npx purge-deps --replace-ignore vendor

# Do not read .gitignore
npx purge-deps -g false
```

## Development

Commits run `rustfmt` on staged Rust files and block staged secrets with [gitleaks](https://github.com/gitleaks/gitleaks). Install [Lefthook](https://lefthook.dev) and gitleaks once per machine, then the hooks once per clone:

```bash
npm install -g lefthook@2.3.1
brew install gitleaks
lefthook install
```
