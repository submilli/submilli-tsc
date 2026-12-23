// result: 1 2 3 true true 2 2 1
import { C, D, Again, make, Level, Rank, "the K" as K, "a K" as L, "a level" as Step } from "@t/lib";
import type { "K type" as T, KType } from "@t/lib";

function main(): string {
  const c: C = new D();
  const d: D = make();
  const again: Again = c;
  const k: K = new L();
  const level: Level = Rank.Low;
  const step: Step = level;
  const t: T = k;
  const u: KType = t;
  return [c.read(), k.read(), step, k instanceof L, d instanceof Again, t.read(), u.read(), again.read()].join(" ");
}
