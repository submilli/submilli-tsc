export class Base {
  static count: number = 1;
  static label(): string {
    return "base";
  }
  static get twice(): number {
    return this.count * 2;
  }
}

export class Sub extends Base {}

export class Other extends Base {}

export function bump(): void {
  Sub.count = 5;
  Other.count = 7;
}
