// Task 1.8: keyboard. Global shortcuts from TSX (application menu items with
// `shortcut`, which also fire while an input has the focus), focus moving
// between the Search input and the grid, Page Down on the focused grid, and
// the IME composition events of the Search input (Vietnamese).
import { mount, signal, Text, View } from "nsh";
import type { InputRef, ViewRef } from "nsh";
import { Input } from "nsh/base";
import { Menu, Window } from "nsh/desktop";
import { LogGrid, Grid } from "nsh-grid-native";

const grid = new Grid("data/big.log");
const ROW_H = 18;
const VIEW_H = 900;

function App() {
  let search: InputRef | undefined;
  let gridView: ViewRef | undefined;
  const query = signal("");
  const composing = signal("");
  const log = signal<string[]>([]);
  const note = (s: string) => log.set([...log(), s]);
  const offset = signal(0);
  const target = signal(-1);
  const focus = signal("none");

  Menu.setApplicationMenu([
    {
      label: "Find",
      submenu: [
        { label: "Search", shortcut: "mod+f", onSelect: () => { note("shortcut mod+f"); search?.focus(); } },
        { label: "Grid", shortcut: "mod+1", onSelect: () => { note("shortcut mod+1"); gridView?.focus(); } },
        { label: "Next page", shortcut: "mod+down", onSelect: () => { note("shortcut mod+down"); offset.set(offset() + VIEW_H); target.set(offset()); } },
      ],
    },
  ]);

  return (
    <View style={{ flex: 1, gap: 4 }}>
      <Text testID="state" class="text-foreground">
        {() => `focus=${focus()} query=${query()} composing=${composing()} log=${log().join(",")}`}
      </Text>
      <Input
        testID="search"
        ref={(r) => (search = r)}
        placeholder="Search"
        onFocus={() => focus.set("search")}
        onChange={(e) => query.set(e.value)}
        onCompositionChange={(e) => composing.set(e.composing ? e.text : "")}
        onSubmit={() => { note("submit"); gridView?.focus(); }}
      />
      <View
        testID="gridbox"
        ref={(r) => (gridView = r)}
        focusable
        captureKeys={["pagedown", "pageup"]}
        onFocus={() => focus.set("grid")}
        onKeyDown={(e) => {
          if (e.key === "PageDown") { offset.set(offset() + VIEW_H); target.set(offset()); note("PageDown"); }
          if (e.key === "PageUp") { offset.set(Math.max(0, offset() - VIEW_H)); target.set(offset()); note("PageUp"); }
        }}
        style={{ height: VIEW_H }}
      >
        <LogGrid grid={grid.id} highlight={query()} scrollTo={target()} />
      </View>
    </View>
  );
}

mount(() => <Window id="main">{App}</Window>);
