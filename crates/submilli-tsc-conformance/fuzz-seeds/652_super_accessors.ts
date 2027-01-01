// result: 10|1|7|6|8|5,6,7|4|9|11|1101|ok
// `super.x` of a base's accessor (INT-070, CD-021): read, written, a
// compound, an update, a logical write, a value used, a pattern's and a
// loop's target, the call of a getter's function, a read in an arrow
// function and through a class between: each the base's getter or setter
// run on the instance, never the override.
class B {
  v = 1;
  log: number[] = [];
  get x(): number {
    return this.v;
  }
  set x(n: number) {
    this.v = n;
    this.log.push(n);
  }
  get f(): (n: number) => number {
    return (n) => n + this.v;
  }
  get maybe(): number | undefined {
    return this.v > 100 ? this.v : undefined;
  }
  set maybe(n: number | undefined) {
    this.v = n ?? 0;
  }
}
class D extends B {
  override get x(): number {
    return super.x * 10;
  }
  override set x(n: number) {
    super.x = n + 1;
  }
  read(): number {
    return super.x;
  }
  assigned(n: number): number {
    const a = (super.x = n);
    return a;
  }
  compound(): number {
    super.x += 3;
    const before = super.x++;
    return before + super.x;
  }
  patterns(): string {
    this.log = [];
    [super.x] = [5];
    ({ a: super.x } = { a: 6 });
    for (super.x of [7]) {
    }
    return this.log.join(",");
  }
  logical(): number {
    super.maybe ??= 4;
    return super.x;
  }
  called(): number {
    return super.f(8);
  }
  arrow(): () => number {
    return () => super.x;
  }
}
class A2 {
  get x(): number {
    return 1;
  }
}
class M2 extends A2 {}
class C2 extends M2 {
  override get x(): number {
    return super.x + 100;
  }
}
class D2 extends C2 {
  override get x(): number {
    return super.x + 1000;
  }
}
function main(): string {
  const d = new D();
  const parts: string[] = [];
  parts.push(String(d.x));
  parts.push(String(d.read()));
  parts.push(String(d.assigned(7)));
  d.v = 1;
  parts.push(String(d.compound() - 3));
  parts.push(String(d.v + 3));
  parts.push(d.patterns());
  parts.push(String(d.logical()));
  parts.push(String(d.called() - d.v + 1));
  d.v = 11;
  parts.push(String(d.arrow()()));
  parts.push(String(new D2().x));
  parts.push(d.log.length === 3 ? "ok" : "bad");
  return parts.join("|");
}
