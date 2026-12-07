// result: 41 42 2 7
import { origin, moves, step } from "../src/points";
import type { Point } from "../src/points";
import * as points from "../src/points";
import { start } from "@t/geo";

function main(): string {
  step();
  points.step();
  const p: Point = { x: 7 };
  return `${origin()} ${start()} ${moves + points.moves - moves} ${p.x}`;
}
