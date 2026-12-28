export class Base {
  static count: number = 1;
}

export class Sub extends Base {
  static label: string = "own";

  name(): string {
    return "sub";
  }
}
