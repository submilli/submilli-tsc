import { Sub } from "@test/base";

export { Low } from "@test/base";

export class Mid extends Sub {
  static both(): string {
    return `${Sub.s}${this.s}${super.s}`;
  }
}

export function raise(): void {
  Sub.count += 100;
}
