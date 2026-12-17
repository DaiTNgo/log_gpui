## ADDED Requirements

### Requirement: Logcat in Device Files
Device Files of a connected ADB Device SHALL show the Logcat as the first row of every folder, before the folders and files of the device, named `logcat` with what it reads ("main, system, crash") and its App field. Ticking it and pressing Follow SHALL add a Logcat to the Live Log Space chosen, as files are added. Open a copy SHALL NOT be offered for it. Its ⋯ menu SHALL have Follow in a Log Space and "Logcat settings…", which opens Device Settings at Logcat.

#### Scenario: Follow Logcat from Files
- **WHEN** "pixel-7" is connected, the user ticks `logcat` in Files, keeps "New Live Log Space “pixel-7”" and presses Follow
- **THEN** the Live Log Space "pixel-7" is made and reads `pixel-7:logcat`

#### Scenario: Logcat beside a file
- **WHEN** the user ticks `logcat` and `/sdcard/Download/app.log` and presses Follow
- **THEN** one Live Log Space reads both on one timeline
