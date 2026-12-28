import { Sub } from "@test/base";

export class Mid extends Sub {
  static keys(): string {
    return `${Sub.key}${this.key}${super.key}`;
  }
}

export function raise(): void {
  Sub.count += 100;
}
