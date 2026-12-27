# Signing setup: Apple and Windows enrolments

A checklist for the owner. Written 2026-12-21; Parts 3 to 5 were rewritten 2026-12-27, when
the release workflow learned to use what this page produces. Both enrolments are for the legal
entity **Axis Intelligence Pty Ltd**, not "Axis Analytica": Apple and Microsoft show
the legal name to users and do not accept trading names.

**How far to trust this page.** The research behind it could not open Apple's or
Microsoft's own pages, so prices, eligibility and menu names come from search extracts
and general knowledge of these flows. Steps marked **(check)** should be confirmed on
the vendor's page before you pay or rely on them. Screens and menu names change; follow
the vendor's wording where it differs.

**Never paste a certificate, private key or password into a chat with an agent.** The
last section says where each secret goes.

## Before you start

Have these to hand:

- [ ] The company's legal name exactly as registered: AXIS INTELLIGENCE PTY LTD
- [ ] ABN and ACN
- [ ] The registered business address and a phone number where you can be reached
- [ ] An email address at a domain the company owns (not Gmail). Apple and Microsoft
      both prefer or require this for organisation checks **(check)**
- [ ] A public website for the company that shows the legal name. Apple asks for one
      for organisation enrolment **(check)**
- [ ] Photo ID, in case either identity check asks for it

Decide now: which email address will own both accounts. Use one you will keep, ideally
a role address such as `dev@` on the company domain, with two-factor authentication.

## Part 1: Apple (Mac signing and notarisation)

**Cost:** US$99 a year. **Time:** allow up to about four weeks end to end; often
faster.

### 1.1 Get a D-U-N-S number

Apple needs a D-U-N-S number for a company. It is free.

- [ ] Search for the company in Apple's D-U-N-S lookup tool (on the Apple Developer
      site, under enrolment help). The company was registered in February 2026, so it
      may not have one yet.
- [ ] If none is found, request one through that same Apple tool. It sends the request
      to Dun & Bradstreet at no cost.
- [ ] Wait. Reported time is up to 5 business days for the number, then up to 2 more
      before Apple can see it.
- [ ] Keep the confirmation email. The legal name and address on the D-U-N-S record
      must match what you enter at Apple exactly.

### 1.2 Create the Apple Account

- [ ] Create (or pick) an Apple Account on the company email address.
- [ ] Turn on two-factor authentication. Enrolment requires it.

### 1.3 Enrol in the Apple Developer Program as an organisation

- [ ] Start enrolment at developer.apple.com (or in the Apple Developer app on a Mac or
      iPhone, which can be quicker for identity checks).
- [ ] Choose **Company / Organisation**, not Individual. Individual is faster but shows
      your personal name on the app.
- [ ] Enter the legal entity name, the D-U-N-S number, the address, phone and website.
- [ ] Confirm you have the authority to bind the company to legal agreements (as a
      director you do).
- [ ] Apple may phone or email to verify. Answer it; enrolment stalls until you do.
- [ ] Pay the fee once Apple approves the organisation.
- [ ] Note the **Team ID** (10 characters, on the Membership page). CI needs it.

### 1.4 Create the Developer ID certificate

This is the certificate for apps distributed outside the Mac App Store. Only the
Account Holder can create it.

- [ ] On your Mac, open Keychain Access and use Certificate Assistant to *Request a
      Certificate from a Certificate Authority*. Save the request file to disk.
- [ ] In the developer account, go to Certificates and create a new **Developer ID
      Application** certificate, uploading that request file.
- [ ] Download the certificate and double-click it to add it to your keychain.
- [ ] In Keychain Access, find it under My Certificates, expand it so the private key
      shows, select both, and export as a `.p12` file with a strong password.
- [ ] Store the `.p12` and its password in your password manager. If you lose the
      private key you have to revoke and reissue.

### 1.5 Create an App Store Connect API key (for notarisation in CI)

Preferred over using your Apple Account password in CI.

- [ ] In App Store Connect, go to Users and Access, then Integrations, then App Store
      Connect API **(check the menu path)**.
- [ ] Create a team key with the Developer role.
- [ ] Download the `.p8` file. **It can be downloaded only once.**
- [ ] Note the **Key ID** and the **Issuer ID** shown on that page.

### 1.6 What you will have at the end

| Item | Where it goes |
|---|---|
| `.p12` certificate, base64-encoded | GitHub secret `APPLE_CERTIFICATE` |
| `.p12` password | GitHub secret `APPLE_CERTIFICATE_PASSWORD` |
| Signing identity, e.g. `Developer ID Application: Axis Intelligence Pty Ltd (TEAMID)` | GitHub secret `APPLE_SIGNING_IDENTITY` |
| Issuer ID | GitHub secret `APPLE_API_ISSUER` |
| Key ID | GitHub secret `APPLE_API_KEY` |
| `.p8` file contents, the whole text | GitHub secret `APPLE_API_KEY_P8` |

