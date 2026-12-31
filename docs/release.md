# Releasing Onyx

What to run, in order, to cut a release, and what to do when a step fails.

## What a release is

A `v*` tag names the commit, and everything on the release is built, tested and published from the signer's Mac. Nothing waits for GitHub's runners, which are many times slower (a Mac runner has 3 cores and 7 GB). Onyx is published for the Mac alone: `scripts/release-publish.sh` makes the GitHub Release as a draft, with the tag's section of `CHANGELOG.md` as its notes, attaches the two disk images under stable names and publishes it:

| asset | built by | signed |
|---|---|---|
| `Onyx-mac-arm64.dmg`, `Onyx-mac-x64.dmg` | the signer's Mac | Developer ID, notarized, stapled |

The names never change, so `releases/latest/download/<name>` links stay valid.

Only the Mac is published, so the workflow's matrix has only its rows. Its steps for Windows and Linux stay, and a row for each runs them again; with those rows back, the release also carries `Onyx-windows-<arch>-setup.exe`, Velopack's `AlkalineSoftware.Onyx-<version>-win-<arch>-full.nupkg` and `releases.win-<arch>.json`, and `Onyx-linux-<arch>.AppImage` and `.deb`, for x64 and ARM each.

An iPhone and an iPad get theirs through the App Store, apart from the tag's workflow but from the same commit and with the same number: their setup, build, store page and review are `docs/ios.md`, The App Store release. `scripts/release-check.sh` type-checks the device's target with everything else.

## One-time setup on a Mac

- Rust via rustup, plus `rustup target add x86_64-apple-darwin`.
- `cargo install cargo-packager --version 0.11.8 --locked`, the version `release.yml` pins.
- Xcode or its command line tools (`codesign`, `hdiutil`, `notarytool`, `stapler`).
- A `Developer ID Application` certificate in the login keychain (`security find-identity -v -p codesigning` lists it); `SIGN_IDENTITY` names one when there are several.
- The notarytool keychain profile `notarytool-profile` (`xcrun notarytool store-credentials notarytool-profile` once, with the Apple ID, an app-specific password and the team ID); `NOTARY_PROFILE` names another.
- The iCloud container, once, in the developer account at developer.apple.com: under Identifiers, an App ID for `com.alkalinesoftware.onyx` with the iCloud capability; under Identifiers, iCloud Containers, the container `iCloud.com.alkalinesoftware.onyx`, assigned to that App ID; under Profiles, a Developer ID Application profile for that App ID, downloaded to a folder outside the repository, such as `~/Library/MobileDevice/Provisioning Profiles/Onyx.provisionprofile`, with `ONYX_PROVISION_PROFILE` pointing at it in the shell's profile (in CI, the secret `ONYX_PROVISION_PROFILE_B64`). With it, `release-mac.sh` embeds the profile and signs in `macos/Onyx.entitlements`, and a vault made in iCloud goes in Onyx's app library, the folder Finder shows with the icon on it. Without it, the release runs the same, with iCloud vaults as plain folders under `iCloud Drive/Onyx` (`docs/platform.md`, iCloud Drive).
- `gh auth login` with write access to the repository.
- For the Windows type check: `brew install mingw-w64` and `rustup target add x86_64-pc-windows-gnu`.
- For an iPhone and an iPad: everything once, on the Mac, in the developer account and in App Store Connect, is in `docs/ios.md`, One-time setup.
- For the disk image's background and the installer's splash: Python with Pillow (`uv run --with pillow …`) and LXGW WenKai Medium in `~/Library/Fonts`.

## Each release

### 1. Bump the version

`version = "X.Y.Z"` in the root `Cargo.toml`; both crates inherit it. Write the same number in the lock's two entries, `onyx-app` and `onyx-core`, by hand, before anything builds, then check that the lock agrees with the manifests without letting Cargo change it (`--locked` stops with an error where it would) and that nothing else moved:

```
cargo metadata --locked --format-version 1 >/dev/null && git diff --stat Cargo.lock
```

