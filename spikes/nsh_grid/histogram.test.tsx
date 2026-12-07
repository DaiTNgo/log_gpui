// Task 1.7: the 2,000-column Canvas histogram: hover and drag-select. Run with
// `--trace` to get the engine cost of each redraw (see bench/stats.py's
// `turn`); a headless run records the drawing but paints no pixels.
import { expect, open, test } from "nsh/test";

test("histogram canvas: hover and drag selection (task 1.7)", async () => {
  const app = await open("./histogram.tsx", { platform: "macos" });
  await app.setViewport(1700, 400);
  console.log("HIST " + app.texts().find((t) => t.startsWith("bins=")));
  console.log("MARK hover");
  await app.hover("id:histogram");
  console.log("HIST after hover: " + app.texts().find((t) => t.startsWith("bins=")));
  console.log("MARK drag");
  await app.drag("id:histogram", { x: 400, y: 0 }, { hold: 0 });
  const info = app.texts().find((t) => t.startsWith("bins=")) ?? "";
  console.log("HIST after drag: " + info);
  expect(info).toMatch(/selection=\d+\.\.\d+/);
}, 120000);
