export class Base {
  protected static count: number = 1;

  protected static label(): string {
    return `base${this.count}`;
  }
}

export class Sub extends Base {}
