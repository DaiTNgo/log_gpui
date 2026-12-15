# 0028. Opening An Archive Unpacks It Beside Itself

## Context

Opening an Archive (`.zip`, `.tar`, `.tar.gz`, or a lone `.gz`, `.zst`, `.xz`, `.bz2`) used to unpack its entries into the app's archive cache (`<cache dir>/archive-cache/<hash>/<hash>.log`) and show them as Archive Entries (`foo.zip › logs/app.log`). The cache was the app's own: an Archive Cache Limit, a sweep at start, and removal with the Log Space all deleted from it, and its file names were hashes. The user could not find what had been unpacked. "Reveal in Finder" showed the Archive, "Copy path" gave a hashed path, and "Extract this file…" was the only way out, one file at a time. That reverses decision 9 of `line-offset-index` and the archive part of disk-writes 04, 05 and 07.

## Decision

Opening an Archive unpacks it beside itself, as the system's own unpacking does: `foo.zip` into a folder `foo/` keeping the names and folders inside it, and a lone packed file `app.log.1.gz` into `app.log.1`. What comes out are Unpacked Files. They are plain local files and belong to the user. The app never overwrites a file already there (a taken name gets ` (2)`) and never deletes what it wrote. Archive Entries, the archive cache, its limit and "Extract this file…" go.

The app keeps a register of which Unpacked Files came from which Archive (its path, size and modification time), in its config folder rather than as hidden files beside the Archive. It uses the register only for two things. Opening the same unchanged Archive again uses its Unpacked Files instead of unpacking again. Opening an Archive together with its own Unpacked Files (Open Folder on `logs/` holding both `app.log.1.gz` and `app.log.1`) counts them once.

## Considered Options

- **Keep the cache, give it readable names and a Reveal**: rejected. The files would still be the app's to delete, so the user could not rely on finding them later.
- **A `tmp` folder where the app runs**: rejected. The app's folder is often not writable (`/Applications/*.app`, Program Files, a Cloud PC), and where the app was started from is not predictable when it is opened from Finder or Explorer.
- **The system temp folder**: rejected. The system clears it, so saved Log Spaces would unpack again and again.
- **Keep Archive Entries, only moving where they are unpacked**: rejected. A file the user can see and change is a local file, and pretending otherwise (never read again, unpacked again behind the user's back) is the surprise this decision removes.

## Consequences

- When the Archive's folder cannot be written (a read-only share, a disk image), the Unpacked Files go to the app's own `Extracted/` folder and the app says where. A full disk is not a reason to use that folder: the unpacking is refused with the sizes, keeping the free-space floor and the per-entry limit of before.
- Only the entries ticked in the Open picker are unpacked, into the same `foo/`. An Archive inside an Archive is unpacked as a file and not opened. Entry names are made safe (`..` and absolute paths dropped, characters and names Windows refuses replaced). An entry whose path is still too long is skipped and named in the message, and the rest open.
- Unpacking shows its progress, then "Unpacked to …" with Show in Finder. A Static Log Space opened from one Archive is named after it. Recent remembers the Archive.
- A saved Log Space holding Archive Entries is converted when it is opened: its Archive is unpacked beside itself and the entries become Unpacked Files. If the Archive is gone, the files show as missing with Locate…. The old `archive-cache/` folder is removed once no saved Log Space holds an Archive Entry.
- Packed files downloaded from a Device (Rotated Files on Load more, Remote Copies) are not Archives and stay in the Device copies folder.
- The user cleans up Unpacked Files themselves. Opening multi-GB Archives again and again no longer reuses one bounded cache.
