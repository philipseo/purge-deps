# purge-deps

[한국어](README.md) | [English](README.en.md)

`purge-deps`는 저장소나 모노레포에서 JavaScript 의존성 찌꺼기와 프런트엔드 빌드 캐시를 지웁니다. React Native·Expo 찌꺼기는 켜야 지웁니다. 잠금 파일은 기본으로 남기고, 지우려면 `--lockfiles`를 줍니다.

무엇이 지워질지 먼저 보려면 `--dry-run`으로 실행합니다.

## 설치

```bash
npm install -g purge-deps
npx purge-deps --dry-run
```

npm 패키지에는 macOS(arm64/x64), Linux(x64/arm64, Alpine 포함), Windows(x64)용으로 미리 빌드한 실행 파일이 들어 있습니다. 2.1.0부터 Node.js 22 이상이 필요합니다(2.0.0은 Node.js 18에서도 설치됩니다).

## 쓰는 법

```bash
npx purge-deps [options]
```

옵션 없이 실행하면 현재 디렉터리를 `js`와 `frontend` 프리셋으로 훑습니다. 프리셋 이름은 폴더에만 걸리므로 `build`라는 스크립트 파일은 그대로 둡니다. 지울 대상에 걸린 심볼릭 링크는 파일을 가리키든 폴더를 가리키든 지웁니다. 이때 링크만 지우고, 링크가 가리키는 대상은 남깁니다. 무시 목록에 있는 이름은 건너뜁니다. 검색 경로 아래 `.gitignore`의 glob에 걸리는 경로는, 그 이름이 지울 대상이 아니면 건너뜁니다. `.git`은 절대 지우지 않습니다.

지울 대상에 걸렸어도 위쪽 git 저장소가 추적하는 경로는 남기고 알려 줍니다. 커밋된 파일이 들어 있는 `dist` 폴더는 건너뜁니다. 어느 깊이에든 `.git`을 품은 폴더(worktree, `node_modules` 안의 clone)도 남깁니다. git이 저장소의 추적 파일 목록을 내주지 못하면 그 저장소 안에서 걸린 경로는 모두 남깁니다. 추적되는 잠금 파일은 `--lockfiles`로만 지우고, `--dry-run`은 그런 파일에 `(tracked by git)`을 붙여 보여 줍니다.

## 1.x에서 올릴 때

2.0.0은 기본으로 지우는 대상과 명령을 부르는 방법이 바뀌었습니다. 프로젝트나 전역에 1.x가 설치돼 있으면 `npx purge-deps`는 계속 1.x를 실행합니다. 바뀐 동작을 쓰려면 `npx purge-deps@2`로 실행하거나 설치본을 올리고, 1.x에 머물려면 `npx purge-deps@1`로 실행합니다.

- 잠금 파일을 남깁니다. `js` 프리셋은 더 이상 `pnpm-lock.yaml`, `yarn.lock`, `package-lock.json`, `bun.lock`, `bun.lockb`를 지우지 않습니다. 예전처럼 지우려면 `--lockfiles`를 줍니다. 이 옵션은 파일만 지우고, git이 추적하는 잠금 파일을 지우는 유일한 방법입니다.
- git이 추적하는 경로는 남기고 `Skipped`로 알려 줍니다. 예를 들어 커밋된 `dist` 폴더입니다. 어느 깊이에든 `.git`을 품은 폴더도 남깁니다.
- 프리셋 이름은 폴더에만 걸리므로 `build`라는 스크립트 파일은 그대로 둡니다. `android/`나 `ios/` 아래의 `dist`·`build`는 그 폴더 안에서 실행해도 남깁니다.
- `-i`와 `--replace-ignore`는 `./vendor`나 `vendor/` 같은 경로를 받지 않습니다.
- 대시 없는 옵션 이름(`path .`)과 `-gi`는 더 이상 받지 않습니다. `--path`·`-p`와 `-g`·`--gi`·`--gitignore`를 씁니다.
- 지우기가 하나 실패해도 실행을 멈추지 않습니다. 모든 지우기가 끝난 뒤 실패마다 `Failed to delete <path>: <reason>`을 출력하고 종료 코드 1로 끝납니다.
- 출력이 바뀌었습니다. 시작할 때 나오던 설정 여섯 줄이 없어지고, 실행은 `Done: …` 줄로 끝납니다. 경로는 따옴표 없이 출력합니다(이름 속 제어 문자는 계속 이스케이프합니다). 한 번에 넷까지 동시에 지우므로 `Deleting` 줄의 순서는 매번 다를 수 있습니다.

## 옵션

```text
-h, --help                         도움말을 보여 줍니다
-p, --path <path>                  훑을 디렉터리 (기본값: .)
    --preset <presets>             쉼표로 구분한 프리셋 (기본값: js,frontend)
-t, --targets <targets>            지울 대상을 바꿉니다. 프리셋은 무시합니다
-e, --extends <targets>            켜진 프리셋의 대상에 이름을 더합니다
    --lockfiles                    잠금 파일도 지웁니다
-i, --ignore <folders>             기본 무시 목록에 폴더 이름을 더합니다
    --replace-ignore <folders>     무시 목록을 통째로 바꿉니다
-g, --gitignore, --gi <true|false> `{path}/.gitignore`를 읽습니다 (기본값: true)
    --dry-run                      지우지 않고 걸린 것만 보여 줍니다
```