Left to Cargo, a member's new version unlocks the members' own dependencies, and the gpui named by its repository alone is fetched again at its newest commit, which need not build (When something fails).

### 2. Write the changelog section

What is made and waits for this release is in the studio's list: `Rscript scripts/records.R todo onyx`, run in `standards`, its rows marked `release`.

`## vX.Y.Z` at the top of `CHANGELOG.md`, for the person installing the app: a numbered list, a topic in bold and one sentence, small fixes under **Fixes**, ten items at most. `scripts/release-notes.sh X.Y.Z` prints what the release page will show.

When a dependency, a face or a set of icons came or went since the last release, `Rscript scripts/licenses.R` writes the notices again (`crates/onyx-app/assets/licenses.txt`); step 3 stops where they are behind.

### 3. Check it before the tag

Commit the bump and the changelog, then:

```
caffeinate -d -t 14400 &             # the display stays on, so the screen stays unlocked
scripts/release-check.sh X.Y.Z
```

The notary credential is out of reach while the screen is locked (When something fails). An agent starts `caffeinate` as a background command of its own. Do not tag until the check says "ready to tag".

### 4. Push and tag

```
git push origin HEAD                 # the branch
git push origin HEAD:main            # main, fast-forwarded to it
git tag -a vX.Y.Z -m "Onyx vX.Y.Z"
git push origin refs/tags/vX.Y.Z
```

The tests that count are the ones step 3 ran on this commit: `release-publish.sh` refuses a tag on any other.

### 5. Build, sign and notarize the Mac images

From the tagged commit, both chips in one build: the last step of each runs on one core, so the two take the time of one. `release-publish.sh` refuses an image older than the tag's commit.

```
cargo build --release --locked -p onyx-app --target aarch64-apple-darwin --target x86_64-apple-darwin
scripts/release-mac.sh --no-build --notarize --target aarch64-apple-darwin
scripts/release-mac.sh --no-build --notarize --target x86_64-apple-darwin
```

Each run ends with `built dist/Onyx-mac-<arch>.dmg (X.Y.Z, <arch>, signed, notarized)`. Check each run's exit code and last line, not output piped through `tail`.

### 6. Install and run it on Windows and Linux

Skipped while only the Mac is published. Once they are, in VMs, from the installers in `dist/`:

- **Windows**: mark each copied installer as downloaded (``Set-Content <file> -Stream Zone.Identifier -Value "[ZoneTransfer]`r`nZoneId=3"``), run it, and see what SmartScreen shows, then the splash and the window. Both architectures (ARM Windows runs x64 emulated).
- **Linux**: `sudo apt install ./Onyx-linux-arm64.deb`, open it from the app grid; make the AppImage executable and run it. A terminal beside each shows no error.
- In each: the window opens, the sidebar slides, the settings open, and the window closed and opened twice comes back where it was. Start an app the person's way (Explorer, the app grid), not from the VM tool's command runner, whose job ends the app with the command.

A package that does not install or open is a reason to stop and redo from step 3.

### 7. Put them on the release and publish it

```
scripts/release-publish.sh X.Y.Z
```

It refuses unless `release-check.sh` passed on the tag's commit and both images are notarized, stapled and newer than that commit; then it uploads them to a draft, holds each to the checksum GitHub has for it, and publishes the draft as the latest release. A draft is not out: `releases/latest`, which the app's update check follows, names only published releases. The release is not done until it prints "published with notarized Mac images".

### 8. Install the release build here

```
scripts/release-install.sh X.Y.Z
```

It puts the new bundle beside the old and in its place by a rename, never copied over it, since the installed app may be running and a copy over a running app's executable can end it. While the old one runs its files are kept, in `~/Library/Caches/Onyx-replaced.noindex`, until the next install: with them deleted the system refuses every question about its windows, and nothing can move or read them (Mado, December 30, 2026).

### 9. The App Store

From the same commit, before the compiled files go: the iPhone's and the iPad's build, the store's page and the review, as `docs/ios.md`, The App Store release, has them. Sending the version to review waits for the person's word.

### 10. Delete the compiled files