To base64-encode the certificate on a Mac:

```bash
base64 -i DeveloperID.p12 | pbcopy
```

## Part 2: Windows (code signing)

Three routes. Try A first; B and C are the fallbacks.

### Route A: Azure Artifact Signing (formerly Trusted Signing)

**Cost:** about US$10 a month **(check)**. **Time:** identity validation is reported
as 1 to 30 business days.

**The risk to settle first.** The company is under a year old. One source reported
that organisation validation wants three years of verifiable history; that was not
confirmed. Read the current eligibility section of Microsoft's Artifact Signing
quickstart before creating anything. If new companies are excluded, skip to Route B.

- [ ] Read the eligibility rules: organisations in Australia, and any minimum company
      age **(check)**.
- [ ] Create or sign in to an Azure account owned by the company, and create a
      subscription (pay-as-you-go is enough).
- [ ] In the Azure portal, register the resource provider `Microsoft.CodeSigning` on
      that subscription.
- [ ] Create an **Artifact Signing account** (a resource). Pick a region and the Basic
      tier. Note the account name and its endpoint URL.
- [ ] Give yourself the **identity verifier** role on that account, or the next step
      is greyed out **(check the exact role name)**.
- [ ] Start **identity validation**: type Organisation, Public Trust. Enter the legal
      name, ABN, address and website, and a contact on the company email domain.
- [ ] Answer any follow-up email and upload documents if asked. Wait for the status to
      become Completed.
- [ ] Create a **certificate profile**: type Public Trust, linked to the validated
      identity. Note the profile name.
- [ ] Create an **app registration** (a service principal) in Microsoft Entra ID for
      CI, with a client secret. Note the tenant ID, client ID and the secret value.
- [ ] Give that app registration the **certificate profile signer** role on the
      signing account. Microsoft calls it **Artifact Signing Certificate Profile Signer**.

What you will have:

