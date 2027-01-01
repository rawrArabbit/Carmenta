# Carmenta downstream maintenance

This is the public maintained downstream fork of [Carmenta](https://github.com/szymonwilczek/carmenta).
The original MIT license and copyright notices apply. The fork is not the original author's official package.

## Branches

- `main`: downstream source, including approved changes and automation. Develop and test in local feature branches; only merge approved changes into main.
- `upstream`: last validated original upstream commit; no downstream modifications.
- `published`: source commit corresponding to the last successful COPR build.

The workflow checks upstream main daily at 11:23 UTC, and runs for approved main pushes and manual dispatches. It does not poll or install anything on Watchtower. GitHub Actions scheduling is not a real-time guarantee and may be disabled after 60 days of public-repository inactivity. Enable notifications for failed runs if desired. COPR credentials have their own expiration policy.

A candidate that overlaps a customization or a watch-path is stopped for review, even when Git could merge it. This conservative check cannot identify all semantic duplicate features, especially when upstream implements them differently. For each custom feature, maintain a brief entry below, add relevant watch paths, and add actual regression tests. Do not remove a watch path until the corresponding feature is retired.

The workflow builds the exact source commit in Fedora 45, runs Rust tests and the upstream RPM checks, and validates expected installed paths. The source archive carries the resolved Cargo lockfile; COPR receives it rather than an archive of the latest upstream main. The COPR token is only exposed to the publication step, never the code compilation step. A successful COPR build advances the published branch. Failed jobs open one tracking issue, which closes after successful publication.

RPM releases append a monotonically increasing workflow run/attempt suffix to upstream's integer Release. The package name, command and desktop ID remain unchanged. A future upstream packaging change triggers review if the expected spec structure is no longer valid.

## Customization inventory

- Native menu controls for zoom (50–400%, 10-percentage-point steps with exact numeric entry), remembering window size and the last browsing tab, close after selection, and restoring defaults.
- Persistent preferences in the user's XDG configuration directory, separate from emoji history. Defaults keep upstream zoom and window dimensions, enable remembering size/tab and close after selection. Explicit CLI arguments take precedence for that invocation; the unmodified application launcher uses saved preferences.
- Compact native GTK window drag grip.
- Responsive compact grids: emoji, symbols, kaomoji, GIFs and merged search results reflow according to available width and measured item size. Live zoom resizes text and GIF thumbnails without replacing their models.
- Appearance uses system light/dark and available accent colors. The local background opacity (65% default) and optional compositor blur are saved; 100% preserves the unmodified solid appearance. Native blur requires GTK 4.23.3 or newer on Wayland and compositor support. System high contrast takes precedence.
- Close-after-selection applies consistently to clicks and Enter. Temporary search results never become the remembered tab. The existing search, GIF provider, clipboard/extension integration and application identity remain in place.

The Rust tests cover preference defaults, invalid values, serialization, tab fallback, CLI precedence and thumbnail sizing. Desktop smoke test: open the existing menu, set 149% or 150%, resize and switch to GIFs, dismiss and relaunch without arguments, then quit and relaunch; confirm zoom, window size and tab are restored. Test widening the GIF grid, mouse and Enter selection, and both positions of the close-after-selection toggle.

## First-time setup

Create a public COPR project `frostbeard/carmenta` with only Fedora 45 x86_64 selected. Allow network access for the Cargo dependency downloads. Leave the official Carmenta package installed until the first successful downstream build and local test.

On GitHub, enable Actions and Issues, and create an Actions repository secret named `COPR_CONFIG` containing the complete config from https://copr.fedorainfracloud.org/api/. Do not add credentials to source control, local setup archives, or chat.

After the automation is installed and committed, push main and inspect the first workflow. The CI is not proven end to end until this build succeeds. Keep a verified RPM backup before changing the installed package. The user should disable the upstream COPR only after confirming the downstream RPM works. Fedora upgrades may require enabling the new Fedora chroot and changing the workflow target before migration.

## Local development

Before new work, run `git switch main && git pull --ff-only` in the master copy.
Make a feature branch, make focused changes and tests, then review and test the feature locally. Once approved, merge it into main and push. The workflow builds and publishes it. Never push unapproved test builds into main.

## Recovery

The existing installed RPM is not changed by a failed workflow. View the tracking issue and Actions logs. Resolve conflicts locally with a feature branch, test, and push the approved result. The published branch identifies the last verified release. Keep a local RPM backup for reliable rollback: COPR artifact retention is not indefinite.

