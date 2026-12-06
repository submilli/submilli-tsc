// result: 7
import { point } from "@test/types";
import type { HasX, Pair, Point } from "@test/types";

function main(): number {
  const pair: Pair = [3, 4];
  const p: Point = point(pair);
  const h: HasX = p;
  return h.x + p.y;
}
