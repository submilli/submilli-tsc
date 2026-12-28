// result: 0
import { Day, inside, Pattern } from "@test/days";
import * as days from "@test/days";

class Mine extends Day {
  static here(text: string): number {
    return this.from(text).year + super.from(text).month;
  }
}

function main(): number {
  if (inside() !== 0) return 10 + inside();
  if (Day.from("2020-01-02").year !== 2020) return 1;
  if (Day.from !== Temporal.PlainDate.from) return 2;
  if (Pattern.escape("(") !== RegExp.escape("(")) return 3;
  if (Mine.from("2020-01-02").day !== 2) return 4;
  if (Mine.here("2020-01-02") !== 2021) return 5;
  if (days.Day.from("2020-01-02").day !== 2) return 6;
  if (Mine.compare("2020-01-02", "2020-01-03") !== -1) return 7;
  if (Day.parsed("2020-01-02") !== 2) return 8;
  return 0;
}
