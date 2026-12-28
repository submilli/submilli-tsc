// result: 0
import { Cell, same, version } from "@test/matching";
import type {
  Any,
  Beside,
  Cut,
  Entries,
  Held,
  Label,
  Mutually,
  Pair,
  Rest,
  Shadow,
  Tag,
  Text,
  Texts,
  Version,
} from "@test/matching";

type Same<A, B> = [A] extends [B] ? ([B] extends [A] ? 1 : 0) : 0;
interface Ring {
  n: Ring;
}

function main(): number {
  const text: Texts<"a"[]> = "a";
  const none: Texts<number[]> = null;
  if (text.length !== 1 || none !== null) return 1;
  const twelve: Version<"v12"> = version("v12", 12);
  if (twelve + 1 !== 13) return 2;
  if (version("vx", null) !== null) return 3;
  const tag: Tag<"#t"> = "t";
  if (tag !== "t") return 4;
  const pair: Pair<[string, "b"]> = "b";
  const unpaired: Pair<["a", string]> = null;
  if (pair !== "b" || unpaired !== null) return 5;
  const label: Label<string> = 6;
  if (label + 1 !== 7) return 6;
  if (new Cell<string[]>("c").get() !== "c") return 7;
  if (new Cell<number[]>(null).get() !== null) return 8;
  const places: [
    Same<Text<"a">, string>,
    Same<Rest<"a">, unknown[]>,
    Same<Any<"a">, unknown>,
    Same<Held<["a", 1]>, null>,
    Same<Held<["a", "b"]>, "b">,
    Same<Beside<1, "a">, [unknown, 1]>,
    Same<Beside<"b", "a">, null>,
    Same<Mutually<[Ring, Ring]>, Ring>,
    Same<Shadow<[string, "a"]>, "a">,
    Same<Shadow<["a", string]>, null>,
  ] = [1, 1, 1, 1, 1, 1, 1, 1, 1, 1];
  if (places.length !== 10) return 9;
  if (same<"a">("bcd").length !== 3) return 10;
  const entry: Entries<{ a: { of: "a"; is: 4 } }> = { of: "a", is: 4 };
  if (entry.is !== 4) return 11;
  const cut: Cut<1 | "a"> = "x1";
  if (cut !== "x1") return 12;
  return 0;
}
