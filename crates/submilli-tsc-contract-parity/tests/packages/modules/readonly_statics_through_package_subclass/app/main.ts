// result: 5 t 5 5 t
import { Mid } from "@test/mid";

class Mine extends Mid {
  static f(): string {
    return `${Mine.fixed} ${super.fixed} ${this.tag}`;
  }
}

function main(): string {
  return `${Mid.fixed} ${Mid["tag"]} ${Mine.f()}`;
}
