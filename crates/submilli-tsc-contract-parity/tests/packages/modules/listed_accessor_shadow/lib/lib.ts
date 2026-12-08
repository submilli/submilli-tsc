class A {
  static x: number = 1;
}

export class B extends A {
  static get x(): number {
    return 2;
  }

  static set x(v: number) {
    log = log + "set" + v;
  }

  static w(): void {
    super.x = 3;
  }
}

let log: string = "";

export function logged(): string {
  return log;
}

export class C extends B {}
