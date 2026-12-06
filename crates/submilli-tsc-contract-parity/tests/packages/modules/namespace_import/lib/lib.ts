import * as m from "./m";
import { Cell } from "./m";

class Big extends m.Cell {
  constructor() {
    super(100);
  }
}

export function total(): number {
  const f: (a: number, b: number) => number = m.add;
  const cell = new m.Cell(m.add(m.base, 2));
  const big: m.Cell = new Big();
  const sized: m.Sized = { size: f(1, 1) };
  if (!(big instanceof m.Cell)) return 1;
  if (m.Color.Green !== 1) return 2;
  if (m.Cell.made !== 2) return 3;
  if (m.double(sized.size) !== 4) return 4;
  if (m.hits !== 2) return 5;
  m.Cell.made = 10;
  Cell.made += 1;
  if (m.Cell.made !== 11) return 6;
  return cell.value;
}
