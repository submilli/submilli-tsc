// result: 0
// A script's module forms (INT-025, D-447): `export` on each kind of
// declaration, an export list of the script's own names, re-exports and a
// side-effect import of a package; each runs what its declaration runs,
// and an exported name reads as its declaration (I-197).
import "submilli:url";
export * from "submilli:url";
export * as url from "submilli:url";
export { decodeQuery as dq } from "submilli:url";
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
export const one = 1;
export let counter = 0;
export const [first, , third] = [10, 20, 30];
export const { name, pair: [left] } = { name: "n", pair: [5, 6] };
export function bump(by: number): number {
  counter = counter + by;
  return counter;
}
export class Box {
  static made = 0;
  private static secret = 7;
  static make(v: number): Box {
    Box.made = Box.made + 1;
    return new Box(v + Box.secret - 7);
  }
  constructor(public v: number) {}
  twice(): number {
    return this.v * 2;
  }
}
export interface Shape {
  area(): number;
}
export type Pair = [number, number];
export enum Level {
  Low = 1,
  High = 3,
}
function hidden(): number {
  return 4;
}
const local = 9;
export { hidden, hidden as shown, local as "the local", Level as Rank, Box as Crate };
function main(): number {
  check(one + first + third === 41, 1);
  check(bump(2) === 2 && bump(3) === 5 && counter === 5, 2);
  check(name === "n" && left === 5, 3);
  const b = Box.make(4);
  check(b.twice() === 8 && Box.made === 1, 4);
  const s: Shape = { area: (): number => 6 };
  check(s.area() === 6, 5);
  const p: Pair = [1, 2];
  check(p[0] + p[1] === 3, 6);
  check(Level.Low + Level.High === 4, 7);
  check(hidden() + local === 13, 8);
  let n: number | string = counter;
  n = "x";
  check(typeof n === "string", 9);
  const read = (): number => one + counter;
  check(read() === 6, 10);
  return failed;
}
