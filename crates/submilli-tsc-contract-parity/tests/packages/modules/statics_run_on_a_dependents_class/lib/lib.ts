let stored: number = 1;

export class Base {
  static label: string = "base";

  static plain(x: number = 1, ...rest: number[]): string {
    return `${x}${rest.length}`;
  }

  static is(x: unknown): x is string {
    return typeof x === "string";
  }

  static of<T>(x: T): T[] {
    return [x];
  }

  static get count(): number {
    return stored;
  }

  static set count(v: number) {
    stored = v;
  }

  static get mixed(): number {
    return stored * 2;
  }

  static set mixed(v: number) {
    this.label = `m${v}`;
  }

  static mine(): string {
    return "I am " + this.label;
  }
}
