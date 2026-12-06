// result: 22
import { distance2, square, Point } from "@test/geo";

function main(): number {
  const p: Point = { x: 3, y: 4 };
  return distance2(p) + square(3);
}
