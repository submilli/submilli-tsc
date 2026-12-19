// result: 21 51 51 40
import { Base } from "@test/base";
import { go } from "@test/mid";

class Local extends Base {
  get g(): number {
    return super.g * 2;
  }

  // (PRF-020, D-933) a setter beside the getter, which nothing calls: a
  // getter alone over the base's writable accessor is rejected
  // (`readonly-member-view`).
  set g(n: number) {
    super.g = n;
  }
}

function main(): string {
  return `${go()} ${new Local().g}`;
}
