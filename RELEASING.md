# npm releases

The [npm packages workflow](.github/workflows/npm-publish.yml) builds and tests
the following public packages.

| Package | Target |
| --- | --- |
| `silkr` | JavaScript API, declarations, and native loader |
| `@silkr/silkr-win32-x64-msvc` | Windows x64 MSVC |
| `@silkr/silkr-linux-x64-gnu` | Linux x64 glibc |
| `@silkr/silkr-linux-x64-musl` | Linux x64 musl |
| `@silkr/silkr-darwin-x64` | macOS x64 |
| `@silkr/silkr-darwin-arm64` | macOS arm64 |

Keep the root npm manifest, npm lockfile, and Cargo workspace at the same
version. Packaging generates the five exact-version optional dependencies and
retains the repository URL `https://github.com/Oppenheymu/Silkr.git` on all six
packages. The smoke jobs each install only `silkr` from a temporary registry
serving the six packed archives. npm selects the platform package, and the
installed codec runs the Node test suite.

## First release

The maintainer needs an npm account with two-factor authentication and publish
access to the `@silkr` scope. If the scope is available, create the `silkr`
organization under **Add an Organization** and select **Unlimited public
packages**. See [npm organization setup](https://docs.npmjs.com/creating-an-organization/).

1. Download and extract `npm-tarballs` from a successful workflow run at the
   release commit. Confirm that the full install matrix passed.
2. After release approval, sign in with `npm login` and use Node.js 22.14.0
   or later and npm 11.15.0 or later to stage the six archives. Run
   `npm stage publish ./<archive>.tgz --registry https://registry.npmjs.org/ --access public`
   for each archive.
   Staging a new name creates a publicly visible `0.0.0-stage` placeholder.
3. In the npm account's **Staged Packages** tab, approve the five native
   packages with 2FA. Once they are installable, approve `silkr`. See
   [npm staged publishing](https://docs.npmjs.com/staged-publishing/).

## Subsequent releases with Trusted Publishing

On npmjs.com, open **Settings → Trusted Publisher** for each of the six
packages and choose **GitHub Actions**. Create the connection when the next
release is ready. Its first successful OIDC publish must occur within two days
of creating the connection. Use these values.

| Field | Value |
| --- | --- |
| Organization or user | `Oppenheymu` |
| Repository | `Silkr` |
| Workflow filename | `npm-publish.yml` |
| Environment name | `npm` |
| Allowed actions | Enable direct `npm publish`. Leave `npm dist-tag` disabled. |

Create the `npm` environment in GitHub repository settings and limit its
deployment branches to `main`. On `main`, use **Run workflow**, enable
**Publish these tarballs to npm with Trusted Publishing**, and enter the
exact package version. The publish job uses OIDC and uploads the verified
native tarballs before publishing the main package. If only part of the release
succeeds, rerun the failed job with the same artifacts. Already published
versions are skipped only when the registry integrity matches the archive.
See [npm Trusted Publishing](https://docs.npmjs.com/trusted-publishers/).