```
scripts/release-clean.sh
```

Every time, without being asked, once step 7 printed its line and the installed copy opens. It deletes `target/` and `dist/`, empties the virtual machines (`scripts/vm-clean.R`), fails if Spotlight finds a second `Onyx.app`, and, when the agent is the dev build's child, hands over to the installed copy once the turn is over: say so in the reply.

`vm-clean.R` empties VMPal's `Windows 11` and `Ubuntu 26`, whichever product left things there: the installers tried, the builds, the trash, the system's old updates and restore points, the machines' snapshots. The freed room goes back to the Mac. The system, the installed app and the build tools stay. A machine that has not run since it was last emptied is passed over, and one with another release's build in it is left to that release. Each is started, emptied and shut down in under a minute, or some minutes after Windows has updated itself, so `release-clean.sh` runs in the background.

Then what waited for the release is marked as out, in `standards`: `Rscript scripts/records.R todo --shipped onyx`.

### 11. Go back to main

What was written after the tag (a lesson of this release, a document) is committed first, so `git status --short` prints nothing. Then:

```
branch=$(git branch --show-current)
git push origin HEAD
git switch main
git pull --ff-only
git merge "$branch"
git push origin main
```

`git status -sb` says `## main...origin/main` and nothing else. The next piece of work begins from there (`AGENTS.md`, Beginning and ending a piece of work).

## The fonts fetched when asked

The faces Settings, Fonts fetches are the studio's packs, on a release of the standards' repository: how one is added or changed is in their `docs/fonts.md`, Packs. `onyx-core/src/packs.rs` is written there (`scripts/font-packs.R --rust`) and holds each pack's size and SHA-256; an app takes only the packs it was built with. The packs on this repository's own `fonts` release are fetched by the versions up to v1.1.0 and stay there.

## Redoing a release under the same tag

Delete the release and the tag on both sides, cancel a run still going, then repeat from step 3 with the new commit; the images are rebuilt, tried and published again:

```
gh release delete vX.Y.Z --yes
git tag -d vX.Y.Z
git push origin :refs/tags/vX.Y.Z
```

An agent's auto mode refuses these as destructive unless the person allowed them; otherwise the person runs them.

## Signing in CI

For a release with no signer's Mac at hand. With five repository secrets, `release.yml`, run by hand on the tag, signs and notarizes the Mac images itself, and the last step is `gh release edit vX.Y.Z --draft=false --latest`:

```
security export -k login.keychain-db -t identities -f pkcs12 -P "<passphrase>" -o /tmp/cert.p12
gh secret set MACOS_CERTIFICATE_P12 < <(base64 -i /tmp/cert.p12)
gh secret set MACOS_CERTIFICATE_PASSWORD --body "<passphrase>"
gh secret set APPLE_ID --body "<Apple ID email>"
gh secret set APPLE_APP_PASSWORD --body "<app-specific password>"
gh secret set APPLE_TEAM_ID --body "<team id>"
rm /tmp/cert.p12
```

## Signing on Windows

Azure Artifact Signing: an account (Basic), identity validation with a government ID, a Public Trust certificate profile, and an app registration given the Certificate Profile Signer role. Then:

```
gh secret set AZURE_TENANT_ID --body "<tenant id>"
gh secret set AZURE_CLIENT_ID --body "<client id>"
gh secret set AZURE_CLIENT_SECRET --body "<client secret>"
gh variable set ARTIFACT_SIGNING_ENDPOINT --body "https://<region>.codesigning.azure.net/"
gh variable set ARTIFACT_SIGNING_ACCOUNT --body "<account name>"
gh variable set ARTIFACT_SIGNING_PROFILE --body "<certificate profile name>"
```

The client secret expires within two years. `Get-AuthenticodeSignature .\Onyx-windows-x64-setup.exe` says whether an installer is signed.

## The stores

