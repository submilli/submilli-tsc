// result: 0
// Two classes whose fields hold each other's instances, both implementing
// an interface, and `instanceof` of a value of the type `object`
// (INT-024, D-414).
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
interface Named { name: string }
class A implements Named {
  name = "a";
  partner: B | null = null;
  link(b: B): void { this.partner = b; b.partner = this; }
}
class B implements Named {
  name = "b";
  partner: A | null = null;
}
function names(xs: Named[]): string { return xs.map((x) => x.name).join(""); }
function main(): number {
  const a = new A();
  const b = new B();
  a.link(b);
  check(a.partner === b && b.partner === a, 1);
  check(names([a, b]) === "ab", 2);
  check(a.partner !== null && a.partner.name === "b", 3);
  const o: object = a;
  check(o instanceof A && !(o instanceof B), 4);
  return failed;
}
