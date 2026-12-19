## ADDED Requirements

### Requirement: Taking a bug report
A connected ADB Device SHALL offer "Take bug report" in its tab, in its row's menu in the Devices dock, and in the Command Palette for the Device of the current Log Space. It SHALL run `bugreportz -p` on the device, show "Taking bug report… <n>%" in the Device's tab, then download the zip the device names as a Transfer "Bug report <device>" into the Download folder, and open it as an Archive in a new Static Log Space named after the zip, with its `bugreport-*.txt` entry ticked. It SHALL be cancellable while it runs, downloading nothing then, and SHALL be greyed with "A bug report is being taken" while one runs on that Device. A device that cannot make a bug report zip SHALL fail with "pixel-7 cannot make a bug report zip (Android 7 or newer is needed)"; a device lost during it SHALL fail with "pixel-7 was lost while taking the bug report". The app SHALL send the report nowhere else.

#### Scenario: Support takes a report
- **WHEN** "pixel-7" is connected and the user presses Take bug report in its tab
- **THEN** the tab shows the percentage rising, then a Transfer "Bug report pixel-7" fills `~/Downloads/bugreport-pixel-7-2026-12-19-10-42-07.zip`, and a Static Log Space of that name opens with the report's text file

#### Scenario: Cancel
- **WHEN** the user cancels at 30%
- **THEN** nothing is downloaded and Take bug report can be pressed again

#### Scenario: Old phone
- **WHEN** the user presses Take bug report on an Android 6 device
- **THEN** it fails with "galaxy-s5 cannot make a bug report zip (Android 7 or newer is needed)"
