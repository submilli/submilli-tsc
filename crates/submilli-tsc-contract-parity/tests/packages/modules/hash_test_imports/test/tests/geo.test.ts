// result: 41 42 2 7 8 4 other 5
import { origin, moves, step, Mover, "origin#1" as other } from "../src/src#1/points#2";
import type { Point, "Pair#1" as Pair } from "../src/src#1/points#2";
import * as points from "../src/src#1/points#2";
import { "geo#start" as start } from "@t/geo";

function main(): string {
  step();
  points.step();
  const p: Point = { x: 7 };
  const pair: Pair = { left: 5 };
  return `${origin()} ${start()} ${moves} ${p.x} ${Mover.make().by(4)} ${Mover.made} ${other()} ${pair.left}`;
}
