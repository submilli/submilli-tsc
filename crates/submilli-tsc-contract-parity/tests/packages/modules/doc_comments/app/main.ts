// result: 0
import { add, capacity, Kind, Shelf } from "@test/docs";
import type { Label, Named } from "@test/docs";

function main(): number {
  if (add(capacity, 1) !== 4) return 1;
  const shelf = Shelf.empty();
  shelf.put();
  if (shelf.put() !== 2) return 2;
  if (Kind.Plates !== 1) return 3;
  const label: Label = { text: "l" };
  const named: Named = { name: label.text, greet: (who) => who };
  if (named.greet("x") !== "x") return 4;
  return 0;
}
