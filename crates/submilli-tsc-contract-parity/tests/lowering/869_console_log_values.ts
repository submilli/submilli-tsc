// result: 0
// console: a 1
// console: b 2 true
// console: mine 3
// console: k
// console: g
// console: p
// console: mine 0
// console: u1
// console: logger 2
// console: h
// console: function true true
// `console` is an object whose `log` is a closure since SUB-2582
// (INT-123, D-705): `log` read as a value off `console`, off another
// value of `Console`, off an object of the script's of that interface,
// by a key, after the operands of commas, through `?.` and off a union
// with a script's interface, called with several arguments (packed once,
// `rest_packed_calls`, D-704).
interface Logger {
  log(...a: unknown[]): void;
  level: number;
}
function g(): number {
  console.log("g");
  return 1;
}
function pick(b: boolean): Console | Logger {
  return b
    ? console
    : {
        log: (...a: unknown[]) => {
          console.log("logger", a.length);
        },
        level: 1,
      };
}
function opt(b: boolean): Console | undefined {
  return b ? console : undefined;
}
function main(): number {
  const l = console.log;
  l("a", 1);
  const c: Console = console;
  const m = c.log;
  m("b", 2, true);
  const mine: Console = {
    log: (...rest: unknown[]) => {
      console.log("mine", rest.length);
    },
  };
  const n = mine.log;
  n(1, 2, 3);
  const k = console["log"];
  k("k");
  const p = (g(), console).log;
  p("p");
  const q = mine["log"];
  q();
  const f = pick(true).log;
  f("u1");
  const h0 = pick(false).log;
  h0(1, 2);
  const h = opt(true)?.log;
  if (h) {
    h("h");
  }
  console.log(typeof c.log, l === console.log, opt(false)?.log === undefined);
  return 0;
}
