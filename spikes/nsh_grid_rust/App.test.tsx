// The Rust root tested from TypeScript (`nsh test`): functional checks.
// Needs NSH_GRID_FILE (the 3M-line file) in the environment.
import { expect, open, test } from "nsh/test";

test("indexes, shows rows, pages, jumps", async () => {
  const app = await open(".", { platform: "macos" });
  await app.setViewport(1400, 1000);
  await app.wait(3000);
  const info = () => app.texts().find((t) => t.startsWith("lines=")) ?? "";
  console.log("INFO " + info());
  expect(info()).toContain("lines=3000001");
  await app.press("id:pgdn");
  await app.wait(200);
  await app.press("id:jump");
  await app.wait(200);
  await app.press("id:terms");
  await app.wait(200);
  console.log("TEXTS " + JSON.stringify(app.texts().slice(0, 12)));
}, 120000);

test("end of a 3M-line file: rows contiguous, last row shown (f32 offset precision)", async () => {
  const app = await open(".", { platform: "macos" });
  await app.setViewport(1400, 1000);
  await app.wait(3000);
  await app.press("id:end");
  await app.wait(500);
  const nums = app.texts().filter((x) => /^[0-9]+$/.test(x)).map(Number);
  console.log("END nums " + JSON.stringify(nums));
  expect(nums[nums.length - 1]).toBe(3000001);
  for (let i = 1; i < nums.length; i++) expect(nums[i]).toBe(nums[i - 1] + 1);
}, 120000);
