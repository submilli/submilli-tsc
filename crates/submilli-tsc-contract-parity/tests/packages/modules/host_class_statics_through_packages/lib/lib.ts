import * as m from "./day";
import { Day } from "./day";

export { Day, Pattern } from "./day";

export function inside(): number {
  const make = m.Day.from;
  if (m.Day.from("2020-01-02").year !== 2020) return 1;
  if (Day.from("2020-01-02").month !== 1) return 2;
  if (make !== Temporal.PlainDate.from) return 3;
  if (m.Day["fromJson"]("2020-01-02").day !== 2) return 4;
  if (m.Pattern.escape("(") !== RegExp.escape("(")) return 5;
  return 0;
}
