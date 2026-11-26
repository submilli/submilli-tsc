// throws: TypeError: 3
// A failing run through a merged enum's members (INT-072, D-454).
enum E { A = 1 }
enum E { B = 2 }
function main(): number {
  throw new TypeError(String(E.A + E.B));
}
