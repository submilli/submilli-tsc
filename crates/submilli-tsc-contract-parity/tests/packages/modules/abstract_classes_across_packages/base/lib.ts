export abstract class Base {
  abstract area(): number;
  describe(): string {
    return `area ${this.area()}`;
  }
}

// Declared abstract, and leaves no member open.
export abstract class Unit extends Base {
  area(): number {
    return 1;
  }
}

// Declared abstract, of concrete members alone.
export abstract class Named {
  static made: number = 0;
  static count(): number {
    return Named.made;
  }
  name: string;
  constructor(name: string) {
    this.name = name;
    Named.made = Named.made + 1;
  }
  greet(): string {
    return `hello ${this.name}`;
  }
}

// Declared abstract, of no member.
export abstract class Empty {}

class Hidden extends Named {}

export function hidden(): Named {
  return new Hidden("hidden");
}
