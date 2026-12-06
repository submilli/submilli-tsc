import { Base } from "@test/base";

class Between extends Base {}

export class Mine extends Between {
  get g(): number {
    return super.g + 1;
  }

  set g(n: number) {
    super.g = n + 1;
  }

  bump(): number {
    super["g"] += 1;
    return this.v;
  }
}

export function go(): string {
  const m = new Mine();
  const first = m.g;
  m.g = 4;
  const second = m.g;
  const bumped = m.bump();
  return `${first} ${second} ${bumped}`;
}
