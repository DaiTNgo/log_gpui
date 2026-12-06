import { test } from "nsh/test";
import { runFrames } from "./bench/frames";

test("frames, approach (b): Rust LogGrid", () => runFrames("./b_loggrid.tsx"), 600000);
