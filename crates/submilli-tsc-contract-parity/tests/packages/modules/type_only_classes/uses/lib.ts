import { Point, Kind, make } from "@test/shapes";
import type { Hidden } from "@test/shapes";

export function sum(h: Hidden, p: Point, k: Kind): number {
  return h.y + p.x + k;
}

export function defaults(): number {
  return sum(make(), new Point(4), Kind.B);
}
