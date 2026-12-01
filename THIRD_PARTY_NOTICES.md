# Third-party notices

The trainer's project-owned implementation is Rust. Compatibility behavior and
catalog data were ported with reference to MIT-licensed components. Their original
copyright and permission notice is retained in
`licenses/compatibility-components-MIT.txt`. A language rewrite does not remove
that provenance or justify changing the original notice.

Cargo.lock records the exact dependency versions. Dependency license texts and
font notices are included under `licenses/dependencies`; the package/license
index is `licenses/DEPENDENCIES.md`. The index includes target-specific packages
which are not necessarily linked into the Windows release.

The menu uses egui and egui-directx11. The hook adapter uses the minhook Rust
wrapper and the upstream MinHook C library. Windows bindings use windows and
windows-sys. Third-party names in legal notices identify their respective work;
they are not trainer branding.

No game assets, game executable, saves, or Microsoft fonts are distributed.
