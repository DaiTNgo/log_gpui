import { expect, open, test } from "nsh/test";

test("keys: global shortcuts, focus, Page Down, IME composition (task 1.8)", async () => {
  const app = await open("./keys.tsx", { platform: "macos" });
  await app.setViewport(1400, 1000);
  const state = () => app.texts().find((t) => t.startsWith("focus=")) ?? "";
  console.log("KEYS start: " + state());

  await app.keyboard.press("mod+f");
  console.log("KEYS after mod+f: " + state());
  await app.type("id:search", "took");
  console.log("KEYS after typing: " + state());
  // The shortcut also fires while the input has the focus:
  await app.keyboard.press("mod+1");
  console.log("KEYS after mod+1 (focus to grid): " + state());
  await app.keyboard.press("pagedown");
  await app.keyboard.press("pagedown");
  console.log("KEYS after 2 x pagedown on the grid: " + state());
  await app.keyboard.press("mod+f");
  await app.keyboard.press("mod+down");
  console.log("KEYS shortcut mod+down while the input is focused: " + state());

  // Vietnamese: the IME composes "tiê", then commits "tiếng".
  await app.clear("id:search");
  await app.compose("id:search", "tiê");
  console.log("KEYS composing tiê: " + state());
  await app.compose("id:search", "");
  await app.type("id:search", "tiếng việt");
  console.log("KEYS typed Vietnamese: " + state());
  expect(state()).toContain("query=tiếng việt");
}, 120000);
