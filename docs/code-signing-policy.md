# Code signing policy

Free code signing provided by [SignPath.io](https://about.signpath.io/), certificate by [SignPath Foundation](https://signpath.org/).

This page is the code signing policy for codecensus. It follows the [SignPath Foundation terms for open source projects](https://signpath.org/terms).

**Status.** Windows signing is not active yet. The project is preparing its application to SignPath Foundation. Until SignPath Foundation approves the application and the repository has the signing settings below, Windows releases are unsigned and `Get-AuthenticodeSignature` reports `NotSigned`. The release workflow starts signing by itself once the repository is configured, so this status line is the only text that changes.

## What is signed

Only Windows release binaries that this repository builds from its own source are signed:

- `codecensus.exe`, the scanner in the `codecensus-x86_64-pc-windows-msvc.zip` archive,
- `codecensus_desktop.exe`, the desktop app,
- `codecensus-desktop-setup-<version>-x64.exe`, the installer. It carries the signed app and the signed scanner.

The Visual C++ runtime DLLs in the installer keep Microsoft's own signature. The uninstaller and the Flutter engine DLLs are not signed by this project. macOS and Linux releases are not signed by SignPath. See [Verify before you run](verify-before-you-run.md) for how those are checked.

## How a binary gets signed

1. A maintainer pushes a version tag on a commit that is on `main`. The [release workflow](../.github/workflows/release.yml) builds the binaries on GitHub-hosted runners from the tagged commit, with no cache from an earlier run for the app build. Nothing is signed from a branch, a pull request, a fork or a manual run. The workflow signs only a `push` of a tag, and it stops, instead of releasing unsigned, when that commit is not on `main`.
2. The workflow uploads the unsigned binary as a GitHub Actions artifact and submits it to SignPath with the [SignPath GitHub Action](https://github.com/SignPath/github-action-submit-signing-request). SignPath checks that the artifact came from this repository's workflow run, from the allowed branch and commit.
3. A team member with the approver role approves the signing request in SignPath. Nobody else can release a signed binary.
4. The workflow downloads the signed binary, checks that `Get-AuthenticodeSignature` reports `Valid` with SignPath Foundation as the publisher, and only then puts it into the release archive and the installer. It does not publish a binary that failed that check.

The artifact configuration is [`.signpath/artifact-configuration.xml`](../.signpath/artifact-configuration.xml). It lists the files that may be signed and enforces the metadata that SignPath Foundation requires on every signed file. The product name is `Codecensus`. The product version is the `version` in `Cargo.toml`, the same in all three files, and the workflow passes it with each signing request. Before it submits anything, the workflow reads both values back from each built file (`(Get-Item codecensus.exe).VersionInfo`) and fails when they differ.

## Team roles

| Role | What it may do | Member |
| --- | --- | --- |
| Author (committer) | Change the source without a second review | [`rafazafar`](https://github.com/rafazafar) |
| Reviewer | Review every pull request from anyone who is not a committer before it merges | [`rafazafar`](https://github.com/rafazafar) |
| Approver | Approve each signing request in SignPath, and decide whether a release is signed | [`rafazafar`](https://github.com/rafazafar) |

The repository is owned by the [cis-gk-dev organization](https://github.com/cis-gk-dev). The project has one maintainer today, so one person holds all three roles. The member names above are public GitHub handles. The organization's members and owners are listed on the [organization people page](https://github.com/orgs/cis-gk-dev/people). When someone else joins, this table lists them under their role before they can approve a request.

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

Set the signing policy for the release as follows. These are the settings that the release workflow depends on.

| Policy setting | Value |
| --- | --- |
| Verify origin | On |
| Allowed branch names | `main`, and the tag pattern `v*`. If SignPath records the tag as `refs/tags/v*`, use that form instead. See below. |
| Approval | Required, by `rafazafar` |

SignPath's documentation describes "Allowed branch names" only for branches, and does not say what a tag build records. The workflow does not rely on it: it refuses to sign a tag whose commit is not on `main`, so a tag pattern here does not let an unreviewed commit through. Submit the first tagged request. If SignPath rejects it for its origin, open the request's origin details, copy the branch value it shows into "Allowed branch names" and remove the other pattern.

Inno Setup pads the version strings of the installer it builds with trailing spaces, and SignPath does not say whether its product name and version checks ignore them. The CI check for the installer ignores them. If SignPath rejects the first installer request for its product name or version, the request's details show the value it read.

Each release makes three signing requests, one for the scanner, one for the app and one for the installer. Each waits up to an hour for approval. The workflow passes the Cargo.toml version as the `version` parameter of each request, which the artifact configuration checks against the product version of every file.

The signed archive can never match an unsigned rebuild, so `reproducibility.json` compares the archive from before signing with the independent rebuild (`original_sha256` and `rebuild_sha256`). It also records the hash of the signed archive that users download as `published_sha256`. The unsigned archive is published as a release asset, `codecensus-x86_64-pc-windows-msvc.unsigned.zip`, with its own `.sha256`, so anyone can unpack both archives and see that only the signature of `codecensus.exe` differs. It is for comparing, not for running.

When a release is published with signing on, the release notes carry the attribution line of this page and a link to it.
