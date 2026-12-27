// result: 5 base5 1 base1
import { Base, Sub } from "../src/shapes";

class Probe extends Base {
  static use(): string {
    Sub.count = 5;
    return `${Sub.count} ${Sub.label()} ${this.count} ${Base.label()}`;
  }
}

function main(): string {
  return Probe.use();
}
