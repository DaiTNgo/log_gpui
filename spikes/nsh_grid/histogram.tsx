// Task 1.7: a Time Histogram of 2,000 columns drawn with a TSX <Canvas>. The
// bins are counted once in Rust (`grid.histogram(2000)`, one call); TSX only
// draws them, shows the bin under the pointer (hover) and a dragged
// selection of bins.
import { Canvas, mount, signal, Text, View } from "nsh";
import { Window } from "nsh/desktop";
import { Grid } from "nsh-grid-native";

const BINS = 2000;
const W = 1600;
const H = 120;

const grid = new Grid("data/big.log");
const t0 = performance.now();
const bins: number[] = grid.histogram(BINS);
const binMs = performance.now() - t0;
const max = Math.max(...bins);

function App() {
  const hover = signal(-1);
  const from = signal(-1);
  const to = signal(-1);
  const dragging = signal(false);
  const binAt = (x: number) => Math.max(0, Math.min(BINS - 1, Math.floor((x / W) * BINS)));
  let draws = 0;
  return (
    <View style={{ flex: 1, gap: 6 }}>
      <Text testID="info" class="text-foreground">
        {() => `bins=${bins.length} computed in ${binMs.toFixed(0)}ms | hover=${hover()} | selection=${from()}..${to()} | draws=${draws}`}
      </Text>
      <Canvas
        testID="histogram"
        style={{ width: W, height: H, backgroundColor: "#1e1e1e" }}
        onMouseMove={(e) => hover.set(binAt(e.position.x))}
        onStartShouldSetResponder={() => true}
        onResponderGrant={(e) => {
          dragging.set(true);
          from.set(binAt(e.locationX));
          to.set(binAt(e.locationX));
          return true;
        }}
        onResponderMove={(e) => {
          to.set(binAt(e.locationX));
        }}
        onResponderRelease={() => dragging.set(false)}
        draw={(cx, { width, height }) => {
          draws++;
          const bw = width / BINS;
          cx.fillStyle = "#4e9bf0";
          for (let i = 0; i < BINS; i++) {
            const h = (bins[i] / max) * (height - 4);
            cx.fillRect(i * bw, height - h, Math.max(bw - 0.5, 0.5), h);
          }
          const a = Math.min(from(), to());
          const b = Math.max(from(), to());
          if (a >= 0) {
            cx.fillStyle = "rgba(255, 200, 0, 0.35)";
            cx.fillRect(a * bw, 0, (b - a + 1) * bw, height);
          }
          const hv = hover();
          if (hv >= 0) {
            cx.fillStyle = "#ffffff";
            cx.fillRect(hv * bw, 0, Math.max(bw, 1), height);
          }
        }}
      />
    </View>
  );
}

mount(() => <Window id="main">{App}</Window>);
