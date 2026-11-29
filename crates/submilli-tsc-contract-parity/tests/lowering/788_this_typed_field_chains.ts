// result: 0
// A field typed by its class's `this` read through `?.` (INT-090, I-451):
// absent and present, twice along the chain, called, by a key, held in a
// local, of a subclass and of a generic class.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
class C {
  v = 1;
  p: this | undefined = undefined;
  q: this | null = null;
  f(): number {
    return this.v;
  }
  read(): number {
    return this.p?.v ?? 3;
  }
  twice(): number {
    return this.p?.p?.v ?? 3;
  }
  called(): number {
    return this.p?.f() ?? 3;
  }
  keyed(): number {
    return this.p?.["v"] ?? 3;
  }
  held(): number {
    const q = this.q;
    return q?.v ?? 3;
  }
}
class D extends C {
  v = 5;
}
class G<T> {
  v = 1;
  t: T[] = [];
  p: this | undefined = undefined;
  read(): number {
    return this.p?.v ?? 3;
  }
}
function main(): number {
  const c = new C();
  check(c.read() === 3 && c.twice() === 3 && c.called() === 3, 1);
  check(c.keyed() === 3 && c.held() === 3, 2);
  c.p = c;
  c.q = c;
  check(c.read() === 1 && c.twice() === 1 && c.called() === 1, 3);
  check(c.keyed() === 1 && c.held() === 1, 4);
  const d = new D();
  d.p = d;
  check(d.read() === 5 && d.twice() === 5 && d.called() === 5, 5);
  const g = new G<string>();
  check(g.read() === 3, 6);
  g.p = g;
  check(g.read() === 1, 7);
  return failed;
}
