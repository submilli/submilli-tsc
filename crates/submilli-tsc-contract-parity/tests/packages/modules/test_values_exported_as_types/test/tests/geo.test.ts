// result: 12 1,2 cm side 3 5
import { edge, type area, type origin, type side, type Unit } from "../src/shapes";
import { type side as Side } from "@t/geo";

function main(): string {
  const f: typeof area = (w, h) => w * h;
  const at: typeof origin = { x: 1, y: 2 };
  const unit: Unit = { name: "cm" };
  const other: typeof Unit = unit;
  const s: typeof side = edge;
  const length: typeof Side = (n) => `${n + 1}`;
  return `${f(3, 4)} ${at.x},${at.y} ${other.name} ${s(3)} ${length(4)}`;
}
