// result: box! 7 3
import { boxed, Pair } from "@test/defaults";
import { label, total, head } from "@test/uses";

function main(): string {
  const pair: Pair = new Pair(3, 4);
  return `${label(boxed())} ${total(pair)} ${head([3, 1])}`;
}
