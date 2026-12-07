// result: 0
import { Counter } from "@test/counters";

let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}

class Doubled extends Counter {
  #count = 100;
  override accessor step = 2;
  own(): number {
    return this.#count;
  }
  static mine(o: object): boolean {
    return #count in o;
  }
}

function main(): number {
  const plain = new Counter();
  check(plain.tick() === 1 && plain.tick() === 2 && plain.count === 2, 1);
  const doubled = new Doubled();
  check(doubled.tick() === 2 && doubled.count === 2, 2);
  check(doubled.own() === 100, 3);
  doubled.step = 5;
  check(doubled.tick() === 7, 4);
  check(Counter.made() === 2, 5);
  check(Counter.owns(doubled) && Counter.owns(plain) && !Counter.owns({}), 6);
  check(Doubled.mine(doubled) && !Doubled.mine(plain), 7);
  return failed;
}