- **Mac App Store**: not used. The Mac's copy is the one on GitHub's releases, and the iPhone's and the iPad's app is kept off a Mac (`docs/ios.md`, In App Store Connect).
- **Microsoft Store**: reserve the name in Partner Center, then `gh variable set STORE_IDENTITY_NAME`, `STORE_PUBLISHER` and `STORE_PUBLISHER_NAME` from Product identity. After step 7, `gh run download <run-id> --pattern 'store-*' --dir dist/store` and submit both packages; give the reason for `unvirtualizedResources`.
- **Snap Store**: register the name at snapcraft.io and ask for classic confinement on the forum. Then `snapcraft export-login --snaps=onyx --acls package_access,package_push,package_update,package_release - | gh secret set SNAPCRAFT_STORE_CREDENTIALS` and `gh variable set SNAP_CHANNEL --body stable`; every release run uploads both snaps from then on.

## When something fails

Every failure met while cutting a release gets a line here once it is solved, with what would have caught it.

- **"No Keychain password item found for profile"** while the profile is in place: the screen is locked, and the profile's keychain opens only while it is unlocked. Keep the display on (step 3) and notarize while the person is at the Mac.
- **gpui_macros fails to build, or the lock names another wgpu commit, after a version bump**: Cargo re-resolved the members' dependencies and fetched gpui's newest commit, since the gpui in the manifests names no revision. Put back the lock as the last commit has it and write the new version in its two entries by hand (step 1); `git diff --stat Cargo.lock` after a bump shows only those lines and the dependencies added.
- **`generate_icon_enum: failed to read` a path that is gone**: the repository's folder was moved or renamed with `target/` in it, and build scripts' saved output still names the old path, which `release-check.sh` finds. `cargo clean`, and let a release build start clean rather than from objects that hold the old path.
- **A test passes here and fails on Windows or Linux**: only step 3's Windows type check looks at them here. `gh workflow run rust --ref <branch>` runs the tests on every system, by hand, before either is published again. v1.1.0's first run failed on Linux alone, where a copied file gets today's date; `gh workflow run rust --ref <branch>` runs the tests on every system before the branch is on `main`, and takes forty minutes.
- **"API rate limit exceeded" from `gh`** (Emaki v0.7.0 and Kotoba v0.2.0, released together): GitHub allows an account 5,000 requests an hour, shared by every tool signed in to it (`gh`, each agent's session, GitHub Desktop), and `gh run watch` asks every 3 seconds unless told otherwise, several requests each time, so two releases watched at once spent the hour and publishing was refused until it reset. Step 4 watches once a minute (`--interval 60`); keep to one watcher a run, and a loop of your own that asks GitHub waits a minute between asks too. `gh api rate_limit` says what is left and does not count against it.
- **`git push origin HEAD:main` is refused as non-fast-forward**: `main` has a commit the release branch does not, such as a fix made on GitHub. Merge `origin/main` into the branch, keeping the branch's side where both changed the same line, and run step 3 again on the merge. `git merge-base --is-ancestor origin/main HEAD` after a `git fetch` finds it before the check.
- **The Windows job cannot find a type**: a line used on every platform leans on something gated for Unix; `release-check.sh` runs the type check that finds it.
- **`hdiutil create` fails with "Resource busy"** on a runner: `release-mac.sh` tries five times; re-run only that job with `gh run rerun <run-id> --failed`.
- **Finder "AppleEvent timed out (-1712)"**: allow the terminal to control Finder (Privacy & Security, Automation) and run again.
- **"ONYX_PROVISION_PROFILE is not set" while the shell's profile sets it**: the commands run in a shell that reads no profile, an agent's among them. Export it in the same command as `release-check.sh` and `release-mac.sh`; v1.0.1's images went out without the iCloud container this way, when the check only warned.
- **Notarization rejected**: `xcrun notarytool log <submission-id> --keychain-profile notarytool-profile`; look for a binary without the hardened runtime.
- **The Mac images on the release are ad-hoc signed**: step 7 was skipped. `spctl -a -vv /Applications/Onyx.app` must say "Notarized Developer ID".
- **Two Onyxs in Launchpad or Spotlight**: `mdfind "kMDItemFSName == 'Onyx.app'"`; keep only `/Applications/Onyx.app`.
