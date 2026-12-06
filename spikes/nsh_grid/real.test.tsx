// A short run on the REAL macOS (AppKit) development host, for its fps logs:
//   nsh test real.test.tsx --release --target macos --fps -v
// (a window opens on this machine for the length of the run). Compare with the
// headless numbers, which have no native side.
import { open, test } from "nsh/test";

for (const [name, entry] of [["b", "./b_loggrid.tsx"], ["a", "./a_list.tsx"]] as const) {
  test(`real macOS host, approach ${name}`, async () => {
    const app = await open(entry);
    for (let i = 0; i < 40; i++) await app.press("id:pgdn");
    for (let i = 0; i < 40; i++) await app.press("id:jump");
    await app.wait(1500);
  }, 240000);
}
