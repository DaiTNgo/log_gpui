// Task 1.4: approach (a), a TSX <List>; each cell asks `Grid.row(i)` (Rust)
// for its text and colored spans. `data/big.log` is a symlink to the 3M-line
// file (kept out of the repo).
import { List, mount, signal, Text, View } from "nsh";
import type { ListRef } from "nsh";
import { Window } from "nsh/desktop";
import { Bench, Grid } from "nsh-grid-native";
import type { Row } from "nsh-grid-native";

const ROW_H = 18;
const VIEW_H = 900; // 50 rows per page
const t0 = Date.now();
const grid = new Grid("data/big.log");
const indexMs = Date.now() - t0;

// `each` wants an array: one number per line (the cost of approach (a)).
const t1 = Date.now();
const lines: number[] = new Array(grid.len);
for (let i = 0; i < lines.length; i++) lines[i] = i;
const arrayMs = Date.now() - t1;

const hex = (c: number) => "#" + c.toString(16).padStart(6, "0");

function pieces(r: Row) {
  const out: any[] = [];
  let at = 0;
  for (const s of r.spans) {
    if (s.start > at) out.push(r.text.slice(at, s.start));
    out.push(<Text style={{ color: hex(s.color) }}>{r.text.slice(s.start, s.end)}</Text>);
    at = Math.max(at, s.end);
  }
  if (at < r.text.length) out.push(r.text.slice(at));
  return out;
}

function App() {
  let list: ListRef | undefined;
  const offset = signal(0);
  const highlight = signal("");
  const search = signal("");
  const apply = (h: string, s: string) => {
    grid.setTerms(h, s);
    highlight.set(h);
    search.set(s);
  };
  const scrollTo = (o: number) => {
    offset.set(o);
    list?.scrollToOffset({ offset: o, animated: false });
  };
  let k = 0;
  return (
    <View style={{ flex: 1, gap: 4 }}>
      <Text testID="info" class="text-foreground">
        {`lines=${grid.len} index=${indexMs}ms array=${arrayMs}ms`}
      </Text>
      <View style={{ flexDirection: "row", gap: 8 }}>
        <View testID="pgdn" onPress={() => scrollTo(offset() + VIEW_H)}><Text class="text-foreground">PgDn</Text></View>
        <View testID="jump" onPress={() => scrollTo(((k++ * 99991 + 12345) % grid.len) * ROW_H)}><Text class="text-foreground">Jump</Text></View>
        <View testID="terms" onPress={() => apply("took", "error")}><Text class="text-foreground">Terms</Text></View>
        <View testID="noop" onPress={() => Bench.noop()}><Text class="text-foreground">Noop</Text></View>
      </View>
      <View style={{ height: VIEW_H }}>
        <List
          ref={(r) => (list = r)}
          testID="tsx-grid"
          style={{ flex: 1 }}
          each={lines}
          estimatedItemSize={ROW_H}
          keyExtractor={(n) => String(n)}
        >
          {(item, index) => (
            <View style={{ flexDirection: "row", height: ROW_H }}>
              <Text class="text-muted-foreground" style={{ width: 72, fontFamily: "Menlo", fontSize: 12 }}>{() => String(item() + 1)}</Text>
              <Text class="text-foreground whitespace-nowrap" style={{ fontFamily: "Menlo", fontSize: 12 }}>
                {() => (highlight(), search(), pieces(grid.row(item())))}
              </Text>
            </View>
          )}
        </List>
      </View>
    </View>
  );
}

mount(() => <Window id="main">{App}</Window>);
