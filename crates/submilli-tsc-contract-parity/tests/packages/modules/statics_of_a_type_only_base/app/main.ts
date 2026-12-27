// result: plain prot 5 3 | plain prot 5 4 | plain prot 8 | plain
import { Near } from "@test/base";
import { Low } from "@test/next";

class Mine extends Near {
  static all(): string {
    super.level++;
    return `${super["plain"]()} ${(() => super.prot())()} ${this.fixed} ${super.level}`;
  }
}

class Lowest extends Low {
  static own(): string {
    super.level = 8;
    return `${this.plain()} ${Low.prot()} ${Lowest.level}`;
  }
}

function main(): string {
  return `${Low.all()} | ${Mine.all()} | ${Lowest.own()} | ${Low.plain()}`;
}
