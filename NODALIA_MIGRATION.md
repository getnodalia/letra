# Nodalia migration: Letra

Category: secondary app.
Status: renamed to Letra throughout, own release workflows, as of 2026-11-13. Evidence: the pull
request that adds this file.

## Current state

Pure-Rust word processor (egui), MIT OR Apache-2.0. Cargo git dependencies come from
getnodalia/foundation and nodalia-design. The gate, FreeBSD, Nix, packaging lint, AGENTS.md and
git-sources checks call getnodalia/foundation's reusable workflows pinned by commit. Releases run
on Letra's own workflows (`release-auto.yml` with Foundation's release-tag and release-publish,
then `release-linux.yml`, `release-macos.yml` and `release-windows.yml`). Every name is Letra's,
internal ones included. There is no upstream sync.

Letra keeps `.docx` as its document format (decision of 2026-11-13): upstream never had a file
format of its own, so there is no old extension to rename.

## Inherited dependencies still pending

Resolved: fonts, translations and the shared libraries come from getnodalia/foundation's vendor branches, and nothing in `Cargo.toml` names another organisation.

## Technical debt

- Windows ARM64 is not packaged yet (the inherited workflow was removed); `release-windows.yml`
  builds x64.
- The translation catalog is still named `wordcraft.tsv`.

## Reusable Nodalia components

The shared UI now depends directly on Foundation 1.0 for translations and font builds.
The document readers use Foundation code pages and retain the Strict OOXML revision of the XML reader.
The [snapshot catalogue](https://github.com/getnodalia/foundation/blob/fe9cc98193667c786689be0b338d2c423c64c5fa/status/direct-libraries.json)
records the source and dependency revisions. Keep the 0.x forwarding packages out of Cargo.lock when updating these libraries.

getnodalia/foundation (vendored crates, fonts, translations, reusable workflows);
getnodalia/nodalia-design (theme, icons, `nodalia-update`).

## NDL work pending

The interface in the Nodalia Design Language: islands, the hamburger menu with About,
Preferences and Keyboard shortcuts, NDL window controls on Linux only, Windows-style caption buttons in the app's own title bar on Windows (nodalia-caption), the global menu over D-Bus.

## Recommended order

1. The NDL interface.
2. Language packs published from Foundation.
3. Windows ARM64 packages in `release-windows.yml`.
