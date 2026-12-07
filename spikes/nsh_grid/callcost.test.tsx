import { open, test } from "nsh/test";

test("call cost TSX -> Rust (task 1.3)", async () => {
  const app = await open("./callcost.tsx");
  for (const t of app.texts()) console.log("CALLCOST " + t);
}, 300000);
