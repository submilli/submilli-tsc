// result: 0
// An object literal of no member at a union that has `object` (PRF-398, D-1955), an
// object there: each program is one that TypeScript accepts, with Node's result.
let failed = 0;
function check(id: number, actual: string, expected: string): void {
  if (actual !== expected) {
    console.log(`${id}: ${actual}`);
    if (failed === 0) {
      failed = id;
    }
  }
}
function send(b: string | Uint8Array | object | null): string {
  return typeof b;
}
function body(b: string | Uint8Array | object | null): string {
  return typeof b === "string" ? b : JSON.stringify(b);
}
function case1(): string {
  const x: string | object = {};
  return typeof x;
}
function case2(): string {
  const x: number | object | null = {};
  return typeof x;
}
function case3(): string {
  return send({});
}
function case4(): string {
  return send("a");
}
function case5(): string {
  return send(null);
}
function case6(): string {
  let x: string[] | object | null = null;
  x = {};
  return typeof x;
}
function case7(): string {
  function r(): string | object {
    return {};
  }
  return typeof r();
}
function case8(): string {
  const r: () => string | object = () => ({});
  return typeof r();
}
function case9(): string {
  const x: { b: string | object } | string = { b: {} };
  return typeof x === "string" ? x : typeof x.b;
}
function case10(): string {
  const x: (string | object)[] = [{}, "a"];
  return x.map((v) => typeof v).join();
}
function case11(): string {
  const w: boolean = Math.random() < 2;
  const x: string | object = w ? {} : {};
  return typeof x;
}
function case12(): string {
  const e: {} = 5;
  const x: string | object = { ...e };
  return typeof x;
}
function case13(): string {
  return JSON.stringify({ body: body({}) });
}
function case14(): string {
  return JSON.stringify({ body: body("a") });
}
function main(): number {
  check(1, case1(), "object");
  check(2, case2(), "object");
  check(3, case3(), "object");
  check(4, case4(), "string");
  check(5, case5(), "object");
  check(6, case6(), "object");
  check(7, case7(), "object");
  check(8, case8(), "object");
  check(9, case9(), "object");
  check(10, case10(), "object,string");
  check(11, case11(), "object");
  check(12, case12(), "object");
  check(13, case13(), "{\"body\":\"{}\"}");
  check(14, case14(), "{\"body\":\"a\"}");
  return failed;
}
