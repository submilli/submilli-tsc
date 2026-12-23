export class C {
  static count: number = 1;
  size: number = 5;

  static s(): number {
    return 1;
  }

  m(): string {
    return "C.prototype.m";
  }
}

export function a(): number {
  return 1;
}

function f(): string {
  return "f";
}

function g(n: number): number {
  return n * 2;
}

function method(): string {
  return "C#m";
}

function count(): number {
  return 20;
}

let written: number = 6;

export function write(n: number): void {
  written = n;
}

const escaped: number = 7;

interface Point {
  x: number;
}

class Box<T> {
  static made: number = 0;
  value: T;

  constructor(value: T) {
    this.value = value;
    Box.made = Box.made + 1;
  }

  static of(n: number): Box<number> {
    return new Box<number>(n);
  }
}

enum Level {
  Low = 3,
  High = 4,
}

type Id = string;

// Each is the lowering's own name's text: the function of an intrinsic
// read as a value, and the exported one.
function mine(condition: boolean): string {
  return condition ? "mine" : "";
}

export function asserted(): number {
  const check: (condition: boolean, message?: string) => void = assert;
  check(true, "fails");
  return 8;
}

export {
  f as "C#static#s",
  count as "C#static#count",
  method as "C#m",
  g as "a#<closure>",
  written as "x#y",
  escaped as "x%23y",
  Point as "I#J",
  Box as "K#L",
  Level as "E#F",
  Id as "A#B",
  mine as "#assert",
};
export * from "./star";
