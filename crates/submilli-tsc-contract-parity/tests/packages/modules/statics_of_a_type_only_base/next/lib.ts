import { Far } from "@test/base";

export class Low extends Far {
  static all(): string {
    super.level += 2;
    return `${super.plain()} ${super.prot()} ${super.fixed} ${super.level}`;
  }
}
