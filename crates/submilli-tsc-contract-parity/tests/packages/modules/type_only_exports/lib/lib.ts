import { Point } from "./point";
import type { Pair } from "./point";

export { Point } from "./point";
export type { HasX, Pair } from "./point";

export function point(pair: Pair): Point {
  return new Point(pair[0], pair[1]);
}
