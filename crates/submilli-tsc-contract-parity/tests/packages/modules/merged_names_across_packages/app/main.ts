// result: 3 3 3 5
import { named, reserved, "m-m" as text, Merged } from "@t/top";

function main(): string {
  const a: named = named;
  const b: reserved = reserved;
  const c: text = b;
  const d: Merged = Merged;
  return `${a.y} ${b.y} ${c.y} ${d.y}`;
}
