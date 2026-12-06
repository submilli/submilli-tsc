// result: 21 51 51 40
import { Base } from "@test/base";
import { go } from "@test/mid";

class Local extends Base {
  get g(): number {
    return super.g * 2;
  }
}

function main(): string {
  return `${go()} ${new Local().g}`;
}
