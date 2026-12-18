# 08: Logcat "Default app": text leaks implementation, free text

**Status:** needs-triage

## What happens (screenshot 4)

Section help: "What its Logcat reads unless chosen there. The apps (several: separated by commas) are the Device Variable package: the Android commands use the first one." A user cannot parse "the Device Variable package"; it describes how the value is stored, not what it does. "Default app" is a free text field: the user must know the package name (`com.example.app`) and type it.

## What to build

- Help: "Logcat shows only these apps' lines when opened. Leave empty for every app." Mention the variable `{package}` only in the Variables section, if at all.
- The field suggests packages from the device picked (`pm list packages -3`, third-party first), filtered as typed; several are chips like Tags.
- Buffers: fine; keep.
