class Hidden {
  static count: number = 1;

  protected static tag: string = "t";

  protected static name1(): string {
    return "n";
  }

  static own(): string {
    return `${this.count}${this.tag}`;
  }
}

export class A extends Hidden {}

export class B extends Hidden {
  protected static override name1(): string {
    return "b";
  }
}

export class Low extends A {}

export class Top {
  protected static key: string | number = 0;

  static open: string | number = 1;

  static seen(): string {
    return String(Top.key) + String(Top.open);
  }
}

class Again extends Top {
  protected static override key: string = "again";

  static override open: string = "o";
}

export class Under extends Again {}
