# Packaging

Two routes, deliberately different.

Every route ships two binaries side by side: `alterion-open-deck`, the
editor, and `alterion-deck-launcher`, a small splash that checks for an
update, starts the editor and fades once the editor's window is ready. Menu
entries, shortcuts and file associations start the launcher, and the launcher
looks for the editor in its own directory first, so the two are always
installed into the same one. Both are built with:

```
cargo build --release -p adk-app -p adk-launcher
```

The window is drawn by gpui. There is no webview on any platform, so nothing
like WebKitGTK or WebView2 has to be present on the machine it runs on.

Both binaries build against `alterion-open-app-shell`, which has to be checked
out beside this repository (`../alterion-open-app-shell`): the editor and the
launcher are built on it, and it holds the patched copies of gpui the
workspace's `[patch.crates-io]` points at. Every script here looks for it
there, or at `ALTERION_SHELL_DIR`.

## File types

Open Deck has no file type of its own. Every route registers it for the
presentation types it works with:

| Extension | MIME type |
|---|---|
| `.pptx` | `application/vnd.openxmlformats-officedocument.presentationml.presentation` |
| `.potx` | `application/vnd.openxmlformats-officedocument.presentationml.template` |
| `.ppsx` | `application/vnd.openxmlformats-officedocument.presentationml.slideshow` |
| `.odp` | `application/vnd.oasis.opendocument.presentation` |
| `.ppt` | `application/vnd.ms-powerpoint` |

Because these types belong to somebody else, each platform is asked to offer
Open Deck for them rather than hand them over outright: the person's own
choice of default application is left alone wherever the platform keeps one.

## Linux, via the AUR

No installer. `makepkg` builds from source and `pacman` owns the files, which is
what Arch users expect. See `aur/README.md`.

```
cd packaging/aur && makepkg -si
```

## Linux, everywhere else

```
packaging/linux/package.sh
```

builds the two binaries and writes, into `target/release-artifacts`:

- `alterion-open-deck-<version>-x86_64-linux.tar.gz`, the flat tarball
  `install.sh` and the in-app updater download. Its name and layout are what
  copies already installed look for, so neither changes.
- `.deb` and `.rpm` of the same tree, when [nfpm](https://nfpm.goreleaser.com)
  is installed (`nfpm.yaml` holds their dependencies).
- an `.AppImage`, when `appimagetool` is installed or `APPIMAGETOOL_URL` says
  where to fetch it.

A format whose tool is missing is skipped with a note, so the tarball always
comes out. The binaries need the glibc of the machine that built them or
newer; the release workflow therefore also builds a `-compat` set on Ubuntu
22.04 (glibc 2.35), which neither `install.sh` nor the updater picks up.

## Windows, via an installer

An NSIS installer that cross-builds from Linux, so releases can be cut from the
same machine.

```
packaging/windows/build-installer.sh
```

It produces `packaging/windows/dist/AlterionOpenDeck-<version>-setup.exe`,
which installs the editor and the launcher, adds Start menu and desktop
shortcuts that start the launcher, offers Open Deck for the presentation types
above (Open With, and Default Apps through `RegisteredApplications`; the
default only for a type nothing else has claimed), all through the launcher,
which hands the path on, and writes an Add or Remove Programs entry with a
working uninstaller. The uninstaller takes out only its own values from the
shared extension keys.

### What the machine being installed onto needs

Nothing that has to be installed by hand, and in particular **not Rust**: the
installer carries a compiled binary, and the Rust toolchain is only ever needed
on the machine doing the building.

There is one runtime piece, and the installer deals with it:

- **MinGW runtime libraries.** A binary built against the GNU toolchain can
  want a few of these beside it. The build script reads the actual list out of
  both compiled binaries with `objdump` rather than guessing, and copies only
  those. Often there are none, because Rust links most of it statically.

There is no WebView2 runtime to fetch or install.

Prerequisites on Arch:

```
pacman -S nsis mingw-w64-gcc imagemagick
rustup target add x86_64-pc-windows-gnu
```

The two `.ico` files (the application and the document) are generated from the
SVGs in `linux/` at build time, so no binary icon is kept in the repository.

## macOS

```
packaging/macos/build-dmg.sh
```

It produces `packaging/macos/dist/AlterionOpenDeck-<version>.dmg`, holding a
universal `Alterion Open Deck.app` (Apple silicon and Intel in one binary,
joined with `lipo`) beside a link to Applications, so installing is a drag.
The launcher is in `Contents/MacOS` beside the editor, but the bundle's
executable is still the editor: the Finder hands a double clicked deck to that
executable as an Apple Event rather than as an argument, and the launcher only
passes its argument on. The presentation types are claimed through the
bundle's `Info.plist` (`CFBundleDocumentTypes`, with the types themselves
declared under `UTImportedTypeDeclarations`), the same associations the Linux
desktop entry and the Windows installer set up.

**This has to run on a Mac.** Apple's SDK may not be redistributed, so unlike
Windows there is no cross-compiling to it from Linux. Everything the script
uses beyond Rust (`hdiutil`, `iconutil`, `sips`, `lipo`, `codesign`) ships with
macOS and the Xcode command line tools:

