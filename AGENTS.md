# AGENTS.md

Operational context for this repository. Coding conventions live in [`.cursorrules`](./.cursorrules) (upstream's file — read it, don't edit it). User-facing feature docs live in [`docs/macos.md`](./docs/macos.md).

## What this repo is

A macOS port of [Hydra Launcher](https://github.com/hydralauncher/hydra). It tracks upstream closely and adds Windows-game support on macOS (via Steam Play/NotProton and CrossOver), Wine-prefix cloud saves, real `.app` shortcuts, and a macOS build/release pipeline.

The guiding constraint: **this branch must stay mergeable with upstream.** Prefer additive, self-contained changes. Avoid editing upstream-owned files unless unavoidable.

## Branch and remote model

|                |                                                                                  |
| -------------- | -------------------------------------------------------------------------------- |
| Working branch | `macos-native` (long-lived; all macOS work lands here)                           |
| `origin`       | `cometmcisaac/hydra-macos` — the fork, push here                                 |
| `upstream`     | `hydralauncher/hydra` — read-only, merge from here                               |
| `main`         | pristine mirror of upstream, tracks `origin/main`. Never commit macOS work here. |

Fork default branch is `macos-native`.

**Pushing to `upstream` is deliberately disabled.** Its push URL is set to the literal string `DISABLED` in this clone's config, so `git push upstream …` fails instead of touching `hydralauncher/hydra`. Fetch and merge still work normally. **Do not "fix" this** — it is an intentional guard, not a misconfiguration. To restore: `git remote set-url --push upstream https://github.com/hydralauncher/hydra.git`.

## Standing rules

1. **Versions normally track upstream.** The version should match the newest upstream release. Upstream cuts releases on _branches_, so `upstream/main` usually trails the latest release — the newest release branch (e.g. `upstream/release/v4.1.6`) is the source of truth for the version. Fork-only releases are the exception: to ship macOS fixes between upstream releases, bump `package.json` to an intermediate patch such as `4.4.35` and tag `v4.4.35-macos`. Expect a one-line `package.json` conflict on the next upstream release merge; keep the higher fork version (or bump to a new intermediate patch) so the updater still sees a newer release.
2. **Experimental builds use tags only**: `vX.Y.Z-macos-experimental`, `-experimental-2`, `-experimental-3`, … Never touch the version to make an experimental build.
3. Tags ending `-macos-experimental*` become GitHub **pre-releases**, so `/releases/latest` keeps resolving to the stable `vX.Y.Z-macos` and the in-app updater feed is unaffected. Preserve that property when editing the workflow.
4. Commit style: subject-only, `macOS:` prefix, no body (matches upstream). `commitlint` + husky enforce this.

## Commands

```bash
yarn typecheck                              # tsc for node + web configs
yarn lint                                   # eslint --fix
yarn format                                 # prettier --write .  (also runs on pre-commit)
yarn test                                   # full node:test suite

# Build a macOS app bundle (needs the native addon built first)
rm -rf out dist && yarn build && npx electron-builder --mac --dir
yarn build:mac                              # native + electron-vite + electron-builder --mac
```

Notes:

- `yarn build` runs `typecheck` first, so a green `yarn build` implies a green typecheck.
- When running `tsc` manually, always pass `--composite false` (as the scripts do). Without it you get a spurious pre-existing TS7056 in `src/locales/index.ts`.
- Use the shell tool's `workdir` parameter to change directory. **Do not** write `cd <path> && rm -rf …` — that form is blocked by a safety hook.
- `npx electron-builder --mac --dir` alone is **not** a substitute for `yarn build:mac`: it skips `build:native`, so `ludusavi/ludusavi` and a valid `hydra-native/hydra-native.node` may be missing from the bundle. See the native-build note below.
- The `Contents/MacOS/Hydra` stub is legitimately tiny (~33 KB). That is normal for Electron — the real code lives in `Contents/Frameworks/`. Do **not** treat a small stub binary as a broken build.

### Known local blocker: `build:native` emits an unloadable Mach-O

`yarn build:mac` and `yarn postinstall` both start with `build:native`, which currently **fails on this machine**:

```
Electron cannot load the native addon: dlopen(.../hydra-native.node, 0x0001):
  mis-aligned LINKEDIT string pool, fileOffset=0x0084637C
```

What is established:

- The failure is in the locally built `hydra-native/hydra-native.node` (a Rust `cdylib`). It reproduces under plain `node` too, so it is **not** an Electron/dyld-version mismatch — the binary's `__LINKEDIT` layout is genuinely malformed (`LC_SYMTAB.stroff` is 4-byte aligned where dyld requires 8).
- It is **not** caused by this fork's macOS code. `native/hydra-native/` is byte-identical to the commit the working CI artifact was built from.
- Ruled out: Apple `ld` vs `lld` (both produce it), `-C strip=debuginfo`, `-C debuginfo=0`, and forcing a fresh relink. All reproduce it identically.
- The CI-built `.node` from a release app is structurally valid and loads fine when its sibling `libhydra_torrent_bridge.dylib` is alongside it.
- Conclusion: a local toolchain incompatibility (macOS 27.2 / Xcode 27 AppleClang 21 / Homebrew rustc 1.98.1) that upstream's CI runners do not hit.

Workaround that produces a working app — reuse the CI-built native binaries, whose source is identical to `HEAD`:

```bash
cp <extracted-release-app>/Contents/Resources/hydra-native/{hydra-native.node,libhydra_torrent_bridge.dylib} hydra-native/
yarn build && npx electron-builder --mac --dir --publish never
```

If `yarn build:mac` is needed, also ensure `ludusavi/ludusavi` exists — it is gitignored and only restored by `node scripts/postinstall.cjs` (which itself runs the broken `build:native` first, so run it standalone or fetch the binary directly). Without it the app throws `ENOENT … Contents/Resources/ludusavi/ludusavi` on startup.

## Safety constraints in this environment

- `rm -rf` is blocked when the command begins in the home/CWD (safety rule `rm.recursive-force-home-cwd`). Use the `workdir` parameter instead of chaining `cd`.
- `git checkout -- <file>` is blocked as a "discards uncommitted changes" operation. To discard safely, use `git stash push -- <file>`.
- Reading `.env` is blocked (secrets). Don't retry; use `.env.example`.
- GitHub-hosted **macOS runner minutes are a limited monthly quota**. An arm64 run costs ~30 min of wall-clock, over half of it inside `yarn --frozen-lockfile` (44 min on the now-retired Intel runner, ~16 min on arm64). Always cancel redundant runs on the same commit. Note that branch pushes and tag pushes have _different_ concurrency groups, so pushing a tag does **not** cancel the branch run — cancel the branch run yourself.

## Syncing with upstream

```bash
git fetch upstream
git merge upstream/main
yarn typecheck && yarn test
git push origin macos-native
```

Expect conflicts mainly in `src/locales/en/translation.json`, `src/main/helpers/launch-game.ts`, `src/main/services/process-watcher.ts`, `src/preload/index.ts`, and `src/renderer/src/declaration.d.ts`. Historically upstream's edits there are Linux-only (umu launcher) or cloud-save work in different regions than the macOS code.

One recurring conflict, in `src/main/services/cloud-save/cloud-save-game-context.ts`: upstream keeps a `getCloudSavePlatform()` function while this fork replaced it with `resolveCloudSavePlatform()` from `src/main/services/mac-windows/cloud-save-platform.ts`. Keep both — resolve upstream's `emulatorProvider`/`emulatorExecutablePath` first, derive `executablePath`, and only then call `resolveCloudSavePlatform`, since the emulator branch can change `executablePath`.

When upstream publishes a new version, merge the release branch (it usually only touches `package.json`):

```bash
git fetch upstream && git merge upstream/release/vX.Y.Z
```

## Tests

`yarn test` runs `node --import ./scripts/register-ts-node.mjs --test "src/**/*.test.ts" "scripts/*.test.mjs"`.

- Baseline: **~2240 tests pass**. Failures that are NOT ours (verified on a pristine `upstream/main` worktree):
  - `src/main/services/epic/launch.test.ts` — upstream's Linux/Windows Epic tests throw `EpicSaveFailure: invalid-path` on darwin. This file also **hangs** (unsettled promise → `Promise resolution is still pending but the event loop has already resolved`); node runs with `--test-timeout=0`, so a plain full-suite run wedges indefinitely. Exclude both this and `windows-path.test.ts` from the file list:
    ```bash
    git ls-files 'src/**/*.test.ts' 'scripts/*.test.mjs' \
      | grep -vE 'services/epic/(launch|windows-path)\.test\.ts' \
      | node --import ./scripts/register-ts-node.mjs --test
    ```
    Two traps here, both of which silently turn the exclusion into a no-op:
    - **`--test-skip-pattern` does not work** for this. Node spawns a child process per file, so the hang happens while loading the file, before any skip filter applies.
    - **Node re-discovers every test file when it is given no paths.** If your exclusion list ends up empty, node finds `launch.test.ts` again and hangs. Always echo the file count before trusting a run. (`mapfile` is unavailable — macOS `bash` is 3.2 — so build the list with `git ls-files | grep -v` and pipe it in; `xargs` is blocked by the safety hook.)
  - `src/main/services/epic/windows-path.test.ts` — Windows path resolution, cannot pass on darwin.
  - `src/main/services/umu-launch-monitor.test.ts` (`rejects early exits with the umu failure detail`) — load-dependent upstream flake; passes/fails nondeterministically on identical trees.
- Upstream's `src/renderer/src/hooks/use-epic-managed.test.ts` loads big-picture's `compatibility-tab.tsx` through `ts.transpileModule` + `createRequire` with an **explicit stub map**. Every import that file pulls in must have a stub there, or the test dies with `Cannot find module '<x>'`. When you add an import to `compatibility-tab.tsx`, add it to that stub map too (this is why `./crossover-settings-section` and `@shared` are stubbed).
- Test files must **not** import `electron`. Import siblings with an explicit extension — convention is `.js` for main-process modules, `.ts` also works. Extensionless relative imports **fail to resolve** under this runner; this silently broke a test once already.

## macOS architecture — the non-obvious parts

Read these before touching macOS code; each was expensive to discover.

**CrossOver settings are environment variables in a file, not launch arguments.** CrossOver's launcher (`lib/perl/CXBottle.pm`) unconditionally re-applies the bottle's `[EnvironmentVariables]` from `cxbottle.conf` at startup, overwriting anything passed at launch time. So per-game settings are applied by _editing `cxbottle.conf` directly_, then restoring the original when the game exits. Bottle roots: `~/CXPBottles` and `~/Library/Application Support/CrossOver/Bottles`. Settings keys: `CX_GRAPHICS_BACKEND` (renderer), `WINEMSYNC`, `D3DM_ENABLE_METALFX`, `DXMT_ENABLE_NVEXT`, `D3DM_SUPPORT_DXR`, `D3DM_MTL4`, `MTL_HUD_ENABLED` (Apple's Metal performance overlay). There is no single "DLSS" switch — under D3DMetal the upscaler is MetalFX, under DXMT it's NVAPI extensions.

**`D3DM_MTL4` is inert on CrossOver Preview 20261211+.** That preview ships two D3DMetal frameworks: the newer `apple_gptk3` no longer references `D3DM_MTL4` at all (only the older `apple_gptk` does), and CrossOver's own UI dropped its Metal 4 switch. The Hydra toggle is intentionally kept for users on older previews; don't treat the variable as dead everywhere. Everything else still resolves in 20261211: `CX_GRAPHICS_BACKEND` accepts `d3dmetal`/`dxmt`/`dxvk`/`wined3d`, `WINEMSYNC`, `D3DM_ENABLE_METALFX`, `D3DM_SUPPORT_DXR`, `DXMT_ENABLE_NVEXT`, and `MTL_HUD_ENABLED` (the preview's own Metal HUD switch writes `MTL_HUD_ENABLED=1`).

**Backend resolution is automatic, with no user override.** `resolveMacWindowsRuntime` (`src/main/services/mac-windows/mac-windows-runtime.ts`) returns `'steam' | 'crossover' | 'steam-shortcut' | 'default-handler'`. This is deliberate — don't add an override setting without asking.

**Deep links are how Hydra re-enters itself.** `hydralauncher://run?shop=…&objectId=…` is handled in `src/main/index.ts`; the single-instance lock forwards the argument to a running instance. macOS `.app` shortcuts exec Hydra's binary _with the deep link as an argument_ rather than relying on URL-scheme routing.

**Renderer env vars are a separate namespace from main.** electron-vite's per-target `envPrefix` means `MAIN_VITE_*` is **not** inlined in the renderer bundle. Anything the renderer needs must use a `RENDERER_VITE_*` variable (e.g. the update-feed link). Declare new vars in both `src/main/vite-env.d.ts` and `src/renderer/src/vite-env.d.ts`.

**Big Picture ships inside the renderer bundle.** There is no `out/big-picture`; it is bundled via `src/renderer/src/main.tsx`. It shares the desktop `game_details` i18n namespace, and the global `Electron` interface in `src/renderer/src/declaration.d.ts` is the bridge type to extend.

**Ray tracing is hidden on Apple M1/M2.** `supportsAppleRayTracing(cpuModel)` in `src/shared/crossover-settings.ts` gates the DXR control; `cpuModel` is exposed through preload. Don't "fix" this by showing the option unconditionally.

**Epic Games integration is upstream-only and Linux/Windows-shaped.** It arrived in v4.2.0. The client calls `GET/POST/DELETE /profile/integrations/epic` (`src/main/services/epic/index.ts`); `integration-core.ts` maps HTTP 404/502/503 to `api-unavailable` → the "Epic Games connections are unavailable on this Hydra server" toast. As of 2026-10-18 that route returns **401** (deployed, needs auth) — it returned 404 earlier in October, so the "not yet active" note in the v4.1.6-macos-experimental-4 release description is now stale. Epic launches go through Legendary/umu with Wine prefixes, so none of it applies on macOS; don't try to wire it into the CrossOver path without asking.

**Clair Obscur (steam:1903340, RUNE emu) achievements don't persist under CrossOver.** The RUNE dll never writes `achievements.ini` under Wine — verified with an unlock followed by a clean in-game-menu quit; the file stays untouched. Mac-earned unlocks are lost; Windows unlocks still arrive via cloud-save sync (the file is in the manifest). Goldberg is not a workaround: gbe_fork regular/experimental builds crash the game ~15–60s after launch in every configuration tried (api-dll replacement, steamclient-loader mode with injected stub patcher, legit api dll restored from `steam_api64.rne`). Upstream tracks this as Detanup01/gbe_fork#216, still broken in release-2026_09_27 even on Windows. Don't re-attempt the emu swap without an upstream fix. Original RUNE files are backed up in `~/hydra-backups/rune-1903340-2026-12-12/`.

## Update notifications

`electron-updater`'s feed is repointed at the fork via `MAIN_VITE_UPDATE_FEED_OWNER` / `MAIN_VITE_UPDATE_FEED_REPO` (defaulting to upstream), and the renderer's release-page link via the `RENDERER_VITE_UPDATE_FEED_*` pair. The macOS workflow passes `owner=cometmcisaac`, `repo=hydra-macos`, and the release job publishes `latest-mac.yml`.

This is **notify-only** on macOS by necessity: Squirrel.Mac requires a code-signed app, and these builds are unsigned, so `quitAndInstall()` would silently do nothing. Upstream's `isAutoInstallEnabled()` already returns `false` on darwin.

## macOS CI (`.github/workflows/macos-build.yml`)

- There is no `branches:` filter — only tag pushes (`v*-macos`, `v*-macos-experimental*`) and `workflow_dispatch`. Merging upstream commits into `main` (the pristine upstream mirror) will **not** fire this workflow, so upstream syncs don't burn quota. Concurrency group is per-ref, so a tag push doesn't cancel a branch run.

Three upstream macOS-portability bugs were fixed here; keep them in mind if the workflow is refactored:

1. `native/torrent-bridge/CMakeLists.txt` — the test target needs its own `target_compile_features(torrent_bridge_test PRIVATE cxx_std_17)`; the library's is `PRIVATE`, and Apple clang defaults to `gnu++98`.
2. The build step sets `NODE_OPTIONS=--max-old-space-size=4096`; the 7 GB runners otherwise OOM the renderer bundle (exit 134).
3. The single leg uses `macos-26`. Github retired **all** macOS 14 images on 2026-11-02 (the `macos-14` label now fails instantly with "The configuration 'macos-14-arm64-us-default' is not supported"). `macos-15` and `macos-26` are both valid arm64 labels; the workflow moved to `macos-26` on 2026-11-30 because the `macos-15` arm64 pool was starved. The Intel leg (`macos-15-intel`) was dropped the same day — do not reintroduce it without asking, it doubled runner usage.

When that pool is starved the job dies with **zero steps executed**, `runner_name` empty, and the annotation "The job was not acquired by Runner of type hosted even after multiple attempts" after a consistent 15 minutes. That is capacity, not a workflow bug: re-queueing the failed job costs no compute (nothing ran), so re-queue until it lands rather than rebuilding. On 2026-11-30 `macos-15` never recovered across ~30 queue attempts over two hours; switching the label to `macos-26` is the fix. Because a label change also changes the Xcode/clang used for the native build, the Rust and vcpkg caches are keyed on `matrix.os` (not `runner.os`, which is a constant `macOS`) so no artifacts cross SDK versions.

Two upstream workflows are **disabled fork-side via the GitHub API** rather than by editing their files, so upstream merges stay pristine: "Trigger Landing Page Build" and "Update AUR Package". Both fire on `release: published` and need secrets the fork doesn't have. Re-enable with `gh workflow enable` if that ever changes.

## Releases

Builds are **ad-hoc signed, not notarized**. Users must `xattr -cr /Applications/Hydra.app` after copying it in. GitHub release assets are `Hydra-<version>-arm64.dmg`, `Hydra-<version>-arm64-mac.zip` and `latest-mac.yml` (arm64).

Ad-hoc signing is mandatory, not cosmetic. Since upstream v4.4.0, `electron-builder.yml` sets `electronFuses`, which electron-builder applies by patching bytes inside `Electron Framework` **after** the bundle is assembled. That invalidates the linker signature Electron ships with, and the kernel then kills the app at launch with `SIGKILL (Code Signature Invalid)` / `CODESIGNING Invalid Page` in `Electron Framework` — `xattr -cr` cannot fix it. Upstream doesn't notice because they sign with a Developer ID certificate after the fuses are flipped. `scripts/legendary-mac-sign.cjs` therefore signs with `codesign --sign -` when no certificate is available. That path must also set `hardenedRuntime: false` per file: an ad-hoc signature has no Team ID, so hardened runtime's library validation refuses to load `Electron Framework` ("mapping process and mapped file (non-platform) have different Team IDs").

**electron-builder 26.18.x skips custom sign hooks when it finds no identity.** `macPackager.sign()` returns early on a null identity, so the ad-hoc fallback in `scripts/legendary-mac-sign.cjs` never runs and the artifact ships with only Electron's linker signature (`flags=0x20002(adhoc,linker-signed)`, no `_CodeSignature`, `codesign --verify --deep --strict` fails with "code has no resources but signature indicates they must be present"). That build is killed at launch. Pass the ad-hoc identity explicitly whenever no certificate is used: CI adds `-c.mac.identity=-` to the `yarn build:mac` invocation, and the signing hook treats `options.identity === "-"` the same as a missing identity. Do not remove that flag.

To exercise the ad-hoc path locally (this machine has a valid Apple Development identity that would otherwise be picked up), build with `CSC_IDENTITY_AUTO_DISCOVERY=false` **and** `-c.mac.identity=-` (e.g. `CSC_IDENTITY_AUTO_DISCOVERY=false npx electron-builder --mac --dir -c.mac.identity=-`), then check `codesign -d --verbose=4 Hydra.app` reports `flags=0x2(adhoc)` (no `linker-signed`, no `runtime`) and `codesign --verify --deep --strict Hydra.app` passes.

Experimental release titles currently render as `Hydra 4.1.6-macos-experimental-3 (macOS)` because the workflow title only strips the leading `v`. The user has decided this is fine — don't "fix" it unsolicited.

## Repo housekeeping

- The original downloaded macOS patches that seeded this work were deleted after verifying every file and symbol they introduced was already present in the tree. Git history is the record of that work; nothing depends on those files.
- `*.textClipping` is gitignored — macOS clipboard artifacts were accidentally committed once.
- Gitignore already covers agent scratch files: `Future-updates.md`, `TO-DO.md`, `.planning/`, `.claude/`.
