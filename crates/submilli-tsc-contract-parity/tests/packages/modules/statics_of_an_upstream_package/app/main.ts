// result: 1 1 1 1 1 | 2 2 2 2 2 | 2 2 3 2 50 | 2 112 3 111 50 | l undefined undefined | 7 2 | kkk mkkk
import { Base, Low, Sub } from "@test/base";
import { Mid, raise } from "@test/mid";

class Mine extends Low {
  static use(): string {
    this.key = "m";
    return `${this.key}${super.key}${Low.key}${Base.key}`;
  }
}

function counts(): string {
  return `${Base.count} ${Sub.count} ${Low.count} ${Mid.count} ${Mine.count}`;
}

function main(): string {
  const before = counts();
  Base.count = 2;
  const through = counts();
  Low.count++;
  Mine.count = 50;
  const below = counts();
  Sub.bump();
  raise();
  Mid.count -= 1;
  Low.label = undefined;
  return `${before} | ${through} | ${below} | ${counts()} | ${Sub.label} ${Low.label} ${Mine.label} | ${Sub.fixed} ${Low.plain()} | ${Mid.keys()} ${Mine.use()}`;
}
