// result: 2121731,abcdefgh-jk,1,,,true,true
// Objects and functions of no written type that hold each other by many ways
// (INT-461, D-1857): each type is written once.
const app = {
  n: 1,
  users: () => users,
  logs: () => [logs],
  maybe: (x: number) => (x > 0 ? users : null),
  pair: () => ({ app, z: 1 }),
  each: (x: number) => ({ x, app }),
  deep: { up: () => app, side: () => () => logs },
};
const users = {
  n: 2,
  app: () => app,
  logs: () => new Map([["a", logs]]),
  two: () => [1, users] as const,
  add() { return users; },
};
const logs = { n: 3, app: () => app, users() { return users; }, self: () => ({ w: logs, z: 2 }) };
function build(s: string) {
  return {
    text: () => s,
    a: () => build(s + "a"), b: () => build(s + "b"), c: () => build(s + "c"), d: () => build(s + "d"),
    e: () => build(s + "e"), f: () => build(s + "f"), g: () => build(s + "g"), h: () => build(s + "h"),
    i: (t: string) => build(s + t), j: () => [build(s), build(s + "j")], k: (t: string) => (t ? build(s + t) : null),
    l: (x: number) => ({ x, to: build(s) }),
  };
}
function even(n: number) { return n === 0 ? null : odd; }
function odd(n: number) { return n === 0 ? odd : even; }
function main(): string {
  const all = [
    app.users().logs().get("a")!.users().n, app.logs()[0].app().n, app.maybe(1)!.two()[1].n,
    app.pair().app.pair().z, app.each(9).app.each(7).x, app.deep.up().deep.side()().self().w.n,
    users.add().add().app().deep.up().n,
  ];
  const b = build("").a().b().c().d().e().f().g().h().i("-").j()[1].k("k")!.l(1);
  return [all.join(""), b.to.text(), b.x, app.maybe(0), even(0), odd(0) === odd, users.app() === app].join();
}
