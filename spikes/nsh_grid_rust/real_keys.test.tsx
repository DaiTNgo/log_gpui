// Keyboard in a REAL AppKit window, driven through the platform's own input path:
//   nsh test real_keys.test.tsx --release --target macos -v
import { open, test } from "nsh/test";

test("real macOS: shortcuts, focus switching, Page Down key on the grid", async () => {
  const app = await open(".");
  await app.wait(4000);
  const info = () => app.texts().find((t) => t.startsWith("lines=")) ?? "";
  const rows = () => app.texts().filter((t) => /^[0-9]+$/.test(t)).slice(0, 2).join(",");
  console.log("KEYS start " + info());
  await app.keyboard.press("mod+f");
  console.log("KEYS after mod+f: " + info());
  await app.keyboard.press("mod+1");
  console.log("KEYS after mod+1: " + info());
  console.log("KEYS rows before pagedown: " + rows());
  await app.keyboard.press("pagedown");
  await app.wait(500);
  console.log("KEYS after pagedown: " + info());
  console.log("KEYS rows after pagedown: " + rows());
  await app.keyboard.press("mod+f");
  await app.keyboard.press("mod+down");
  await app.wait(500);
  console.log("KEYS after mod+down inside input: " + info());
  console.log("KEYS rows after mod+down: " + rows());
}, 240000);
