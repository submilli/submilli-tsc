import { Base } from "@test/base";

export class Mine extends Base {
  static bump(): void {
    this.count += 10;
  }

  static viaSuper(): number {
    return super.count;
  }
}

export function go(): string {
  const before = Mine.viaSuper();
  Mine.count = 3;
  Mine.bump();
  return `${before} ${Mine.count} ${Base.count}`;
}
