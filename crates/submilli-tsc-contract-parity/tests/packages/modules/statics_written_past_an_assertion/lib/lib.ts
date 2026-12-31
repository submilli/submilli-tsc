export class Settings {
  static level: number = 1;

  static setNamed(v: string): void {
    Settings.level = v.length;
  }
}

export class Base {
  static t: string = "bt";

  static setShown(v: string): void {
    Base.t = v;
  }
}

export class Unwidened {
  static count: number = 1;
}


export class Counter {
  static count: number = 0;
  static readonly LIMIT: number = 10;

  static read(): number {
    return Counter.count;
  }
}

export class SubCounter extends Counter {}

export function readSub(): number {
  return SubCounter.count;
}
