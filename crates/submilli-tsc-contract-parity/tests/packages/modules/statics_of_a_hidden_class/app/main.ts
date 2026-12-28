// result: alike | nttt ntt!t | 1 1 1 1 5 3 2 | 20 1 9 20 5 3 2 | 20t 9t 1t | tn | AGAINO wov o 01
import { A, B, Low, Top, Under } from "@test/base";
import { Far } from "@test/far";

class Mine extends A {
  static use(): string {
    return `${A.name1()}${B.tag}${this.tag}${super.tag}`;
  }

  static retag(): void {
    this.tag = "m";
    super.tag += "!";
  }
}

class Deeper extends Low {}

class Leaf extends Far {}

class Over extends Under {
  static read(): string {
    return super.key.toUpperCase() + super.open.toUpperCase();
  }

  static write(): string {
    super.key = "w";
    this.open = "v";
    return `${this.key}${super.open}${this.open}`;
  }
}

type Alike = typeof Low extends typeof A ? "alike" : "apart";

function counts(): string {
  return `${A.count} ${B.count} ${Low.count} ${Far.count} ${Mine.count} ${Deeper.count} ${Leaf.count}`;
}

function main(): string {
  const alike: Alike = "alike";
  const before = Mine.use();
  Mine.retag();
  Mine.count = 5;
  Deeper.count += 2;
  Leaf.count++;
  const first = counts();
  Low.count = 9;
  A.count = 20;
  return `${alike} | ${before} ${Mine.use()} | ${first} | ${counts()} | ${A.own()} ${Low.own()} ${B.own()} | ${Far.tags()} | ${Over.read()} ${Over.write()} ${Under.open} ${Top.seen()}`;
}
