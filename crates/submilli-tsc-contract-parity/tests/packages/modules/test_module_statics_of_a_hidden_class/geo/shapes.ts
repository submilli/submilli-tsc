class Base {
  static count: number = 1;
  protected static step: number = 2;

  static label(): string {
    return "base";
  }

  protected static twice(n: number): number {
    return n * 2;
  }
}

export class Sub extends Base {}

export class Other extends Base {
  static read(): string {
    return `${this.count} ${this.step}`;
  }
}
