// result: 0
import { first, longest, Box } from "@test/boxes";

function main(): number {
  if (first([7, 8]) !== 7) return 1;
  if (first<string>([]) !== undefined) return 2;
  if (longest("ab", "c") !== "ab") return 3;
  if (longest("a", "bcd").length !== 3) return 4;
  const b = new Box<number>(4);
  if (b.get() !== 4) return 5;
  return 0;
}
