# Windows Artifact Signing

Microsoft Artifact Signing (formerly Trusted Signing) Authenticode-signs the Windows
installer so SmartScreen can treat Orbiter as a known publisher. This is the repository
side of [#212](https://github.com/Anant/tekt.orbiter/issues/212) and
[#161](https://github.com/Anant/tekt.orbiter/issues/161).

The Tauri updater has its own signature check. Artifact Signing does not cover it.
Read [Updater signing](#4-updater-signing-verification-checklist) as a separate list.

No certificate, client secret, or Azure identifier is stored in this repository. Until
the names below exist, the Release workflow builds an unsigned Windows installer and
stays green. Pull-request CI stays unsigned on purpose.

## 1. Confirm Anant qualifies for Artifact Signing

Do this before creating signing resources. Identity validation is the slow step
(Microsoft quotes 1–30 business days) and can only be completed in the Azure portal.

Public Trust certificates, which Windows trusts for a public download, are available to
**organizations** in the United States, Canada, the European Union, the United Kingdom,
Australia, New Zealand, Japan, South Korea, Singapore, Switzerland, Norway, and Israel.
Individual developers qualify only in the United States or Canada.

Confirm all of the following for **Anant Corporation**:

1. A **paid** Azure subscription. Artifact Signing does not support free, trial, or
   sponsored subscriptions.
2. A Microsoft Entra tenant.
3. The legal entity that will appear on the certificate is in a supported country.
   Artifact Signing does not allow a custom CN or O; the subject is the validated
   legal name.
4. Organization identity validation can be completed with:
   - legal business name
   - website on a domain the organization owns
   - a primary email belonging to a person (not a shared mailbox) on that domain
   - a different secondary email on the same domain
   - a business identifier
   - a business address
   - a representative who can complete government-ID verification
5. The person starting validation has the **Artifact Signing Identity Verifier** role.
6. After validation succeeds, a **Public Trust** certificate profile can be created.
   A Public Trust Test profile can prove the pipeline earlier; Windows does not treat
   that test profile as publicly trusted.

Record the outcome on #212: qualified, not qualified, or waiting on validation. This
checkout cannot see Anant's Azure tenant, so qualification is not confirmed here.

### SignPath fallback

Use this only if Anant does not qualify for Artifact Signing, or validation is refused.

- [SignPath Foundation](https://signpath.org/) issues a free certificate to open-source
  projects. Orbiter is source-available under the Business Source License 1.1, which
  [LICENSING.md](../LICENSING.md) says is not OSI open source. The Foundation's free
  certificate requires an OSI-approved license, so Orbiter likely does **not** qualify
  for that free certificate.
- SignPath.io with a certificate Anant already owns is a paid or bring-your-own-cert
  path. It signs an uploaded unsigned artifact after the build. That is a different
  pipeline: the Tauri updater `.sig` would have to be regenerated after SignPath
  returns the signed installer.
- This repository does not wire SignPath. If Artifact Signing is ruled out, open a
  follow-up rather than adding a second signer beside this one.

## 2. Azure resources, OIDC, and GitHub names

#161 asks for a federated identity and no stored client secret. The workflow logs in
with GitHub OIDC (`azure/login`) and `scripts/sign-windows.ps1` uses that Azure CLI
session. Do not create `AZURE_CLIENT_SECRET`.

### Azure

1. Register the resource provider `Microsoft.CodeSigning`.
2. Create an Artifact Signing account in a supported region. The region picks the
   endpoint, for example East US → `https://eus.codesigning.azure.net`. A mismatch
   returns 403.
3. Complete organization Public Trust identity validation in the portal.
4. Create a Public Trust certificate profile.
5. Create an Entra app registration and service principal for this repository.
6. Add a federated credential. Issuer `https://token.actions.githubusercontent.com`,
   audience `api://AzureADTokenExchange`.
   - Tag releases use subject `repo:Anant/tekt.orbiter:ref:refs/tags/<tag>`. Azure
     classic credentials do not accept a tag wildcard, so either add one credential
     per tag or use a flexible federated credential:

     ```
     claims['sub'] matches 'repo:Anant/tekt.orbiter:ref:refs/tags/v*' and claims['repository_id'] eq '1412681736'
     ```

   - The signed-test workflow is `workflow_dispatch`. Add a credential for the branch
     you dispatch from, typically
     `repo:Anant/tekt.orbiter:ref:refs/heads/dev`, or a flexible expression for that
     branch. `repository_id` for this repository is `1412681736`; owner id is
     `5720196`. If GitHub is presenting the immutable subject form, read the prefix
     with
     `gh api repos/Anant/tekt.orbiter/actions/oidc/customization/sub --jq .sub_claim_prefix`
     and use that prefix.
7. Assign the service principal **Artifact Signing Certificate Profile Signer** on
   the Artifact Signing account.

### GitHub repository names

Set these only after the Azure resources exist. Empty values keep the unsigned path.

| Name | Where | What it is |
| --- | --- | --- |
| `AZURE_CLIENT_ID` | Secret | Application (client) ID of the Entra app |
| `AZURE_TENANT_ID` | Secret | Directory (tenant) ID |
| `AZURE_SUBSCRIPTION_ID` | Secret | Subscription that holds the signing account |
| `AZURE_ARTIFACT_SIGNING_ENDPOINT` | Variable, or secret | Region endpoint, including `https://` |
| `AZURE_ARTIFACT_SIGNING_ACCOUNT` | Variable, or secret | Artifact Signing account name |
| `AZURE_ARTIFACT_SIGNING_CERTIFICATE_PROFILE` | Variable, or secret | Public Trust profile name |

`TAURI_SIGNING_PRIVATE_KEY` and `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` stay as they are.
They sign updater artifacts. They are not Artifact Signing credentials.

The Release workflow reads those six names. None set: unsigned, job continues. Some
set: the job fails and lists the missing names. All set: login, sign during
`tauri build`, then verify Authenticode.

## 3. Run and verify a signed test installer from CI

Do this after section 2, before telling anyone the Windows download is signed.

1. Open **Actions → Windows signed installer → Run workflow** on `dev` (or the branch
   the federated credential trusts).
2. The job must finish green. A missing name fails in **Configure Windows Artifact
   Signing** or **Require a complete Artifact Signing configuration**.
3. Download the `windows-signed-installer` artifact. It contains the NSIS `.exe`, the
   MSI, and the updater `.sig` files.
4. On Windows, check Authenticode on the NSIS and MSI installers. Do not use
   `target/release/orbit.exe` for this check: Tauri restores that file unsigned
   after bundling.

   ```powershell
   Get-AuthenticodeSignature .\Orbiter_*_x64-setup.exe | Format-List Status, StatusMessage, SignerCertificate
   Get-AuthenticodeSignature .\Orbiter_*_x64_en-US.msi | Format-List Status, StatusMessage, SignerCertificate
   ```

   `Status` must be `Valid`. The signer subject must be the validated Anant
   Corporation identity, not a placeholder.
5. Confirm a `.sig` file sits beside the NSIS installer. That file is the updater
   signature, not Authenticode.
6. Optional: install the test `.exe` on a Windows 10 or 11 machine that has not seen
   Orbiter. Write down whether SmartScreen still appears. A new certificate can still
   warn until reputation builds; a missing or invalid signature is a different
   failure.

A version tag runs the same signing path inside **Release**. That job also uploads
the installer. Do not treat a green unsigned tag as a signed test.

The first downloads of a newly signed release can still show SmartScreen until
reputation accumulates. Signing is what lets that reputation carry from one release
to the next.

## 4. Updater signing verification checklist

Artifact Signing Authenticode-signs `.exe` and `.msi` files. The in-app updater
ignores Authenticode. It downloads `latest.json` from the standing `updater` release
and checks a minisign signature against the public key in
`src-tauri/tauri.conf.json` (`plugins.updater.pubkey`). `requireSignedVersion` is on.

Keep this list separate from the Authenticode check above.

1. `TAURI_SIGNING_PRIVATE_KEY` is present on the Release job. CI already fails if it
   is missing, because an unsigned updater artifact is a broken update, not a
   quieter one.
2. After a tag build, the Windows NSIS installer has a neighbouring `.sig` file.
   `scripts/verify-windows-authenticode.ps1` fails if that file is missing.
3. The **Update manifest** job runs `scripts/verify-update-signatures.mjs` on
   `latest.json` and publishes only if every platform verifies against the app
   public key. A green Release with a failed manifest job is not an update.
4. From a checkout of the tag, with `minisign` on PATH:

   ```bash
   curl -fsSL -o latest.json https://github.com/Anant/tekt.orbiter/releases/download/updater/latest.json
   node scripts/verify-update-signatures.mjs latest.json
   ```

   Each platform should print that it verified against the app public key for that
   version. A signature that does not verify, a signed version that does not match,
   or a missing asset is a stop.
5. Confirm `windows-x86_64` in `latest.json` points at the NSIS installer that was
   Authenticode-signed, and that the minisign signature still verifies **after**
   signing. That is why signing is a Tauri `signCommand` during bundling: a
   post-build Authenticode pass would change the bytes the `.sig` already covered.
6. On Windows, install N-1, then run [the upgrade smoke test](verify/upgrade-smoke.md).
   A message about a signature, a key, a signed version, or "tampered" means the
   updater check failed. Do not turn verification off.

`createUpdaterArtifacts` stays true. Changing the updater key is a different
decision from turning Artifact Signing on.

## What this repository does today

| Path | Artifact Signing names absent | All six names present |
| --- | --- | --- |
| Pull-request CI | Unsigned installers, job green | Still unsigned; CI does not sign |
| Release tag | Unsigned Windows installer, job green | Signs during bundling, then checks Authenticode |
| Windows signed installer dispatch | Job fails and names the gap | Signed artifact, Authenticode checked |

Signing identity, once Azure validation finishes, is the Public Trust certificate
subject Microsoft issues for Anant Corporation. Write that subject on #212 after the
first signed test installer verifies. Do not invent it here.
