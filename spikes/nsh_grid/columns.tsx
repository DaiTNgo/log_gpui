// Task 1.6, on the faster approach (b): a resizable column (the line number
// gutter, dragged by a handle in a TSX header) and a horizontal scroll sized by
// the longest line (`grid.longest()` bytes x the character width). The
// spike's rows have two columns (number, text); the real grid has the Log
// Format's columns.
import { Scroll, mount, signal, Text, View } from "nsh";
import { Window } from "nsh/desktop";
import { Grid, LogGrid } from "nsh-grid-native";

const grid = new Grid("data/big.log");
const CHAR_W = 7.2; // Menlo 12
const longest = grid.longest();

function App() {
  const gutter = signal(72);
  const startW = signal(72);
  return (
    <View style={{ flex: 1 }}>
      <Text testID="info" class="text-foreground">
        {() => `gutter=${gutter()} longestBytes=${longest} contentWidth=${Math.round(longest * CHAR_W + 72)}`}
      </Text>
      <Scroll horizontal testID="hscroll" style={{ height: 600 }}>
        <View style={{ width: longest * CHAR_W + 400, height: 600 }}>
          <View style={{ flexDirection: "row", height: 22 }}>
            <View style={{ width: gutter() }}><Text class="text-foreground">#</Text></View>
            <View
              testID="handle"
              style={{ width: 6, backgroundColor: "#888" }}
              onStartShouldSetResponder={() => true}
              onResponderGrant={(e) => {
                startW.set(gutter() - e.pageX);
                return true;
              }}
              onResponderMove={(e) => gutter.set(Math.max(40, Math.min(300, startW() + e.pageX)))}
            />
            <Text class="text-foreground">message</Text>
          </View>
          <View style={{ height: 578 }}>
            <LogGrid grid={grid.id} gutter={gutter()} width={longest * CHAR_W + 400} />
          </View>
        </View>
      </Scroll>
    </View>
  );
}

mount(() => <Window id="main">{App}</Window>);
