// result: 10 30 41 60 22 true 11 3 21 7 I am base base kid
import { Base } from "@test/base";

class Mine extends Base {
  static again(): string {
    return `${this.plain(3)} ${super.plain(4, 5)} ${Mine["plain"](6)}`;
  }

  static bump(): number {
    this.count += 2;
    super.count += 3;
    Mine["count"]++;
    return this.count + super.mixed;
  }
}

class Kid extends Mine {}

function main(): string {
  const plain = Mine.plain;
  const same = plain === Base.plain;
  const through = [7, 8].map((x) => Kid.of(x).length).join("");
  const x: unknown = "abc";
  const length = Kid.is(x) ? x.length : 0;
  const parts = [Mine.plain(), Kid.again(), plain(2, 0, 0), same, through, length, Kid.bump()];
  Kid.label = "kid";
  return `${parts.join(" ")} ${Base.count} ${Base.mine()} ${Mine.label} ${Kid.label}`;
}
