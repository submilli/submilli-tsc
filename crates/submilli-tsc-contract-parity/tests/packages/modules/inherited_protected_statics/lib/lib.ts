let stored: number = 1;

export class Base {
  protected static pf: number = 2;

  static label: string | undefined = "a";

  protected static readonly fixed: number = 8;

  protected static prot(): string {
    return "p";
  }

  protected static tagged(): string {
    return `t${this.pf}`;
  }

  static get g(): number {
    return stored;
  }

  protected static set g(v: number) {
    stored = v;
  }

  static get h(): number {
    return stored * 10;
  }

  private static set h(v: number) {
    stored = v;
  }

  static reset(): void {
    Base.h = 4;
  }
}

export class Sub extends Base {}

export class Low extends Sub {}
