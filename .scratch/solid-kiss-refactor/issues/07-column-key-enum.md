# 07: Column keys as one public enum

**What to build:** The known columns (level, module, source, stream, request id, trace id, message, timestamp) are one public key type with its key text, label and value-of-entry. The filter index, column pinning and log_nsh's column info all go through it instead of their own string tables.

**Blocked by:** 06

**Status:** ready-for-agent

- [ ] One public column-key type in log_core with parse, key, label and value
- [ ] No other string table of these column names remains in log_core or log_nsh
- [ ] Column, filter and pinning tests pass
