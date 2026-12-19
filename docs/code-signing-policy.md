# Code signing policy

Free code signing provided by [SignPath.io](https://about.signpath.io/), certificate by [SignPath Foundation](https://signpath.org/).

This page is the code signing policy for codecensus. It follows the [SignPath Foundation terms for open source projects](https://signpath.org/terms).

**Status.** The project has applied for the SignPath Foundation certificate. Until SignPath Foundation approves it, Windows releases are not signed and `Get-AuthenticodeSignature` reports `NotSigned`. The release workflow starts signing by itself once the repository is configured, so this status line is the only text that changes.

## What is signed

Only Windows release binaries that this repository builds from its own source are signed:

- `codecensus.exe`, the scanner in the `codecensus-x86_64-pc-windows-msvc.zip` archive,
- `codecensus_desktop.exe`, the desktop app,
- `codecensus-desktop-setup-<version>-x64.exe`, the installer. It carries the signed app and the signed scanner.

The Visual C++ runtime DLLs in the installer keep Microsoft's own signature. The uninstaller and the Flutter engine DLLs are not signed by this project. macOS and Linux releases are not signed by SignPath. See [Verify before you run](verify-before-you-run.md) for how those are checked.

## How a binary gets signed

1. A maintainer pushes a version tag. The [release workflow](../.github/workflows/release.yml) builds the binaries on GitHub-hosted runners from the tagged commit. Nothing is signed from a branch, a pull request, a fork or a manual run.
2. The workflow uploads the unsigned binary as a GitHub Actions artifact and submits it to SignPath with the [SignPath GitHub Action](https://github.com/SignPath/github-action-submit-signing-request). SignPath checks that the artifact came from this repository's workflow run, from the allowed branch and commit.
3. A team member with the approver role approves the signing request in SignPath. Nobody else can release a signed binary.
4. The workflow downloads the signed binary, checks that `Get-AuthenticodeSignature` reports `Valid` with SignPath Foundation as the publisher, and only then puts it into the release archive and the installer. It does not publish a binary that failed that check.

The artifact configuration is [`.signpath/artifact-configuration.xml`](../.signpath/artifact-configuration.xml). It lists the files that may be signed and enforces the product name.

## Team roles

- Committers and reviewers: the people with write access to the [repository](https://github.com/rafazafar/codecensus). Pull requests from anyone else are reviewed by a committer before they merge.
- Approvers: the owners of the repository.

Everyone in these roles uses multi-factor authentication for both SignPath and GitHub.

## Privacy policy

This program will not transfer any information to other networked systems unless specifically requested by the user or the person installing or operating it.

codecensus scans a folder on the user's own machine and writes a report there. The scanner and the app do not open network connections, and a CI test blocks and audits outbound traffic to show it (see [Windows installer](desktop-windows-installer.md)). The [security policy](../SECURITY.md) explains how to report a problem privately.

## Verify a signature

```powershell
Get-AuthenticodeSignature .\codecensus.exe | Format-List Status,SignerCertificate
```

`Status` must be `Valid` and the signer certificate's subject must name SignPath Foundation. Also compare the SHA-256 and the build attestation as described in [Verify before you run](verify-before-you-run.md).

## Maintainers: turning signing on

Signing needs a public repository, an approved SignPath Foundation application and four repository settings. The release workflow signs only when all four exist. Without them it builds and ships the unsigned releases it always did.

| Setting | Kind | Value |
| --- | --- | --- |
| `SIGNPATH_ORGANIZATION_ID` | Variable | The SignPath organization ID |
| `SIGNPATH_PROJECT_SLUG` | Variable | The slug of the SignPath project |
| `SIGNPATH_POLICY_SLUG` | Variable | The slug of the release signing policy |
| `SIGNPATH_API_TOKEN` | Secret | An API token of a SignPath CI user with permission to submit to that policy |

In SignPath, set the artifact configuration of the project to [`.signpath/artifact-configuration.xml`](../.signpath/artifact-configuration.xml) and make it the default. Add the GitHub.com trusted build system to the organization and link it to the project. Require origin verification and restrict the signing policy to the release branch.

Each release makes three signing requests, one for the scanner, one for the app and one for the installer. Each waits up to an hour for approval. The unsigned archive of the same build is kept as the `unsigned-x86_64-pc-windows-msvc` run artifact, and `reproducibility.json` compares that archive with the independent rebuild, because the signed archive can never match an unsigned rebuild.
