import { A } from "@test/base";

export class Far extends A {
  static tags(): string {
    return `${this.tag}${super.name1()}`;
  }
}
