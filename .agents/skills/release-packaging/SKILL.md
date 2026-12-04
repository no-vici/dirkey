---
name: release-packaging
description: Optimizing Rust binary size, generating POSIX/Fish shell integration wrappers for cd-on-quit, and creating Homebrew/AUR packaging manifests.
---

# Release & Packaging Guide
- Keep release binaries under 500KB using `opt-level = "z"`, `lto = true`, `codegen-units = 1`, and `strip = true`.
- Provide shell integration snippets for `sh`/`bash`/`zsh` and `fish` that read the last directory from a temporary file (`-p` flag) upon exit.
- Maintain clean release workflows for Linux (`x86_64`, `aarch64`) and macOS (Universal/Apple Silicon) suitable for a `homebrew-dirkey` tap and Arch `PKGBUILD`.
