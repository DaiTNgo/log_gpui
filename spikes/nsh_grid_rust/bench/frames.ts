// The synthetic frame driver : shared by bench_a/bench_b.
import { open } from "nsh/test";

export async function runFrames(n = 150) {
  const app = await open(".", { platform: "macos" });
  await app.setViewport(1400, 1000);
  const run = async (name: string, id: string, count: number) => {
    console.log("MARK " + name);
    const w: number[] = [];
    for (let i = 0; i < count; i++) {
      const t = performance.now();
      await app.press(id);
      w.push(+(performance.now() - t).toFixed(3));
    }
    console.log("WALL " + name + " " + JSON.stringify(w));
  };
  await app.wait(3000);
  await run("warmup", "id:pgdn", 20);
  await run("pagedown", "id:pgdn", n);
  await run("jump", "id:jump", n);
  await app.press("id:terms");
  await run("pagedown_terms", "id:pgdn", n);
  await run("jump_terms", "id:jump", n);
  await run("noop", "id:noop", 300);
}
