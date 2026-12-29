# Making a release

An installed Melofy looks once a day at the newest release on GitHub. It accepts an update only if the update carries the signature of Melofy's own key.

## The key

- It lies **outside** this repository, in `D:\Projects\Melofy-Keys\melofy-update-key.pem`. Keep a copy in a second place, for example on a USB stick.
- Whoever has it can make updates for every installed Melofy. Show it to nobody and never upload it.
- If it is lost, installed copies accept no more updates, and everybody has to install a new Melofy by hand.
- Its public half is `crates/melofy-update/src/key.pub`.

## Steps

1. Raise `version` in `Cargo.toml` and let the tests run.
2. Build. The sentence appears in the settings under "Updates":

   ```powershell
   node tools/release.js --notes "What is new, in one sentence."
   ```

3. On GitHub, make a release with the tag `v` and the version. Add **both** files from `dist/release`: `melofy-setup-….exe` and `update.json`. It must not be a draft or a pre-release.

Without `update.json` nobody is told about the new version. An older version is never installed over a newer one by an update.

## What the installer does

- It installs for one user into `%LOCALAPPDATA%\Programs\Melofy` and asks for no administrator.
- It makes a shortcut in the Start menu, and one on the desktop if the user wants it, and an entry under "Installed apps".
- A running Melofy is asked to end first. If a file cannot be exchanged, all files stay as they were.
- Removing Melofy leaves the library, the settings and the sign-ins, unless the user ticks the box. Music files are never touched.

| Switch | |
|---|---|
| `--quiet` | asks and shows nothing |
| `--folder FOLDER` | another folder for the program |
| `--data FOLDER` | another folder for the library, for tests |
| `--forget` | with `uninstall.exe --quiet`: also deletes the library |
| `--update` | used by Melofy itself: opens Melofy afterwards |

## Not signed for Windows

The programs carry no certificate that Windows knows. Someone who loads the installer with a browser may therefore see "Windows protected your PC" and has to choose "More info" and "Run anyway". Such a certificate costs money every year. The updates have their own signature and do not depend on it.
