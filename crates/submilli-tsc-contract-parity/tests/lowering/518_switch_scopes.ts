// result: 0
// The names of a `case` clause (INT-055, D-367): a `let` and a `const` of
// a clause, read in it, of a name another clause declares in a block of
// its own; a function a clause declares, called before its declaration in
// the clause; a closure of a clause that reads the clause's locals and is
// called later; an enum of a clause read in it; a `const enum` of a
// clause read in another, whose members are their values anywhere; a type
// a clause declares, a type in the body of a clause's function, in a
// closure in a label and in a closure in the discriminant.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
const enum Level {
  Low = 1,
  High = 2,
}
function locals(k: number): number {
  switch (k) {
    case 1:
      let a = 10;
      const b = 5;
      a += b;
      return a;
    case 2: {
      const a = 20;
      return a;
    }
    default:
      return 0;
  }
}
function hoisted(k: number): number {
  switch (k) {
    case 1:
      return twice(4);
      function twice(n: number): number {
        return n * 2;
      }
    default:
      return -1;
  }
}
function closures(k: number): () => number {
  switch (k) {
    case 1:
      let count = 0;
      const bump = (): number => {
        count++;
        return count;
      };
      bump();
      return bump;
    default:
      return () => -1;
  }
}
function enums(k: number): number {
  switch (k) {
    case 1:
      enum Local {
        X = 3,
        Y,
      }
      return Local.Y;
    default:
      return 0;
  }
}
function constEnums(k: number): number {
  switch (k) {
    case 1:
      const enum Inner {
        P = 7,
      }
      return Inner.P;
    case 2:
      return Inner.P + Level.High;
    default:
      return Level.Low;
  }
}
function types(k: number): string {
  switch (k) {
    case 1:
      type Pair = { left: string; right: string };
      const pair: Pair = { left: "l", right: "r" };
      return pair.left + pair.right;
    default:
      return "";
  }
}
function typesInClosures(k: number): number {
  switch (((): number => {
    type R = { c: number };
    const r: R = { c: k };
    return r.c;
  })()) {
    case 1:
      function g(): number {
        type P = { a: number };
        const p: P = { a: 4 };
        return p.a;
      }
      return g();
    case ((): number => {
      type Q = { b: number };
      const q: Q = { b: 2 };
      return q.b;
    })():
      return 20;
    default:
      return 0;
  }
}
function main(): number {
  check(locals(1) === 15 && locals(2) === 20 && locals(3) === 0, 1);
  check(hoisted(1) === 8 && hoisted(2) === -1, 2);
  const f = closures(1);
  check(f() === 2 && f() === 3 && closures(2)() === -1, 3);
  check(enums(1) === 4 && enums(2) === 0, 4);
  check(constEnums(1) === 7 && constEnums(2) === 9 && constEnums(3) === 1, 5);
  check(types(1) === "lr" && types(2) === "", 6);
  check(typesInClosures(1) === 4 && typesInClosures(2) === 20, 7);
  check(typesInClosures(3) === 0, 8);
  return failed;
}