| Item | Where it goes |
|---|---|
| Tenant ID | GitHub secret `AZURE_TENANT_ID` |
| Client ID | GitHub secret `AZURE_CLIENT_ID` |
| Client secret | GitHub secret `AZURE_CLIENT_SECRET` |
| Endpoint URL, e.g. `https://eus.codesigning.azure.net` (it must be the account's region) | GitHub variable `AZURE_SIGNING_ENDPOINT` |
| Signing account name | GitHub variable `AZURE_SIGNING_ACCOUNT` |
| Certificate profile name | GitHub variable `AZURE_SIGNING_PROFILE` |

### Route B: an OV code-signing certificate

Use this if Route A will not validate the company.

- **Cost:** roughly US$220 to 400 a year **(check)**.
- The private key must live on a hardware token or a cloud key service, so signing
  from GitHub's machines needs the vendor's cloud signing option. Confirm a vendor
  supports that before buying.
- Validation again checks the legal entity. New companies usually pass with ABN and
  ASIC records, but ask the vendor first.
- An EV certificate is not worth the extra: it no longer gives an instant pass with
  Windows SmartScreen.

### Route C: free options

- **SignPath Foundation.** Free signing for open-source projects. Needs an OSI licence
  (charted's Apache-2.0 qualifies), a fully automated build from the public repo, and
  a published code-signing policy. The publisher shown to users is "SignPath
  Foundation", not Axis Intelligence. Whether it asks for an established project is
  unconfirmed.
- **Microsoft Store.** Company registration is reported as free since May 2026.
  Microsoft signs Store packages for you. It needs a different package format than
  charted builds today, so it is more work on the build side.

### Whatever the route

Windows SmartScreen builds trust with downloads. Expect some "unrecognised app"
warnings in the first weeks even with a valid signature.

## Part 3: The updater key (no enrolment, do it any time)

Separate from both of the above. charted checks each update it downloads against a key you
make yourself. Until this is done there are no updates in the app: it never asks GitHub, and
shows nothing about updates. **Do it before the first release you want people to be able to
update from**: a copy without the public key can only be replaced by hand.

- [ ] On your own Mac, in a terminal (not one an agent is using), in the charted folder:

      ```bash
      pnpm -C ui install
      mkdir -p ~/charted-keys && chmod 700 ~/charted-keys
      ui/node_modules/.bin/tauri signer generate -w ~/charted-keys/updater.key
      ```

      It asks for a password, twice. Make a strong one in your password manager first. It
      writes `updater.key` (private) and `updater.key.pub` (public).
- [ ] Store the text of `updater.key` and its password in your password manager **and** a
      second safe place. If either is lost, every installed copy stops being able to update,
      and people have to install the next version by hand.
- [ ] Put the public key in the app: copy the one line of `updater.key.pub` between the
      quotes of `"pubkey": ""` in `src-tauri/tauri.conf.json`, and commit that. It is public;
      an agent can do this for you if you give it that line. **Never** the other file.
- [ ] Add the two secrets, as Part 4 says: `TAURI_SIGNING_PRIVATE_KEY` (the whole text of
      `updater.key`) and `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`.
- [ ] Delete `~/charted-keys` once both places have it.

The release stops with an explanation if the app has a public key and the secret is missing,
or the other way round, and if the two aren't halves of one key.

## Part 4: Where the secrets go

They go in a GitHub **environment**, not among the repository's own secrets. The release
workflow asks for that environment only on a version tag, or by hand with *Sign*, so no code
in a pull request can read them.

- [ ] On GitHub, open the charted repository, then *Settings*, *Environments*, *New
      environment*, and name it exactly `release`.
- [ ] Under *Deployment branches and tags* choose *Selected branches and tags*, and add two
      rules: the branch `main`, and the tag `v*`.
- [ ] Optional: under *Required reviewers* add yourself. Each release then waits for your
      click before it can use the secrets (it asks once for each group of jobs).
- [ ] Under *Environment secrets* add each secret from the tables above, and the two of
      Part 3. Paste the value there and nowhere else.
- [ ] Under *Environment variables* add the three `AZURE_SIGNING_…` values.
- [ ] Also worth doing: under *Settings*, *Rules*, a tag rule for `v*` so that only you can
      create one.

Each set works without the others. A set that is only partly there stops the release and
names what is missing.

| Set | Names | Without it |
|---|---|---|
| Apple | `APPLE_CERTIFICATE`, `APPLE_CERTIFICATE_PASSWORD`, `APPLE_SIGNING_IDENTITY`, `APPLE_API_ISSUER`, `APPLE_API_KEY`, `APPLE_API_KEY_P8` | The Mac app is signed ad hoc, and macOS warns about it |
| Azure | `AZURE_TENANT_ID`, `AZURE_CLIENT_ID`, `AZURE_CLIENT_SECRET`; variables `AZURE_SIGNING_ENDPOINT`, `AZURE_SIGNING_ACCOUNT`, `AZURE_SIGNING_PROFILE` | The Windows installers are unsigned |
| Updater | `TAURI_SIGNING_PRIVATE_KEY`, `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` | The app has no updates |

## Part 5: A release

1. **Rehearse.** On GitHub: *Actions*, *Release*, *Run workflow*, branch `main`, tick *Sign*.
   It builds and signs everything and releases nothing. The first notarisation of a new Apple
   account can take hours; later ones take minutes. Try the installers from the run's page.
2. **Set the version** in `Cargo.toml` and `ui/package.json`, and move the changelog's
   *Unreleased* section under it.
3. **Tag it** `v` and the version, and push the tag. The workflow checks that the three agree.
4. **Look at the draft** on the *Releases* page, write its text, and publish it. Until then
   nobody sees it. From then on `latest.json` in it is what every installed copy reads, so a
   version published by mistake is offered to everybody: replace it with a higher one.
   Leave *Set as the latest release* ticked, and don't publish something else (a sample, a
   beta) as the latest: a release without `latest.json` stops updates until the next one.
5. **The package managers**, by hand, from the run's artifact `package-manifests`, which has
   the version, addresses and checksums filled in:
   - Homebrew: a tap is a repository named `homebrew-tap`, with `homebrew/charted.rb` as
     `Casks/charted.rb`. People then run `brew install --cask axis-analytica/tap/charted`.
   - winget: check the folder on Windows with `winget validate <folder>`, then offer it to
     microsoft/winget-pkgs as `manifests/a/AxisAnalytica/charted/<version>`.
   - AUR: the version and the two checksums (from `SHA256SUMS`) in `pkgbuild/PKGBUILD-bin`,
     then `bin/aur-publish`.

To fill in the same files from a published release on any computer: download its files to a
folder and run `node packaging/release.mjs files <folder> <version> none` (`none`: it leaves
`latest.json` alone, whose signatures it would need).

**For agents: the updater's test files** in `src-tauri/fixtures/updates` were signed with a
key made in a temporary folder and deleted. To change them, make another such key
(`tauri signer generate`), sign with `tauri signer sign --app-version 99.0.0`, and replace the
`.pub` with them. Never commit the private half, and never use the real key for this.

## Order to do it in

1. Today: request the D-U-N-S number (1.1), read the Artifact Signing eligibility rules
   (Route A, first step), and make the updater key (Part 3). All are free, and the first two
   start the clocks.
2. Once the D-U-N-S number arrives: Apple enrolment (1.2 to 1.3).
3. In parallel: Route A identity validation, or Route B if A is closed to the company.
4. Once approved: certificates and keys (1.4, 1.5, the rest of Route A).
5. Add the secrets (Part 4), rehearse, and release (Part 5).
