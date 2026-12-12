# 02: Remote Cache lock via the OS file lock

**What to build:** A Remote Cache is held by one app process through an OS file lock (std `File::try_lock`) instead of a PID file checked with `kill(pid, 0)`. A second app window is still refused with the same message; after a crash, the next run can open the cache again on every platform. Today on Windows a crashed run leaves a lock that blocks the cache until the file is deleted by hand, and a reused PID can look alive on unix.

**Blocked by:** None (can start immediately)

**Status:** ready-for-agent

- [ ] Opening a cache another live process holds fails with the existing "used by another app window" error
- [ ] A lock left by a process that is gone does not block opening (test by dropping the holder without cleanup)
- [ ] The lock is released when the cache is dropped
- [ ] No PID-liveness code remains