걸린 대상은 한 번에 넷까지 동시에 지우므로 `Deleting` 줄의 순서는 매번 다를 수 있습니다. 검색 경로 아래 폴더 하나라도 읽지 못하면 아무것도 지우지 않고 종료 코드 1로 끝납니다. 걸린 폴더 안에 읽지 못하는 것이 있으면 그 폴더는 건너뜁니다. 그 안에 `.git`이 숨어 있을 수 있기 때문입니다. 지우기가 실패해도 나머지는 계속 지우고, 실패는 `Failed to delete <path>: <reason>`으로 출력한 뒤 종료 코드 1로 끝납니다. 실패한 폴더는 일부만 지워졌을 수 있습니다. 검색을 마친 실행은 `Done: 12 deleted, 1 skipped, 1 failed`처럼 건수로 끝납니다.

`-t`와 `-e`는 같이 쓸 수 없습니다. `-t`와 `--lockfiles`도 같이 쓸 수 없습니다. `-i`와 `--replace-ignore`도 같이 쓸 수 없습니다.

`-i`와 `--replace-ignore`는 경로가 아니라 폴더 이름을 받습니다. `vendor`는 되고, `./vendor`와 `vendor/`는 거부합니다.

`-t`와 `-e`는 이름이 정확히 같은 파일과 폴더를 삭제 대상으로 삼습니다. `-e dist`는 모든 `dist` 폴더를 지웁니다. `frontend` 프리셋이 남겨 두는 것(`package.json`이 없는 곳, `android/`·`ios/` 아래)도 지웁니다.

## 프리셋

| 프리셋     | 기본 | 삭제 대상 |
|------------|------|-----------|
| `js`       | 예   | `node_modules` |
| `frontend` | 예   | `.next`, `.nuxt`, `.output`, `.nitro`, `.svelte-kit`, `.vite`, `.turbo`, `.parcel-cache`, `.vercel/output` |
| `mobile`   | 아니요 | `.expo`, `.expo-shared`, `ios/Pods`, `ios/build`, `android/build`, `android/app/build`, `android/.gradle`, `android/.cxx`, `android/app/.cxx` |

`frontend`는 흔한 폴더 이름을 아무 데서나 지우지 않도록 경로를 보는 규칙도 씁니다.

- `dist`·`build`: 부모 디렉터리에 `package.json`이 있고, `android/`나 `ios/` 아래가 아닐 때만
- `out`: 옆에 `.next`나 `next.config.*`가 있을 때만
- `.vercel/output`: `.vercel` 디렉터리 전체가 아니라 이것만

`mobile`은 `ios/`나 `android/` 소스 폴더 자체는 지우지 않습니다.

## 잠금 파일

`--lockfiles`를 주면 `pnpm-lock.yaml`, `yarn.lock`, `package-lock.json`, `bun.lock`, `bun.lockb` 파일도 지웁니다. 이 옵션이 없으면 `-t`나 `-e`로 직접 준 이름일 때와, 이 파일을 품은 폴더를 지울 때만 지워집니다. 패키지 매니저들이 잠금 파일을 커밋하라고 권하기 때문에 기본으로는 남깁니다. 잠금 파일을 지우면 다음 설치 때 모든 의존성 버전을 새로 정하므로 새 충돌이 생길 수 있습니다. 잠금 파일대로 다시 설치하려면 `purge-deps` 뒤에 `pnpm install --frozen-lockfile`이나 `npm ci`를 실행합니다.

## 기본값

| 옵션       | 기본값 |
|------------|--------|
| `path`     | `.` |
| `preset`   | `js,frontend` |
| `ignore`   | `.changeset`, `.git`, `.github`, `.husky`, `src` |
| `gitignore`| `true` |

## 예시

```bash
# 기본 js+frontend 대상 미리 보기
npx purge-deps --dry-run

# 정한 경로에서 기본 대상 지우기
npx purge-deps -p ./apps

# JavaScript 찌꺼기만 (.next / dist / .turbo는 남김)
npx purge-deps --preset js

# 잠금 파일도 지우기
npx purge-deps --lockfiles

# Expo / React Native 찌꺼기도 포함
npx purge-deps --preset js,frontend,mobile

# 대상을 통째로 바꾸기 (프리셋은 무시)
npx purge-deps -t "coverage,.cache"

# 켜진 프리셋에 이름 더하기
npx purge-deps -e "tmp,.cache"

# vendor/도 건너뛰기 (기본 무시 목록은 유지)
npx purge-deps -i vendor

# vendor/만 무시하기
npx purge-deps --replace-ignore vendor

# .gitignore를 읽지 않기
npx purge-deps -g false
```

## 개발

커밋할 때 스테이징한 Rust 파일에 `rustfmt`를 돌리고, 스테이징한 비밀값은 [gitleaks](https://github.com/gitleaks/gitleaks)로 막습니다. [Lefthook](https://lefthook.dev)과 gitleaks는 컴퓨터마다 한 번, 훅은 clone마다 한 번 설치합니다.

```bash
npm install -g lefthook@2.3.1
brew install gitleaks
lefthook install
```
