// throws: TypeError: m of o
// console: 1
// console: 9
// A failing run through INT-096's forms: a write by a type parameter's
// key of one name and an element of a union of a class's instance and a
// typed array by a numeric name run, then a method of a generic element
// whose constraint is an object type literal throws (I-470, I-479, I-405).
interface I {
  o: { m(): number };
}
class A {
  0 = 9;
}
function shrink<Q extends "length">(xs: number[], k: Q): number {
  xs[k] = 1;
  return xs.length;
}
function element(u: A | Uint8Array): number {
  return u[0];
}
function call<Q extends "o">(i: I, k: Q): number {
  return i[k].m();
}
function main(): number {
  console.log(String(shrink([1, 2, 3], "length")));
  console.log(String(element(new A())));
  return call(
    {
      o: {
        m: (): number => {
          throw new TypeError("m of o");
        },
      },
    },
    "o",
  );
}
