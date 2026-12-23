// result: a b only 1 7
import { D, Rank, first, low } from "@t/lib";
import type { C, Level } from "@t/lib";

function main(): string {
  const c: C = first();
  const d: D = new D();
  const level: Level = low();
  const rank: Rank = Rank.Low;
  return [c.read(), d.read(), d.only(), level, rank].join(" ");
}
