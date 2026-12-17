## 1. Nguồn kéo ra ngoài app

- [ ] 1.1 Spike: confirm nsh-core can be a file-drag source to other apps (NSFilePromiseProvider on macOS, IDataObject on Windows); write down the result in design.md
- [ ] 1.2 Add the API to nsh-core, or pick the fallback (download to a temp folder, then drag out as local files)

## 2. Files

- [ ] 2.1 Make selected rows (or the dragged row) a drag source; on drop, queue downloads to the place dropped, folders included, asking about names taken as Download to… does
- [ ] 2.2 Tests for what can run headless (the queue after a drop)

## 3. Check

- [ ] 3.1 Check by hand on macOS and on the Windows Cloud PC
