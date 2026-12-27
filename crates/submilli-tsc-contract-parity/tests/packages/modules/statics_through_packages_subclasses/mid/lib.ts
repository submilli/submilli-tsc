import { Second } from "@test/base";

export class Third extends Second {
  static put(v: number): void {
    this.s = v;
  }
}

export class Fourth extends Third {}
