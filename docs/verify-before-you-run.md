# Verify before you run

Download the archive for your platform from the publisher's GitHub Releases page. Download its matching `.sha256` and `.sigstore.json` files. Check the GitHub repository and release tag against the ones supplied by the publisher.

## Check the checksum

Set `archive` to the name of the file you downloaded. Put the checksum file next to the archive.

```sh
archive=codecensus-x86_64-unknown-linux-musl.tar.xz
sha256sum -c "$archive.sha256"   # Linux
shasum -a 256 -c "$archive.sha256"   # macOS
```

On Windows, run this in PowerShell. Compare the printed hash with the hash in the checksum file.

```powershell
Get-FileHash -Algorithm SHA256 .\codecensus-x86_64-pc-windows-msvc.zip
```

## Verify the build and signer

Set `repo` and `tag` to the expected publisher repository and release tag. Run these commands before extracting the archive.

```sh
repo=COMPANY_ORG/codecensus
tag=v0.1.0
workflow="$repo/.github/workflows/release.yml"

gh attestation verify "$archive" --repo "$repo" \
  --signer-workflow "$workflow" --source-ref "refs/tags/$tag"

cosign verify-blob "$archive" --bundle "$archive.sigstore.json" \
  --certificate-identity "https://github.com/$workflow@refs/tags/$tag" \
  --certificate-oidc-issuer https://token.actions.githubusercontent.com
```

Inspect `codecensus.cdx.json` for the software bill of materials and `build-provenance.json` for the commit and build run. `reproducibility.json` compares the two archive hashes for each platform: `original_sha256` is the release build and `rebuild_sha256` is the independent rebuild. When the Windows binaries are signed, `original_sha256` is the archive from before signing, because a signed archive can never match an unsigned rebuild. The entry then also has `published_sha256`, the hash of the signed archive you download, and `unsigned_archive`, the name of the unsigned archive that is published beside it. Use the unsigned archive only to compare, never to run. If hashes differ, `changed_files` lists files with different contents or names. An empty list means that file contents match and the difference is in archive packaging, such as metadata or compression.

## Check operating system signatures

Windows binaries are signed with a certificate from SignPath Foundation, as the [code signing policy](code-signing-policy.md) describes. While that signing is not switched on, Windows releases are unsigned and `Get-AuthenticodeSignature` reports `NotSigned`. macOS releases are not signed (see [the macOS bundle notes](desktop-macos-bundle.md)), so the checksum and attestation above are the checks for them.

On macOS, if a release ever lists a Developer ID signature, check it and the Gatekeeper assessment.

```sh
codesign --verify --strict --verbose=2 ./codecensus
codesign -dv --verbose=4 ./codecensus
spctl --assess --type execute --verbose=4 ./codecensus
```

On Windows, extract `codecensus.exe` from the ZIP, or use the installer, and check the signature.

```powershell
Get-AuthenticodeSignature .\codecensus.exe | Format-List Status,SignerCertificate
```

For a signed release, `Status` is `Valid` and the signer certificate's subject names `SignPath Foundation`. `NotSigned` means the release is unsigned; rely on the checksum and attestation. `HashMismatch` or `NotTrusted` means do not run the file.

## Run offline

Follow the [isolated run instructions](../README.md#run-in-isolation). For Docker, use the Linux archive, disable networking with `--network none`, and mount the input read-only.
