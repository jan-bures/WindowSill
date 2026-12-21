# WindowSill project rules

After every application change, unless the user explicitly requests otherwise,

1. Run `./Build.ps1` to build and test the release with the pinned Rust toolchain.
2. Replace the installed `dist/WindowSill.exe` with `target/release/window-sill.exe`.
   Keep a rollback copy, stop only this installation, and let its restore guard exit.
3. Restart the installed app immediately. Verify the executable hash and confirm
   that the app and its new restore guard are running.
4. Commit the task's changes and push to `origin/main`. Preserve unrelated work,
   avoid force pushes, and verify the remote commit.

Report any failed checks or incomplete deployment or push explicitly.
