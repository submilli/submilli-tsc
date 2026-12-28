export class Base {
  static count: number = 1;

  static label: string | undefined = "l";

  static key: string = "k";

  static readonly fixed: number = 7;

  static plain(): number {
    return Base.count;
  }
}

export class Sub extends Base {
  static bump(): void {
    Sub.count = Sub.count + 10;
  }
}

export class Low extends Sub {}
