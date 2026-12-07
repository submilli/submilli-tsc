// result: 3 2 4
import { sum, Point, Pair, Color } from "@t/mid";

function main(): string {
  const p: Point = { x: 1, y: 2 };
  const pair: Pair = [p.x, p.y + 2];
  return `${sum(p)} ${Color.Green} ${pair[1]}`;
}
