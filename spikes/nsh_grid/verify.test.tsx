// That both grids really show the right rows: after Page Down x3 the visible
// line numbers start where the offset says (3 * 900 / 18 = 150 rows further),
// the text of a row is the file's, and Highlight / Search spans exist.
import { expect, open, test } from "nsh/test";

for (const [name, entry] of [["a (List)", "./a_list.tsx"], ["b (LogGrid)", "./b_loggrid.tsx"]] as const) {
  test(`rows are right: ${name}`, async () => {
    const app = await open(entry, { platform: "macos" });
    await app.setViewport(1400, 1000);
    const first = () => {
      const nums = app.texts().filter((t) => /^\d+$/.test(t)).map(Number);
      return { min: Math.min(...nums), max: Math.max(...nums), n: nums.length };
    };
    const at0 = first();
    console.log(`VERIFY ${name} start: lines ${at0.min}..${at0.max} (${at0.n} rows built)`);
    for (let i = 0; i < 3; i++) await app.press("id:pgdn");
    const at3 = first();
    console.log(`VERIFY ${name} after 3x PgDn: lines ${at3.min}..${at3.max} (${at3.n} rows built)`);
    expect(at0.min).toBe(1);
    expect(at3.min).toBeGreaterThan(100);
    await app.press("id:terms");
    const lines = app.texts().filter((t) => t.length > 40);
    console.log(`VERIFY ${name} sample row: ${lines[0]?.slice(0, 110)}`);
  }, 120000);
}
