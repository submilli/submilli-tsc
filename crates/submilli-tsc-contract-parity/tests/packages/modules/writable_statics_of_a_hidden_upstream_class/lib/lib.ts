export type Mode = "on" | "off";

class Base {
  static s: string = "a";

  static count: number = 1;

  static mode: Mode = "on";

  static list: number[] = [1, 2];

  private static hidden: number = 5;

  static total(): number {
    return Base.count + Base.hidden;
  }
}

class Between extends Base {
  static count: number = 10;
}

export class Sub extends Base {}

export class Low extends Between {}

export class Shown {
  static text: string = "t";
}

export class Below extends Shown {}

export function reset(): void {
  Base.s = "r";
  Between.count = 20;
}

export function show(text: string): void {
  Shown.text = text;
}
