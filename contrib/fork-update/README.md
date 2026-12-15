# Keeping a personal fork up to date

These scripts keep a fork of Spotifast (with your own changes) current with
the official repository, and rebuild and reinstall it, on Windows.

- `update-fork.ps1` fetches `upstream` (crmne/spotifast), merges its `main`
  into your branch, builds `target\release\spotifast.exe` and copies it to
  `%LOCALAPPDATA%\Programs\Spotifast`. It never pushes, never rebases, and
  skips the run if the checkout has uncommitted changes or is on another
  branch. A conflicting merge is aborted and a failed build is undone, so
  your installed copy only ever changes to something that built.
- `install-task.ps1` registers the per-user scheduled task
  "Spotifast fork update" that runs it daily at 03:00 and 10 minutes after
  you sign in. `-Remove` unregisters it.

The log is `%LOCALAPPDATA%\spotifast-fork-update\update.log`.

## Why the official updater leaves this copy alone

Spotifast's own updater only replaces a Windows copy that has the
`spotifast-installer.txt` (or `spotifast-portable.txt`) marker beside it.
The script removes that marker, so official releases still show up as a
notice but never overwrite your build. You get them through the merge
instead.

## Requirements

- Rust (`cargo` in `%USERPROFILE%\.cargo\bin`), Git, CMake and the Visual
  Studio C++ build tools.
- MilkDrop needs vcpkg's static GLEW:

  ```powershell
  git clone https://github.com/microsoft/vcpkg C:\vcpkg
  C:\vcpkg\bootstrap-vcpkg.bat -disableMetrics
  C:\vcpkg\vcpkg install glew:x64-windows-static
  [Environment]::SetEnvironmentVariable("VCPKG_INSTALLATION_ROOT", "C:\vcpkg", "User")
  ```

- MilkDrop's bindings also need `libclang.dll`. Install LLVM, or, without
  administrator rights, take it from PyPI's `libclang` wheel:

  ```powershell
  python -m pip install libclang --target C:\tools\libclang
  [Environment]::SetEnvironmentVariable("LIBCLANG_PATH", "C:\tools\libclang\clang\native", "User")
  ```

## When a merge conflicts

You get a notification and nothing changes. Resolve it by hand:

```powershell
git fetch upstream
git merge upstream/main     # fix the conflicts, then git commit
powershell -ExecutionPolicy Bypass -File contrib\fork-update\update-fork.ps1 -Force
```

Settings and sign-in live in `%APPDATA%\spotifast`, outside the install
folder, so rebuilding or reinstalling never touches them.
