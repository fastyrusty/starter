# Releasing

No tag or release without the owner's explicit OK.

1. Update `CHANGELOG.md`: move `[Unreleased]` entries under a new `## [x.y.z] - YYYY-MM-DD`
   heading and fix the compare links at the bottom.
2. Bump `version` in the root `Cargo.toml` (and `Cargo.lock`) in a **separate commit**
   `Bump version to x.y.z`, pushed to `main`.
3. Wait for a green CI run on that commit.
4. Create an annotated tag `vx.y.z` on it and push it. The release workflow checks that the
   tag equals the `Cargo.toml` version, then builds the binaries and `SHA256SUMS`.
5. Copy the changelog section into the release notes.
