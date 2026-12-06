// result: 0
import { Shape, Slot, Tally, Unit, isSet, isTally, mapClass } from "@test/shapes";

let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}

class Square extends Shape {
  side: number = 3;
  label: string = "square";
  area = (): number => this.side * this.side;
}

class Circle extends Shape {
  constructor(public label: string, public area: () => number) {
    super();
  }
}

class Named extends Shape {
  text: string = "named";
  area(): number {
    return 2;
  }
  get label(): string {
    return this.text;
  }
  set label(text: string) {
    this.text = text + "!";
  }
  twice(): number {
    return super.same<number>(this.area()) * 2;
  }
  inferred(): string {
    return super.same("s");
  }
  bad(): string {
    return super.cast<string>(5);
  }
}

class Local extends Tally {
  tag: string = "local";
  override bump(key: string): number {
    return super.bump(key.toUpperCase());
  }
  override get size(): number {
    return super.size + 1000;
  }
}

// A field that implements a package's abstract accessor at a narrower
// type is checked where it is read (O-163, D-736): check 18 states
// Submilli's `TypeError`, where JavaScript reads the `null`.
class Kept extends Slot {
  held: string = "k";
}

function main(): number {
  check(new Unit().describe() === "unit:1", 1);
  const square = new Square();
  check(square.describe() === "square:9", 2);
  square.label = "s";
  check(square.describe() === "s:9", 3);
  const circle: Shape = new Circle("c", () => 7);
  check(circle.describe() === "c:7", 4);
  const named = new Named();
  named.label = "n";
  check(named.describe() === "n!:2", 5);
  check(named.twice() === 4 && named.inferred() === "s", 6);
  let threw = false;
  try {
    named.bad();
  } catch (e) {
    threw = e instanceof TypeError;
  }
  check(threw, 7);
  check(square instanceof Shape && !(square instanceof Unit), 8);
  const tally = new Tally();
  check(tally.bump("a") === 1 && tally.bump("a") === 2, 9);
  check(tally.size === 101 && tally.bumps === 2, 10);
  const local = new Local();
  local.bump("b");
  check(local.get("B") === 1 && local.size === 1101, 11);
  check(isTally(local) && isTally(tally) && !isTally(new Map<string, number>()), 12);
  check(local instanceof Tally && local instanceof Map, 13);
  check(isSet(new Set<number>()) && !isSet(local), 14);
  check(mapClass === Map && typeof mapClass === "function", 15);
  const base: Map<string, number> = local;
  check(base.size === 1101, 16);
  const kept = new Kept();
  check(kept.held === "k", 17);
  kept.clear();
  let checked = false;
  try {
    kept.held;
  } catch (e) {
    checked = e instanceof TypeError;
  }
  check(checked, 18);
  return failed;
}
