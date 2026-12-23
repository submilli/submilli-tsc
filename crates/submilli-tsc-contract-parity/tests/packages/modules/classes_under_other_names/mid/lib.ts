import { S1, B1 } from "@t/lib";

class Low extends S1 {
  get(): number {
    return this.v * 10;
  }
}

export { Low as L };

export function mk(): B1 {
  return new Low();
}
