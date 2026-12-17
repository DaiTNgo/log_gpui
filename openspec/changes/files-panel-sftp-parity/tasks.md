## 1. Remote layer: shared session and new data

- [x] 1.1 Keep one SFTP session in `RemoteSession` (log_core `remote/session.rs`), give each request a timeout, and on a channel error drop the session, open a new one and retry exactly once; close it on disconnect (done in `SshRemote`, not `RemoteSession`: see design.md, Implementation notes)
- [x] 1.2 Move `list`, `mkdir`, `rename`, `delete`, `stat_many` in `device/ssh.rs` onto the shared session
- [x] 1.3 Add `perm`, `owner`, `group`, `link_target` to `FileEntry` (all `Option`, with `Default`); have `browse::list_dir` fill them in (`read_link` only for symlinks; use the name when the server sends one, otherwise the uid/gid)
- [x] 1.4 Add to the `Remote` trait: `chmod(path, mode)`, `create_file(path)` (refuses a name that exists), `exists(path)`, `walk(dir) -> Vec<(rel, FileEntry)>` (does not go into symlinks to folders); default impls return "not supported"; implement them in `ssh.rs`
- [x] 1.5 Implement the new methods in `device/fake.rs` (in-memory tree with perm/owner/symlink) so the tests have something to run against
- [x] 1.6 Drop `#[cfg(test)]` from `sort_entries` and `filter_entries` in `browse.rs` and export them for the UI (done instead as helpers on `FileEntry` in `devices/files_view.rs`)

## 2. Browsing: sort, filter, Home, columns, symlinks

- [x] 2.1 Clickable Name/Size/Modified header with a direction arrow; folders first; save `files_sort` in `prefs.rs`
- [x] 2.2 Filter field (magnifier icon, ⌘F while the list has focus; Esc clears; cleared on folder change); "No names contain …" when nothing matches
- [x] 2.3 Home icon button on the toolbar (`Device::home()`)
- [x] 2.4 Column menu in the header that toggles Permissions (`drwxr-x---`) and Owner (`user:group`); save `files_columns`; long names cut with `…`
- [x] 2.5 Link icon and "→ target" tooltip for symlinks; dim broken links with a "Broken link → …" tooltip
- [x] 2.6 Tests: sort, filter, Home, columns, symlink (Fake Remote)

## 3. Multi-select and keyboard

- [x] 3.1 Folders can be ticked with their checkbox (`rt.ticks` holds folder paths ending in `/`); clicking a folder row still opens it
- [x] 3.2 Cmd/Ctrl-click ticks without opening; Shift-click ticks a range from the anchor row
- [x] 3.3 `picked()` splits files from folders: Follow and Open a copy take files only; the selection bar reads "N files to read · M folders (download, delete)"
- [x] 3.4 Row cursor (`rt.cursor`) and keys ↑↓, Shift+↑↓, Space, Enter, Backspace, Delete/⌘⌫, F2, ⌘A, Esc, ⌘C, active only while the list has focus
- [x] 3.5 Tests: Shift-click range, ticked folder is not followed, keys do nothing while typing in the Shell or the path field

## 4. Open in Shell and New file

- [x] 4.1 "Open in Shell" in a folder's ⋯ menu and on the toolbar: write `cd '<path>'\n` to the Shell (escape `'` as `'\''`), then focus the Shell; SSH only
- [x] 4.2 New file icon button and name field like New folder; refuse a name that exists with "<name> already exists"
- [x] 4.3 Tests: cd command for a path with spaces or `'`; new file; name that exists

## 5. Transfer queue and folders

- [x] 5.1 Per-Device job queue, at most 4 files at once, "Waiting" state, cancelling a waiting job drops it; `transfer()` becomes the runner of one job
- [x] 5.2 Folder Transfer: one `Transfer` row with `files_done/files_total` and total bytes; one cancel flag (`AtomicBool`) for the whole group
- [x] 5.3 Folder upload: walk the local tree, create remote folders first, then queue the files; dropping a folder and picking a folder in the Upload dialog both go this way
- [x] 5.4 Folder download: `Remote::walk`, create local folders, queue the files
- [x] 5.5 Group progress updates at most about 10 times a second
- [x] 5.6 Tests: queue of 6 files (4 running, 2 waiting), folder download keeps the tree, cancelling a folder midway

## 6. Download location and name clashes

- [x] 6.1 "Download folder" setting (Settings › Devices, `prefs.download_dir`, default `~/Downloads`); quick download uses it and keeps the current naming rule
- [x] 6.2 "Download to…" in the ⋯ menu: the OS folder picker, then download there
- [x] 6.3 Before queuing, look for clashes (`Remote::exists` for upload, `Path::exists` for Download to…); in-panel box Overwrite / Skip / Keep both + Apply to all; files that do not clash run meanwhile
- [x] 6.4 Keep both names `name (1).ext` (next free number); a folder that clashes is merged and the files inside are asked about in turn
- [x] 6.5 Tests: Overwrite, Skip, Keep both, Apply to all, merged folder

## 7. Recursive delete and Permissions

- [x] 7.1 Recursive folder delete over SFTP (files first, then folders from the inside out); the confirm box counts files and folders beforehand with `walk`
- [x] 7.2 Progress and Cancel while deleting; collect errors into "N items not deleted: <first reason>"
- [x] 7.3 Permissions… box: R/W/X × Owner/Group/Others grid kept in step with the octal field; "Apply to everything inside" for folders; applies to every ticked row, or to the menu's row when nothing is ticked
- [x] 7.4 Tests: delete a folder that has files, delete with one file refused, chmod 600→640, chmod recursive

## 8. Drag out to Finder/Explorer (depends on nsh)

- [ ] 8.1 Spike: confirm nsh-core can be a file-drag source to other apps (NSFilePromiseProvider on macOS, IDataObject on Windows); write down the result in design.md
- [ ] 8.2 Add the API to nsh-core, or pick the fallback (download to a temp folder, then drag out as local files)
- [ ] 8.3 Make ticked rows (or the dragged row) a drag source; on drop, queue downloads to the place dropped, folders included
- [ ] 8.4 Check by hand on macOS and on the Windows Cloud PC

## 9. Wrap up

- [ ] 9.1 Update `openspec/specs/device-connection` and add the two new specs when archiving
- [x] 9.2 Run the related tests only (`cargo test --test devices`, `device_downloads`, `device_rename`, `device_shell_folder` and the new test files)
