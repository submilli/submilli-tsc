// result: 9 8 7
import { Point, Kind, make } from "@test/shapes";
import type { Hidden, PointType, KindType } from "@test/shapes";
import { sum, defaults } from "@test/uses";

function main(): string {
  const h: Hidden = make();
  const p: PointType = new Point(2);
  const k: KindType = Kind.B;
  return `${defaults()} ${sum(h, new Point(4), Kind.A)} ${h.y + p.x + k}`;
}
