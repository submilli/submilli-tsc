let stored: number = 1;

class Base {
  static readonly fixed: number = 5;

  static plain(): string {
    return "plain";
  }

  protected static prot(): string {
    return "prot";
  }

  static get level(): number {
    return stored;
  }

  protected static set level(v: number) {
    stored = v;
  }
}

class Between extends Base {}

export class Near extends Base {}

export class Far extends Between {}

export type { Base };
