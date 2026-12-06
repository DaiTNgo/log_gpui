// Task 1.9: Indexing in Rust with progress in a signal, an `async fn` as a
// Promise, and a russh client running on the tokio runtime of NSH's tasks.
import { mount, signal, Text, View } from "nsh";
import { Window } from "nsh/desktop";
import { Indexer, Net } from "nsh-grid-native";

// `progress()` is an op: a Promise of the Accessor (a read-only signal Rust owns).
const progressAcc = signal<{ read: () => number } | null>(null);
Indexer.progress().then((a) => progressAcc.set({ read: a }));
const progress = () => (progressAcc() ? progressAcc()!.read() : -1);
const status = signal("idle");
const later = signal("");
const ssh = signal("");
const gridId = signal(-1);

function App() {
  return (
    <View style={{ flex: 1, gap: 6 }}>
      <Text testID="status" class="text-foreground">{() => `status=${status()} lines=${progress()} grid=${gridId()}`}</Text>
      <View testID="index" onPress={async () => {
        status.set("indexing");
        try {
          gridId.set(await Indexer.index("data/big.log"));
          status.set("done");
        } catch (e) {
          status.set("error " + e);
        }
      }}><Text class="text-foreground">Index</Text></View>
      <Text testID="later" class="text-foreground">{() => `later=${later()}`}</Text>
      <View testID="laterBtn" onPress={async () => later.set(await Indexer.later(50, "promise settled"))}><Text class="text-foreground">Later</Text></View>
      <Text testID="ssh" class="text-foreground">{() => `ssh=${ssh()}`}</Text>
      <View testID="sshBtn" onPress={async () => {
        try { ssh.set(await Net.sshHandshakeProbe()); } catch (e) { ssh.set("error " + e); }
      }}><Text class="text-foreground">SSH</Text></View>
    </View>
  );
}

mount(() => <Window id="main">{App}</Window>);
