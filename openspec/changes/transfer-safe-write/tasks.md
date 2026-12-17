## 1. Tên file khi upload từ Windows (lỗi)

- [x] 1.1 Add a local-name helper that splits on both `\` and `/` (or uses `Path::file_name`); use it in `xfer::upload`, `xfer::file` labels and the folder Transfer label instead of `base(display())`
- [x] 1.2 `path_of_uri`: drop the `/` before a drive letter (`/C:/` → `C:/`) and map `file://host/share/…` to a UNC path on Windows
- [x] 1.3 Unit tests for both, runnable on every OS

## 2. Remote: ghi an toàn và giữ metadata

- [x] 2.1 `Remote::upload` takes the source's mtime and the mode to set (None on Windows); FakeRemote records them
- [x] 2.2 `SshRemote::upload`: write to `.<name>.<rand>.part` in the target folder, setstat mtime/atime and mode, then rename: plain rename when the target is new, `posix_rename` when the server has it, else rename-aside / rename / remove with restore on failure
- [x] 2.3 Cancel or error removes only the temp file; the target is never removed
- [x] 2.4 Symlink target: write to the canonicalized path; a broken link is an error
- [x] 2.5 Fall back to writing in place when the temp file cannot be made but the target exists and is writable, or when the target belongs to another owner; the Transfer row says "written in place"
- [x] 2.6 Overwrite keeps the replaced file's mode (from the listing or a stat)
- [x] 2.7 `download_until`: after the rename, set the local file's mtime to the remote one (`File::set_times`); failures only logged

## 3. Thư mục

- [x] 3.1 Folder upload and download set each folder's mtime once its files are done, innermost first

## 4. Download nhanh theo Device

- [x] 4.1 Quick download saves into `<Download folder>/<device name>/` (created when needed), with the device name made a valid folder name on every OS; numbering applies inside it
- [x] 4.2 Download to… unchanged; Show in Finder/Explorer opens the file in the subfolder

## 5. Tests

- [x] 5.1 FakeRemote: a cancelled Overwrite leaves the old content and no `.part`; a failed write leaves the old content
- [x] 5.2 mtime kept both ways and mode kept on upload (new file from local mode, Overwrite keeps the old mode)
- [x] 5.3 Quick download from two Devices lands in two subfolders; numbering inside one; Download to… adds no subfolder
- [x] 5.4 Update existing tests that expect `~/Downloads/<file>` (device_downloads, device_files_transfer, device_files_browse)
- [x] 5.5 Run the related tests only

## 6. Check

- [ ] 6.1 Check by hand against a real SSH server: Overwrite + Cancel, posix-rename present, and an upload from the Windows Cloud PC
