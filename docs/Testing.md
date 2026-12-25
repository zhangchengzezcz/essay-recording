# Testing essay recording

[English README](../README.md) · [简体中文](README.zh-CN.md)

Use a temporary project and sample documents. Keep personal work outside the test workspace. A Release build can be tested without reading a real desktop.

## Local checks

Run the shared tests on both platforms from the repository root.

```sh
cargo test --manifest-path Shared/Cargo.toml --release --locked
cargo clippy --manifest-path Shared/Cargo.toml --release --locked --all-targets -- -D warnings
```

On Mac, run `build/Scripts/Test.command` and then `build/Build.command` in sequence. Both invocations build the same Rust static library. The test script compiles four deployment targets and runs the tests on the current OS. Packaging requires Finder and permission to control it. The packaging script verifies the disk image, volume-relative background, icon positions, Applications link, guide and app signature. Mount the finished DMG on a second Mac when checking cross-machine Finder behavior.

On Windows, open an x64 Native Tools prompt and run `Windows\Build.cmd`. In the `Windows` directory, run `cargo clippy --locked --release --all-targets -- -D warnings` to check the Windows application. The Windows test target uses a separate temporary data directory. MP4 tests require a working system encoder or a compatible FFmpeg installation.

## Mac → Windows → Mac

Use an empty folder accessible from both machines, or transfer only the files listed below. The normal test suites skip the interactive exchange step.

1. On Mac, after the local tests, run the following from the repository root. Keep the printed folder path.

   ```sh
   export ESSAY_EXCHANGE="$(mktemp -d "$PWD/build/.cache/exchange.XXXXXXXX")"
   echo "$ESSAY_EXCHANGE"
   build/.cache/Tests/RecordingExportTests
   ```

2. Make `from-mac.zip` and `original.sha256` available in the same folder on Windows. From the repository root in an x64 Native Tools prompt, use the actual path in place of the example.

   ```bat
   set "ESSAY_EXCHANGE=C:\Temp\essay-exchange"
   cd Windows
   cargo test --locked --release platform_exchange -- --ignored --nocapture
   ```

   This test opens its own sample window. It imports the archive, checks the custom interval, shared frames and session, exports a storyboard, saves an additional disclosure, and exports `from-windows.zip`. It captures only the sample window and its own profile and privacy dialogs. It renders light and dark variants without changing system settings. Check the paired images in the exchange folder, including the red and green text in the version comparison.

3. Place `from-windows.zip` beside the original Mac fixture. In the same Mac shell, run `build/.cache/Tests/RecordingExportTests` again. Look for `Windows return archive verified on Mac`. It checks the original HEIC digest, file version and session link, Windows disclosure and absence of a live folder binding.

Use a fresh folder for each round trip. Existing output files are protected against accidental replacement.

## Appearance checks

- The Mac navigation test checks dynamic system semantic backgrounds with lighter content surfaces, contrast ratios, neutral panels and the native navigation control. With a project open, switch the system appearance and check all four sections, including the inspector, without restarting.
- Windows tests check the contrast of foreground text on the supported light and dark surfaces. They switch the test dialog between appearances and check that changing the theme preserves the text and its selection. The interactive test also checks the two dialogs in each appearance.
- Check high contrast separately on each system. On Mac, check Reduce Transparency with and without Increase Contrast. Verify that the source image and PDF page colors are unchanged.

## Manual checks before distribution

- Verify both package hashes after downloading the release. Open the Mac copy in a temporary profile and the Windows executable with separate test data. Review welcome, skip, profile settings and reopening.
- Test a linked directory offline, then replace it with a different folder at the same path. Previous versions should remain available and the app should request confirmation before trusting the new folder.
- Test a disappearing capture window, an unplugged display, sleep, screen lock, permission revocation, a mask and an excluded app. Inspect saved frames and verify that the capture target never silently expands.
- Review both appearance modes, reduced transparency, high contrast, keyboard navigation and multiple display scales. Check DOCX and PDF samples saved by the actual editors in use.
- Try an existing filename, a full disk and a damaged archive. Verify preserved originals and the recorded gap. Inspect PDF pages separately from the full ZIP.

## Signed releases

Build the Mac DMG and Windows x64 installer from the same revision. Increase the Mac build number on every release. Keep the installed application name, bundle identifier and signing team stable. The public update key must match the Sparkle signing account in Keychain. Never store its private key in the repository.

After packaging, run `build/Tests/UpdateIntegration.command` on the signing Mac. It uses isolated test apps and a loopback server to exercise Sparkle, including rejected feeds, cancellation, busy work and an actual replacement and relaunch. On Windows, the optional `signed_installer` test takes a signed manifest and the corresponding installer from `ESSAY_UPDATE_FIXTURE`.

Run `python3 -B build/Scripts/Release.py --en "Short English notes" --zh "简短中文说明"` to stage both installers, appcast.xml, windows-update.json and SHA256SUMS under `build/Archive/<version>`. Upload all five to the same GitHub release before marking it latest. The script does not publish. Compare the public downloads with the staged bytes, then run `build/Tests/UpdateIntegration.command live` on Mac and `cargo test --manifest-path Windows/Cargo.toml --release --locked live_feed -- --ignored` on Windows.
