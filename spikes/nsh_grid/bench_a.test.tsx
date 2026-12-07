import { test } from "nsh/test";
import { runFrames } from "./bench/frames";

test("frames, approach (a): TSX <List>", () => runFrames("./a_list.tsx"), 600000);
