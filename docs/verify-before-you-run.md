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

Inspect `codecensus.cdx.json` for the software bill of materials and `build-provenance.json` for the commit and build run. `reproducibility.json` compares the two archive hashes for each platform. If hashes differ, `changed_files` lists files with different contents or names. An empty list means that file contents match and the difference is in archive packaging, such as metadata or compression.

## Check operating system signatures

The company signing identities are tracked in [#28](https://github.com/rafazafar/codecensus/issues/28). For a release that lists native signatures, check the extracted executable and compare the signer with the identity supplied by the publisher.

On macOS, check the Developer ID signature and Gatekeeper assessment.

```sh
codesign --verify --strict --verbose=2 ./codecensus
codesign -dv --verbose=4 ./codecensus
spctl --assess --type execute --verbose=4 ./codecensus
```

On Windows, check that Authenticode reports `Valid` and inspect the signer certificate.

```powershell
Get-AuthenticodeSignature .\codecensus.exe | Format-List Status,SignerCertificate
```

## Run offline

Follow the [isolated run instructions](../README.md#run-in-isolation). For Docker, use the Linux archive, disable networking with `--network none`, and mount the input read-only.
