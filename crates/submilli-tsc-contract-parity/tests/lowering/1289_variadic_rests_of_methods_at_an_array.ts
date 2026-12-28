// result: 0
// A variadic tuple as the rest of a method, an interface's method, a call
// signature, a function type and a constructor, called at an array: the
// call packs its arguments by the declaration's tuple, as a function's does
// (INT-126, I-586, D-1348).
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}

type Any = readonly unknown[];

function text(all: Any): string {
  return all.map((x) => String(x)).join(",");
}

class Log {
  tag: string;
  constructor(tag: string) {
    this.tag = tag;
  }
  add<A extends Any>(...a: [string, ...A]): string {
    return this.tag + a.length + ":" + text(a);
  }
  ends<A extends Any>(...a: [string, ...A, boolean]): string {
    return this.tag + a.length + ":" + text(a);
  }
  #own<A extends Any>(...a: [string, ...A]): string {
    return this.tag + "#" + text(a);
  }
  own(xs: number[]): string {
    return this.#own("p", ...xs) + this.#own<number[]>("q", 7);
  }
  static of<A extends Any>(...a: [string, ...A]): string {
    return "s" + text(a);
  }
}

class Loud extends Log {
  override add<A extends Any>(...a: [string, ...A]): string {
    return "loud " + super.add(...a);
  }
  both(xs: number[]): string {
    return super.add("s", ...xs) + "|" + this.add("t", ...xs);
  }
}

interface Adds {
  add<A extends Any>(...a: [string, ...A]): string;
}

interface Call {
  <A extends Any>(...a: [string, ...A]): string;
}

class Pack<U extends Any> {
  held: string;
  constructor(...a: [string, ...U]) {
    this.held = a.length + ":" + text(a);
  }
}

class SubPack<V extends Any> extends Pack<V> {
  own: number;
  constructor(...a: [string, ...V]) {
    super(...a);
    this.own = a.length;
  }
}

const order: string[] = [];
function seen<T>(x: T, name: string): T {
  order.push(name);
  return x;
}

function main(): number {
  const xs: number[] = [1, 2];
  const none: number[] = [];
  const log = new Log("L");
  check(log.add("b", ...xs) === "L3:b,1,2", 1);
  check(log.add<number[]>("a", 1) === "L2:a,1", 2);
  check(log.add<number[]>("a") === "L1:a", 3);
  check(log.add("a", ...none) === "L1:a", 4);
  check(log.add("a", 1, true) === "L3:a,1,true", 5);
  check(log.add<(number | string)[]>("a", 1, "z") === "L3:a,1,z", 6);
  check(log.ends<number[]>("a", 1, 2, true) === "L4:a,1,2,true", 7);
  check(log.ends<number[]>("a", false) === "L2:a,false", 8);
  check(log.own(xs) === "L#p,1,2L#q,7", 9);
  check(Log.of("x", ...xs) === "sx,1,2", 10);

  const loud = new Loud("U");
  check(loud.add("b", ...xs) === "loud U3:b,1,2", 11);
  check(loud.both(xs) === "U3:s,1,2|loud U3:t,1,2", 12);
  const held: Log = loud;
  check(held.add<number[]>("h", 5) === "loud U2:h,5", 13);
  const adds: Adds = held;
  check(adds.add("i", ...xs) === "loud U3:i,1,2", 14);
  check(adds.add<number[]>("i", 3) === "loud U2:i,3", 15);

  const call: Call = <A extends Any>(...a: [string, ...A]): string => "c" + text(a);
  check(call("b", ...xs) === "cb,1,2", 16);
  check(call<number[]>("b", 9) === "cb,9", 17);
  const typed: <A extends Any>(...a: [string, ...A]) => number = (...a) => a.length;
  check(typed("b", ...xs) === 3, 18);

  check(new Pack("k", ...xs).held === "3:k,1,2", 19);
  check(new Pack<number[]>("k", 1).held === "2:k,1", 20);
  check(new Pack<number[]>("k").held === "1:k", 21);
  const sub = new SubPack<number[]>("s", 4, 5);
  check(sub.held === "3:s,4,5" && sub.own === 3, 22);

  // The arguments are evaluated once, in their order, a spread's too.
  const got = seen(log, "o").add(seen("a", "1"), ...seen(new Set([3, 4]), "2"));
  check(got === "L3:a,3,4", 23);
  check(order.join("") === "o12", 24);
  check(log.add("a", ..."hi") === "L3:a,h,i", 25);
  xs.push(3);
  check(log.add("b", ...xs) === "L4:b,1,2,3", 26);
  return failed;
}
