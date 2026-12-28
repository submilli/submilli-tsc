// result: 7 8 1 5 16 base | 3 1 7 1 5 base
import { Other, Sub } from "../src/shapes";

class Probe extends Other {
  static use(): string {
    this.count = 7;
    this.step = 8;
    Other.step = 5;
    return `${this.count} ${this.step} ${super.count} ${super.step} ${this.twice(this.step)} ${super.label()}`;
  }
}

function main(): string {
  Sub.count = 3;
  const used = Probe.use();
  return `${used} | ${Sub.count} ${Other.count} ${Probe.count} ${Other.read()} ${Probe.label()}`;
}
