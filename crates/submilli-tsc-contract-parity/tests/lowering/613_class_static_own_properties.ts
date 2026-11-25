// result: 0
// A static field written through a subclass that inherits it (INT-067,
// D-428): JavaScript gives the subclass an own property, which it and a
// subclass of it of none of its own read from then on, while the base
// keeps its own and a sibling reads the base's; before the write the
// subclass reads the base's, whatever it holds then. Through the
// subclass's name and its static block's and field initializer's `this`,
// by `=`, a compound write, `++`, as a value and by a key of several
// names.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
class B {
  static s: number = 1;
  static label: string | undefined = undefined;
}
class D extends B {
  static {
    this.s = 20;
  }
}
class E extends D {}
class F extends B {
  static t: number = (F.s = 30);
}
class G extends B {}
class H extends G {}
class K extends B {}
function write(k: "s" | "label", v: number): void {
  if (k === "s") {
    K[k] = v;
  } else {
    K[k] = String(v);
  }
}
function main(): number {
  check(B.s === 1 && D.s === 20 && E.s === 20 && F.s === 30 && F.t === 30, 1);
  check(G.s === 1 && H.s === 1, 2);
  E.s++;
  D.s -= 1;
  check(B.s === 1 && D.s === 19 && E.s === 21, 3);
  const x = (E.s = 100);
  check(x === 100 && E.s === 100 && D.s === 19, 4);
  B.s = 7;
  check(B.s === 7 && D.s === 19 && F.s === 30 && G.s === 7 && H.s === 7, 5);
  H.s = 8;
  check(G.s === 7 && H.s === 8 && B.s === 7, 6);
  D.label = "d";
  check(B.label === undefined && D.label === "d" && E.label === "d", 7);
  E.label ??= "e";
  check(E.label === "d", 8);
  G.label ??= "g";
  check(G.label === "g" && B.label === undefined, 9);
  write("s", 40);
  write("label", 41);
  check(K.s === 40 && K.label === "41" && B.s === 7 && B.label === undefined, 10);
  return failed;
}
