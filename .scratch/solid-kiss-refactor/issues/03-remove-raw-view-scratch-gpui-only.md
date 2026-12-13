# 03: Remove Raw View, Scratch and other GPUI-only modules

**What to build:** Code for features the product dropped (Raw View, Scratch) and modules only the GPUI app reached (time histogram, raw view, focus model, cached live file, copy file, new-space flow, working set, scratch store, glob watcher, download, server search, sample) leave log_core. A saved session that still names a View Mode loads the same way.

**Blocked by:** 02

**Status:** ready-for-agent

- [ ] No Raw View or Scratch code in log_core; the View Mode collapses to Parsed (the saved field still reads)
- [ ] Each listed module is gone or proven used by log_nsh (then kept, with a note why)
- [ ] An existing log_nsh session file loads unchanged; log_core and log_nsh tests pass
