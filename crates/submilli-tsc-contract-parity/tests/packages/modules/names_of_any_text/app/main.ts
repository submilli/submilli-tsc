// result: 1 3 1 4 1 2 g 3 8 8 5 6 3 true true 3 2
import { C, "C#D" as D, "C.D" as D2, make, "E#1" as E, "E.1" as E2, "gen#1" as gen, "rest#%1" as rest } from "@t/lib";
import type { "I#1" as I, "I.1" as I1, "T#U" as T, "Fn#1" as Fn } from "@t/lib";
import { j, id, Sub } from "@t/mid";
import type { "I#2" as I2, G } from "@t/mid";
import * as lib from "@t/lib";

function main(): string {
  const c: C = new D();
  const d: D = new D2();
  const t: T = make();
  const i: I = j();
  const i1: I1 = i;
  const i2: I2 = i1;
  const g: G<number> = id;
  const e: E = E2.A;
  const f: Fn<string> = gen;
  return [c.read(), D.s, d.read(), t.v, e, E.B, f("g"), rest(1, 2, 3), i.x, i2.x, g(5), Sub["a#b"](), Sub.s, c instanceof D2, new Sub() instanceof C, lib["gen#1"](3), lib["rest#%1"](1, 2)].join(" ");
}
