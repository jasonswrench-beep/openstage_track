# Making a release

Every published Windows release of Track is signed by its publisher, Jason Wrench, and timestamped. It is built on the
owner's computer, with the release file that every OpenStage app has there. That file and the signing account's details
are not kept in this repository.

## The installer

`npm run tauri build` makes `src-tauri/target/release/bundle/nsis/OpenStage Track_<version>_x64-setup.exe`. Made that way,
it is not signed and is only for trying.

It installs for one person, without asking for an administrator. It holds the app, the command-line runner beside it,
the licences, and Microsoft's small setup for WebView2, which runs only on a computer that has no WebView2.

The picture on its first and last pages is `src-tauri/icons/setup-side.bmp`, 164 by 314 pixels in 24-bit colour. It is
drawn from `branding/setup-side-picture.svg`; after a change there, save it as that file again.

## Steps

1. Test the app, and merge what goes into the release.
2. Set the version in `src-tauri/tauri.conf.json`, `src-tauri/Cargo.toml` and `package.json`. Then run
   `npm install --package-lock-only`, and `cargo update --workspace` in `src-tauri`, so that both lock
   files follow. `npm test` checks that all of them agree.
3. Commit, and put an annotated tag on that commit: `git tag -a v<version> -m "OpenStage Track <version>"`. The tag
   comes before the build, and a tag that was pushed never moves.
4. The owner runs the release file. It takes the newest tag, checks it out by itself, builds, and has the app, the
   runner, the installer's own parts, the uninstaller and the setup signed. It keeps nothing if a signature is missing or a
   program names a folder of the computer it was built on. It publishes nothing.
5. Install the signed setup and open a course with it. Then attach the setup and its `.sha256.txt` to a draft release on
   that tag. The owner publishes it.