```
xcode-select --install
```

Nothing needs to be installed on the machine the app is *used* on. The window
is drawn by gpui on Metal, which is part of macOS.

### Signing

Signing is optional and off by default, and the build works without it. An
unsigned image still opens, but the first launch on any other Mac is refused by
Gatekeeper with "the developer cannot be verified"; right clicking the
application and choosing Open gets past it, once per machine.

To avoid that entirely you need an Apple Developer account, then:

```
SIGN_ID="Developer ID Application: Your Name (TEAMID)" \
NOTARY_PROFILE=alterion \
  packaging/macos/build-dmg.sh
```

Set the keychain profile up once with:

```
xcrun notarytool store-credentials alterion \
  --apple-id you@example.com --team-id TEAMID --password APP_SPECIFIC_PASSWORD
```

Signing uses the hardened runtime, which notarisation requires. No extra
entitlements are needed. Each executable in `Contents/MacOS` (the editor and
the launcher) is signed on its own, then the bundle over them.

The release workflow does all of this on GitHub when these secrets are set in
the `release-signing` environment (Settings, Environments, release-signing,
Environment secrets):

| Secret | What it holds |
|---|---|
| `MACOS_CERTIFICATE_P12` | The Developer ID Application certificate and its private key, exported from Keychain Access as a `.p12`, then base64 encoded: `base64 -i cert.p12 \| pbcopy` |
| `MACOS_CERTIFICATE_PASSWORD` | The password chosen when exporting the `.p12` |
| `APPLE_API_KEY_P8`, `APPLE_API_KEY_ID`, `APPLE_API_ISSUER_ID` | An App Store Connect API key (Users and Access, Integrations, Team Keys, role Developer): the `.p8` file's text, its key ID and the issuer ID |
| or `APPLE_ID`, `APPLE_APP_PASSWORD`, `APPLE_TEAM_ID` | An Apple ID, an app-specific password from account.apple.com, and the team ID |

Without the certificate the image is signed ad hoc. With the certificate but
neither notarisation set, it is signed but Gatekeeper still warns.

## Releases

Pushing a `v<version>` tag builds everything on GitHub Actions
(`.github/workflows/release.yml`):

| Job | Runs on | Produces |
|---|---|---|
| Linux | `ubuntu-latest` | `.tar.gz`, `.deb`, `.rpm`, `.AppImage` |
| Linux compat | `ubuntu-22.04` | the same, named `...-x86_64-linux-compat.*` |
| Windows shaders | `windows-latest` | gpui's compiled Direct3D shaders, an input to the Windows job |
| Windows | `ubuntu-latest`, cross-built | `AlterionOpenDeck-<version>-setup.exe` |
| macOS | `macos-latest` | `AlterionOpenDeck-<version>.dmg` (universal) |
| Release | `ubuntu-latest` | `SHA256SUMS`, `SHA256SUMS.asc`, `latest`, and a draft release holding all of it |

The tag must be `v` followed by the version in `Cargo.toml`, and
`CHANGELOG.md` must have a `## <version>` section, which becomes the release
notes; either mistake stops the run before anything is built. If the macOS
job fails for want of a runner, the draft goes out without the `.dmg`, with a
warning; rerunning the failed jobs adds it and rewrites the checksums.

So a release is:

```
packaging/release.sh --tag      # push the tag; Actions builds the draft
# open the draft on GitHub, check it, publish it as latest (not prerelease)
GITLAB_TOKEN=... packaging/release.sh --mirror
```

The last step matters: the updater asks GitLab first, so until the release is
mirrored there no installed copy hears about it. `--mirror` refuses a draft.

`packaging/release.sh --all` still builds and publishes everything this
machine can build, without Actions; see the top of that script.

### What the repository needs

Settings > Secrets and variables > Actions:

- **Variable** `ALTERION_SHELL_REPO`: the git URL of the app shell, which the
  workspace builds against from beside this checkout. Optionally
  `ALTERION_SHELL_REF` to pin a branch or tag.
- **Secret** `SIBLINGS_TOKEN`: a read token for the shell, only if it is
  private.
- **Environment** `release-signing`, holding the secrets `RELEASE_GPG_KEY`
  (the release key's private half, ASCII armoured) and
  `RELEASE_GPG_PASSPHRASE`. Its public half has to be committed as
  `linux/alterion-open-deck-signing-key.asc`; the run checks the secret
  against it. Without the secrets the `.rpm` and `SHA256SUMS` go out unsigned,
  with a warning.

## Shared assets

`linux/` holds the desktop entry (whose `Exec=` starts `alterion-deck-launcher`;
`install.sh` rewrites it to the full installed path), the scalable application
icon, the document icon (installed once under each presentation type's icon
name, in the hicolor fallback theme, so an icon theme's own presentation icon
still wins) and a MIME definition of the five presentation types for a system
whose MIME database lacks them. The Windows and macOS icons are generated from
the same SVGs.
