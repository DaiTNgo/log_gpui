import { test } from "nsh/test";
import { runFrames } from "./bench/frames";

test("frames: pure Rust LogGrid", () => runFrames(), 600000);
