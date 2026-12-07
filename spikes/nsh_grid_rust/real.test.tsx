// The first spike's real-window method, for the pure Rust root:
//   nsh test real.test.tsx --release --target macos --fps -v
// 40 Page Down + 40 jump presses by the harness, on a real AppKit window.
import { open, test } from "nsh/test";

test("real macOS host, pure Rust root", async () => {
  const app = await open(".");
  await app.wait(4000);
  for (let i = 0; i < 40; i++) await app.press("id:pgdn");
  for (let i = 0; i < 40; i++) await app.press("id:jump");
  await app.wait(1500);
}, 240000);
