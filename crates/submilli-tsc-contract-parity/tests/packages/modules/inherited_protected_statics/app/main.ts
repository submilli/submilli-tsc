// result: a 1 none none a p t9 t10 t2 9 10 2 5 8 p p 3 10 10 40 40
import { Base, Low, Sub } from "@test/base";

class Sibling extends Base {
  static use(): string {
    Sub["pf"] = 9;
    Low.pf += 1;
    Sub.g = 5;
    return `${Sub.prot()} ${Sub.tagged()} ${Low.tagged()} ${Base.tagged()} ${Sub.pf} ${Low.pf} ${Base.pf} ${Sub.g} ${Low.fixed}`;
  }
}

class Below extends Low {
  static use(): string {
    this.pf = 1;
    super.pf = 3;
    return `${this.prot()} ${super.prot()} ${this.pf} ${super.pf} ${Low.pf}`;
  }
}

function size(label: string): number {
  return label.length;
}

function main(): string {
  const before = `${Sub.label ?? "none"} ${size(Low.label ?? "four")}`;
  Sub.label = undefined;
  const after = `${Sub.label ?? "none"} ${Low.label ?? "none"} ${Base.label ?? "none"}`;
  const used = `${Sibling.use()} ${Below.use()}`;
  Sub.reset();
  return `${before} ${after} ${used} ${Sub.h} ${Low.h}`;
}
