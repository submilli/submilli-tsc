// result: low high high
import { Level as Lib } from "@t/lib";
import { Level } from "@t/geo";
import { Rank, high } from "../src/src/m";

function name(l: Lib): string {
  switch (l) {
    case Level.Low:
      return "low";
    case Rank.High:
      return "high";
  }
}

function main(): string {
  return [name(Level.Low), name(Rank.High), name(high())].join(" ");
}
