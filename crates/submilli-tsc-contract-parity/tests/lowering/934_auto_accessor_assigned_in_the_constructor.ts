// result: 0
// console: 1
// An auto-accessor of no initializer assigned in the constructor (INT-130).
class Box { accessor v: number; constructor(v: number) { this.v = v; } }
function main(): number { const b = new Box(1); console.log(b.v); return 0; }
