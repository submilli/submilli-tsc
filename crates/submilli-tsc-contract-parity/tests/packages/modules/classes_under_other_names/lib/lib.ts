export enum Level {
  Low = 1,
  High = 2,
}

// `ALevel` is before `Level` in the order of names.
export { Level as ALevel };

export function next(l: Level): Level {
  return l === Level.Low ? Level.High : Level.Low;
}

export function high(): Level.High {
  return Level.High;
}

class Base {
  protected v: number = 3;

  get(): number {
    return this.v;
  }

  static make(): Base {
    return new Base();
  }
}

class Sub extends Base {
  up(other: Base): number {
    return this.v + other.get();
  }
}

export { Base as B1, Base as "B#2", Sub as S1 };

// Each class under the other's name.
class A {
  private n: string = "A";

  read(): string {
    return this.n;
  }
}

class B {
  private n: string = "B";

  read(): string {
    return this.n;
  }

  a(): A {
    return new A();
  }
}

export { A as B, B as A };

class G<T> {
  private v: T;

  constructor(v: T) {
    this.v = v;
  }

  get(): T {
    return this.v;
  }

  same(): G<T> {
    return this;
  }
}

export { G as H, G as I };

// A type parameter of the class's name, and of its key.
export function under<H>(x: H, g: G<number>): G<number> {
  return g;
}

export interface Holder<H> {
  x: H;
  g: G<H>;
}
