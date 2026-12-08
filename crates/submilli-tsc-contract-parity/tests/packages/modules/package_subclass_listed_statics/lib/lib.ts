import { Hidden } from "./hidden";

export class Base extends Hidden {
  static count: number = 1;
  static readonly fixed: number = 5;
  static override tag: string = "base-tag";

  static label(): string {
    return "base";
  }

  static describe(): string {
    return "I am " + this.label();
  }

  static plain(): number {
    return 7;
  }

  static get shown(): string {
    return "shown:" + this.label();
  }

  static set shown(v: string) {
    lastShown = v + ":" + this.label();
  }

  static get fixedPlus(): number {
    return Base.fixed + 1;
  }
}

let lastShown: string = "";

export function shownLast(): string {
  return lastShown;
}

export class Sub extends Base {
  static override label(): string {
    return "sub";
  }
}

export function bumpSub(): number {
  Sub.count += 10;
  return Sub.count;
}
