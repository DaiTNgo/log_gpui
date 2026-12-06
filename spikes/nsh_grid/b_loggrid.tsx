// Task 1.5: approach (b), `<LogGrid>` is a Rust #[component] over
// `virtual_list`; TSX passes props and listens for `onSelect`.
import { mount, signal, Text, View } from "nsh";
import { Window } from "nsh/desktop";
import { Bench, Grid, LogGrid } from "nsh-grid-native";

const ROW_H = 18;
const VIEW_H = 900;
const t0 = Date.now();
const grid = new Grid("data/big.log");
const indexMs = Date.now() - t0;

function App() {
  const offset = signal(0);
  const target = signal(-1);
  const highlight = signal("");
  const search = signal("");
  const selected = signal(-1);
  const scrollTo = (o: number) => {
    offset.set(o);
    target.set(o);
  };
  let k = 0;
  return (
    <View style={{ flex: 1, gap: 4 }}>
      <Text testID="info" class="text-foreground">
        {`lines=${grid.len} index=${indexMs}ms selected=${selected()}`}
      </Text>
      <View style={{ flexDirection: "row", gap: 8 }}>
        <View testID="pgdn" onPress={() => scrollTo(offset() + VIEW_H)}><Text class="text-foreground">PgDn</Text></View>
        <View testID="jump" onPress={() => scrollTo(((k++ * 99991 + 12345) % grid.len) * ROW_H)}><Text class="text-foreground">Jump</Text></View>
        <View testID="terms" onPress={() => { highlight.set("took"); search.set("error"); }}><Text class="text-foreground">Terms</Text></View>
        <View testID="noop" onPress={() => Bench.noop()}><Text class="text-foreground">Noop</Text></View>
      </View>
      <View style={{ height: VIEW_H }}>
        <LogGrid
          grid={grid.id}
          highlight={highlight()}
          search={search()}
          scrollTo={target()}
          onSelect={({ line }) => selected.set(line)}
        />
      </View>
    </View>
  );
}

mount(() => <Window id="main">{App}</Window>);
