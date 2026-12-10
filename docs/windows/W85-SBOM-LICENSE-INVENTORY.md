# W85 — Windows SBOM and license inventory

## Scope and status

This is a source-and-evidence inventory for the Windows application path. It is
not a complete SBOM, legal advice, or distribution approval. Debug unsigned
MSI/NSIS bundles were generated and their configured resources were hash-checked,
but they are not release candidates. Source, lockfile, and resource-map presence
alone is not treated as proof of final package contents.

The native media baseline is libmpv candidate run `41150745596`, DLL SHA-256
`6a6ac973ecb495b6799b32d221fdf357f212f9cbd65bc01599670ed6b9d13f56`. Its
source, notices, link evidence, and limitations are recorded in
[candidate validation](LIBMPV-CANDIDATE-VALIDATION.md) and
[license closure](LIBMPV-LICENSE-CLOSURE.md).

## Component inventory

| Component | Evidence in this checkout | Distribution and license status |
| --- | --- | --- |
| Project application | Root `Cargo.toml` declares `GPL-3.0-or-later`; `docs/LICENSING.md` records project provenance and release requirements. | Preserve project license and corresponding application source/build/install inputs for any binary distribution. No app release is approved. |
| Rust dependencies | Windows-filtered metadata resolved 482 packages (9 workspace and 473 external); the license-closure review records 718 vendored package directories and checksum verification. | Metadata and notice collection are evidence, not a per-license legal review or proof every package is linked into the final executable. Reconcile against the exact release build. |
| libmpv, mpv and FFmpeg | Selected DLL hash and matching source-pair evidence are recorded in `LIBMPV-CANDIDATE-VALIDATION.md`. The recipe selects GPL-enabled mpv/FFmpeg; FFmpeg codec/filter inputs are static in the DLL. | Candidate is a development build. Preserve native sources, build recipe, notices and compiler/runtime evidence. The GCC/MinGW source and effective-build mapping still have documented confidence limits; no legal clearance is claimed. |
| Frontend dependencies | `LIBMPV-LICENSE-CLOSURE.md` records the isolated npm inventory, checked package sources, and the subset found in built client source maps. | Installed packages are not equivalent to shipped code. Compare the exact production build and notices against the final installer. The prepared supplement is distributor material, not an upstream grant. |
| Fonts | Windows resources name Fraunces, Space Grotesk, Space Mono and Hugeicons notices. Fontsource font files use OFL-1.1; Hugeicons free icons declare MIT. Skins also contain `.ttf` files with accompanying `OFL.txt`. | Keep each applicable original notice with the fonts/icons actually shipped. Verify final payload paths and hashes. |
| Built-in skins | `skins/` contains ten manifests with `CC0-1.0` metadata and previews; custom-font skins carry OFL text. `docs/SKINS.md` defines the manifest contract. | The Windows bundle resource map does not explicitly package `skins/`; no final installer from this checkout was inspected. Do not claim these source assets are present in the Windows package. Review imported user skins separately from bundled assets. |
| yt-dlp and download-time FFmpeg | The inherited daemon invokes external `yt-dlp`; download documentation describes FFmpeg as an external dependency. The current Windows Tauri resource map contains neither executable. | Windows download support is not established by this source inventory. Do not treat those external tools as bundled Windows components. If a future Windows package bundles either tool, inventory its exact executable, build options, notices and corresponding sources. |
| WebView2 loader/runtime | The license-closure review identifies the statically linked WebView2 loader version and its SDK notice. | The loader is distinct from the installed WebView2 Runtime. Review any bootstrapper/runtime redistributable separately if one is added. |

The selected NSIS debug bundle's 16 configured resources matched their source
files by SHA-256, including the selected libmpv DLL. The bundle was not
installed; this does not establish a release payload inventory. Earlier W80
evidence also checked both debug formats. Details are recorded in the W80 and
W85 changelog entries.

## W85 closure gates

1. Build the selected NSIS installer from one recorded commit and extract it.
2. Reconcile its file inventory and hashes with the exact DLL, frontend
   output, fonts/icons, licenses and runtime dependencies.
3. Generate a machine-readable SBOM from those resolved build inputs and record
   the exact native FFmpeg/mpv configuration. Do not infer codec membership from
   an upstream project name or source archive alone.
4. Match every shipped component to its license/notice and required source or
   relinking material; inspect exceptions and unknown license metadata.
5. Preserve the exact application and native corresponding-source materials in
   a durable, versioned distribution location before any public release.
6. Obtain distributor/legal review for the exact combined artifact. Engineering
   inventory is not a compliance certification.

W85 remains open until these gates are completed for an exact candidate package.
