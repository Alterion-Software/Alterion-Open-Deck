# AUR packaging

The AUR package builds from source with cargo and installs straight into the
system. There is no installer on Linux: `makepkg` and `pacman` do that job.

```
cd packaging/aur
makepkg -si
```

`sha256sums` is `SKIP` until there is a tagged release to hash. Once a tag
exists, replace it with the real digest:

```
makepkg -g >> PKGBUILD
```

Installed files:

| Path | What |
| --- | --- |
| `/usr/bin/alterion-open-deck` | the editor |
| `/usr/bin/alterion-deck-launcher` | the splash that starts it, beside it |
| `/usr/share/applications/…desktop` | menu entry, starts the launcher, opens `.pptx`, `.potx`, `.ppsx`, `.odp` and `.ppt` files |
| `/usr/share/icons/hicolor/scalable/apps/…svg` | the icon |
| `/usr/share/icons/hicolor/scalable/mimetypes/…svg` | the document icon, once per presentation type |
| `/usr/share/mime/packages/…xml` | the presentation types, for a system whose MIME database lacks them |

There is no webview dependency. The window is drawn by gpui, which needs
`libxcb`, `libxkbcommon`, `libxkbcommon-x11` and `fontconfig` at run time, and
the binaries are built by `cargo build --release -p adk-app -p adk-launcher`
against the shared app shell (`alterion-open-app-shell`), which the PKGBUILD
fetches beside the source.
