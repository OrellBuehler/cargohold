# Release

A tag such as `v0.1.0` starts [`release.yml`](../.github/workflows/release.yml). It builds everything on GitHub's machines, signs it, and leaves a draft of the release. Nobody sees the draft until someone publishes it.

| File | What it is |
| --- | --- |
| `cargohold-<target>.tar.gz` | The tool `cargohold`, one program for Linux on x64 and arm64 and for Macs with Apple's processors. It creates and ports apps, builds them, and brings the admin panel along |
| `cargohold-panel.tar.gz` | The files of the admin panel, for a build without the tool |
| `dependencies.cdx.json` | All dependencies of the libraries, the tool and the panel, with version, checksum and licence, in the CycloneDX format. A Rust library that contains `unsafe` has the reason why it is accepted |
| `THIRD-PARTY-LICENSES.txt` | Their licences in full |
| `SHA256SUMS` | Checksums of the files above |

## Make a release

1. Set `version` in `[workspace.package]` of `Cargo.toml` and run `cargo check`. Write `docs/release-notes/v0.1.0.md`. Merge both.
2. `git tag v0.1.0 && git push origin v0.1.0`
3. Look at the draft on the releases page and publish it.

A pull request that changes the workflow runs it too, without the signature and the draft.

## Check a download

```sh
gh attestation verify cargohold-x86_64-unknown-linux-musl.tar.gz --repo OrellBuehler/cargohold
```

This shows that the file was built from this repository, by this workflow, from which commit. The signatures are GitHub's [artifact attestations](https://docs.github.com/en/actions/concepts/security/artifact-attestations). They are written to a public log, so there is no key to keep.

## crates.io

The libraries are not there yet. crates.io takes no library that needs a changed copy of another one, and Cargohold needs its [changed MongoDB driver](../vendor/mongodb/CHANGES.md), which builds without C. Its makers have to accept the change first. After that, each library in `[workspace.dependencies]` needs a `version` next to its `path`, and `crates/cli` needs its own copies of the files that it takes from the root of the repository and from `packages/panel`.

Until then an app gets Cargohold from this repository. `cargohold new` and `cargohold port` of a released tool write the tag of the release into the app's `Cargo.toml`.
