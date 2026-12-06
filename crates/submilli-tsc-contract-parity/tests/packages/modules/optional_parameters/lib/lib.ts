export function add(a: number, b: number = 10): number {
  return a + b;
}

export class Counter {
  label: string;
  constructor(label: string = "lib", start?: number) {
    this.label = label + (start === undefined ? "" : start);
  }
  bump(by: number = 1, tag?: string): string {
    return this.label + ":" + by + (tag === undefined ? "" : tag);
  }
  static make(label?: string): Counter {
    return new Counter(label);
  }
}

export class Quiet extends Counter {}

export interface Greeter {
  greet(name?: string): string;
}

export function greeter(): Greeter {
  return { greet: (name?: string): string => "hi " + (name ?? "you") };
}

export interface Formatter {
  format(x?: number, pad?: string): string;
  (value?: number): string;
}
