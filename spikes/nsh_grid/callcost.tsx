// Task 1.3: what a TSX -> Rust call costs, timed inside the QuickJS engine
// with `performance.now()`. The results are shown as text (and logged); run:
//   nsh test callcost.tsx --release
import { mount, Text, View } from "nsh";
import { Window } from "nsh/desktop";
import { Bench, Grid } from "nsh-grid-native";

const grid = new Grid("data/big.log");
const N = grid.len;

function time(label: string, iters: number, f: (i: number) => void) {
  for (let i = 0; i < Math.min(iters, 200); i++) f(i); // warm
  const t = performance.now();
  for (let i = 0; i < iters; i++) f(i);
  const us = ((performance.now() - t) * 1000) / iters;
  return `${label}: ${us.toFixed(2)} us/call (${iters} calls)`;
}

const out: string[] = [];
out.push(time("empty JS function (control)", 50000, () => {}));
out.push(time("Bench.noop()", 50000, () => Bench.noop()));
out.push(time("Bench.echo(n)", 50000, (i) => Bench.echo(i)));
out.push(time("grid.len (getter)", 50000, () => grid.len));
out.push(time("grid.text(i) (string back)", 4000, (i) => grid.text((i * 7919) % N)));
out.push(time("grid.row(i) (text + spans)", 4000, (i) => grid.row((i * 7919) % N)));
out.push(time("grid.rows(i, 60) (batch of 60 rows w/ spans)", 400, (i) => grid.rows((i * 7919) % (N - 60), 60)));
// The same 60 rows one call each: what the per-row loop of a List costs.
out.push(time("60 x grid.row(i) (60 calls)", 400, (i) => {
  const b = (i * 7919) % (N - 60);
  for (let k = 0; k < 60; k++) grid.row(b + k);
}));
// Touching the result in JS (what a cell does to build its pieces).
out.push(time("grid.rows(i, 60) + read every span", 400, (i) => {
  const rows = grid.rows((i * 7919) % (N - 60), 60);
  let s = 0;
  for (const r of rows) for (const sp of r.spans) s += sp.end - sp.start;
  return s;
}));
const sample = grid.rows(1000, 60);
out.push(`sample: 60 rows, ${sample.reduce((a, r) => a + r.spans.length, 0)} spans, ${sample.reduce((a, r) => a + r.text.length, 0)} chars`);
for (const l of out) console.log("CALLCOST " + l);

function App() {
  return (
    <View style={{ flex: 1 }}>
      {out.map((l) => <Text class="text-foreground">{l}</Text>)}
    </View>
  );
}

mount(() => <Window id="main">{App}</Window>);
