# 01: Download never writes over a file that is already there

**What to build:** Download (Devices) and Open in full (a Remote File of a Live Log Space) save into the downloads folder under a name no file has yet. A file keeps the name it has on the Device; when the folder already has that name, or two files of one download share it, the Device's name goes in front, then a number. The Transfers row and the Done line show the name the file really got. `log_core` already has the naming rule for downloads; log_nsh uses it instead of a second one.

**Blocked by:** None (can start immediately)

**Status:** resolved

- [ ] Downloading `app.log` when the downloads folder holds an `app.log` leaves that file byte for byte as it was, and saves the new one under another name
- [ ] `app.log` of two Devices, downloaded together or one after the other, are two files
- [ ] Open in full opens the file it just saved, not an older one of the same name
- [ ] The Transfers row's "saved" path and the Done line name the file as saved
- [ ] Tests cover the three cases above with the fake remote
