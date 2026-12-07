// result: 0
// console: 6
// A private static accessor (INT-130): written, compounded and read through
// its class.
class S { static #v = 1; static get #x(): number { return S.#v; } static set #x(n: number) { S.#v = n; } static run(): number { S.#x = 5; S.#x += 1; return S.#x; } }
function main(): number { console.log(S.run()); return 0; }
