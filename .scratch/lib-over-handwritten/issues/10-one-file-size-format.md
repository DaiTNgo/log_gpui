# 10: One file size format

**What to build:** The Open picker and Device Files show the same size for the same file. One formatter, base 1024 with labels KB/MB/GB/TB, below 10 one decimal, from 10 up none (`1.5 KB`, `48 MB`). Today the Open picker divides by 1024 and Device Files by 1000. Byte sizes elsewhere in log_core (Live buffer size, estimates) use the same formatter.

**Blocked by:** None (can start immediately)

**Status:** ready-for-agent

- [ ] One formatter; the copies are gone
- [ ] Open picker and Device Files show identical text for identical sizes
- [ ] Tests for the boundaries (1023 B, 1 KB, 9.9 KB, 10 KB, TB cap)
