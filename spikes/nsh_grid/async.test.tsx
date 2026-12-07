import { expect, open, test } from "nsh/test";

test("indexing progress, async fn, russh on the engine's tokio (task 1.9)", async () => {
  const app = await open("./async.tsx");
  await app.press("id:laterBtn");
  await app.waitFor("text:later=promise settled");
  console.log("ASYNC " + app.texts().find((t) => t.startsWith("later=")));

  const seen: string[] = [];
  await app.press("id:index");
  await app.waitUntil(() => {
    const s = app.texts().find((t) => t.startsWith("status=")) ?? "";
    if (seen[seen.length - 1] !== s) seen.push(s);
    return s.startsWith("status=done") || s.startsWith("status=error");
  }, { timeout: 60000 });
  console.log("ASYNC progress states seen: " + JSON.stringify(seen));
  expect(seen[seen.length - 1]).toContain("status=done");

  await app.press("id:sshBtn");
  await app.waitUntil(() => (app.texts().find((t) => t.startsWith("ssh=")) ?? "ssh=") !== "ssh=", { timeout: 10000 });
  console.log("ASYNC " + app.texts().find((t) => t.startsWith("ssh=")));
}, 120000);
