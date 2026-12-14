# 07: Title shows the launch folder's name when no `.logviewer/` is found

Status: resolved (in main; unit tests pass, not checked in the app)

**Problem:** `title::project_name` (`title.rs:10`) names the Project after the folder holding
`.logviewer/` above the first file, else after `std::env::current_dir()`. The working directory only
means something when the app is started from a terminal:

- **Windows:** started from the Start menu, a shortcut or Explorer, the working folder is the shortcut's
  "Start in" or the exe's folder, sometimes `C:\Windows\System32` — the title then reads `System32`
  or the install folder's name.
- **macOS:** started as an `.app` from Finder/Dock the cwd is `/`, whose `file_name()` is `None`, so the
  title reads `Project` (fine, by luck).
- **Linux:** from a `.desktop` launcher the cwd is usually `$HOME` → the user's login name as Project.

Also the doc comment says "on this Mac".

**What to do:** Decide what the title shows with no `.logviewer/`: e.g. the first file's parent folder,
or the plain `Project` placeholder, and drop the cwd fallback (or keep it only when the cwd holds
`.logviewer/`). Keep `project_name` testable (cwd as a parameter) and add a test for each case.

- [ ] Launched outside a terminal on Windows, the title never shows `System32` / the install folder
- [ ] Started from a terminal inside a Project, unchanged
- [ ] Doc comment no longer says "Mac"

## Comments

2026-12-14, user decision: with no `.logviewer/` (above the first file, or above the cwd when there is no file) the title shows the app's name (`APP_NAME` in lib.rs, also the window title), not a folder name or "Project".
