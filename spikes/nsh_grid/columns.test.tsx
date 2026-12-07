import { expect, open, test } from "nsh/test";

test("column resize by drag and horizontal scroll by the longest line (task 1.6)", async () => {
  const app = await open("./columns.tsx", { platform: "macos" });
  await app.setViewport(1400, 800);
  const info = () => app.texts().find((t) => t.startsWith("gutter=")) ?? "";
  console.log("COLS start: " + info());
  const before = app.layout("id:handle");
  await app.drag("id:handle", { x: 60, y: 0 }, { hold: 0 });
  const after = app.layout("id:handle");
  console.log("COLS after dragging the handle 60pt right: " + info() + ` handle x ${before?.x} -> ${after?.x}`);
  const box = app.layout("id:hscroll");
  console.log("COLS hscroll viewport: " + JSON.stringify(box));
  await app.scroll("id:hscroll", 1500);
  console.log("COLS scrolled horizontally 1500pt: grid layout " + JSON.stringify(app.layout("id:rust-grid")));
  expect(after!.x).toBeGreaterThan(before!.x);
}, 120000);
