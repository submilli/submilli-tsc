// result: low high 4
import { Level } from "@t/a";
import { Rank, twice } from "@t/b";

function name(l: Level): string {
  switch (l) {
    case Rank.Low:
      return "low";
    case Level.High:
      return "high";
  }
}

function main(): string {
  return [name(Rank.Low), name(Level.High), twice(Level.High)].join(" ");
}
