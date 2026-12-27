let stored: number = 4;

class Hidden {
  static s: number = 1;

  static tag: string = "h";

  protected static prot(): string {
    return `p${this.tag}`;
  }

  static get half(): number {
    return stored;
  }

  private static set half(v: number) {
    stored = v;
  }

  static reset(): void {
    Hidden.half = 6;
  }
}

export class Shown extends Hidden {}

export class Seen {
  static tag: string = "s";

  static plain(): string {
    return "plain";
  }

  static me(): string {
    return this.tag;
  }
}

class Between extends Seen {
  static override tag: string = "b";
}

export class Last extends Between {}

export class Top {
  static label: string | undefined = "top";

  protected static count: number = 1;

  static get level(): number {
    return stored;
  }

  static set level(v: number) {
    stored = v;
  }
}

export class Upper extends Top {}

class Middle extends Upper {
  static {
    this.label = "middle";
  }
}

export class Lower extends Middle {
  static put(): void {
    this.count = 7;
    this.label += "!";
  }
}

class Again extends Top {
  static override label: string | undefined = "again";
}

export class Under extends Again {}
