// result: 0
// `this` types as a subclass's instance makes them (INT-063): a base's
// method that returns `this`, called on a subclass's instance and chained
// into the subclass's own method; a parameter of the type `this`; an
// array of `this`; a subclass's override that returns `this`.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
class Builder {
  parts: string[] = [];
  add(p: string): this {
    this.parts.push(p);
    return this;
  }
  same(other: this): boolean {
    return other.parts.length === this.parts.length;
  }
  pair(): this[] {
    return [this, this];
  }
  build(): string {
    return this.parts.join(",");
  }
}
class Html extends Builder {
  tags = 0;
  tag(t: string): this {
    this.tags += 1;
    return this.add("<" + t + ">");
  }
  add(p: string): this {
    return super.add(p.toUpperCase());
  }
}
function main(): number {
  const h = new Html().add("a").tag("b").add("c");
  check(h.build() === "A,<B>,C", 1);
  check(h.tags === 1, 2);
  const other = new Html().tag("x").add("y").add("z");
  check(h.same(other), 3);
  const both = h.pair();
  check(both.length === 2 && both[0].tags === 1, 4);
  const b = new Builder().add("q");
  check(b.build() === "q", 5);
  return failed;
}
