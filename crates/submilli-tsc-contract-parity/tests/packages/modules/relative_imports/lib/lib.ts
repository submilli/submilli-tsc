import { square } from "./math";
import { Point, origin } from "./point";

export { square };
export type { Point };

export function distance2(p: Point): number {
  return square(p.x - origin.x) + square(p.y - origin.y);
}
