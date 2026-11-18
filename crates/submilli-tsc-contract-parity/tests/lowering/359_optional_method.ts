// result: 0
// A call of an optional method that TypeScript is told is present
// (`o.m!()`, INT-036): the method's call, with its receiver; a property
// that holds a function is called as its value is read.
interface Shape {
  area?(): number;
  sides(): number;
  scale?: (by: number) => number;
}
function measure(s: Shape): number {
  return s.area!() + s.sides() + s.scale!(2) + (s.area)!();
}
function main(): number {
  const s: Shape = { area: () => 3, sides: () => 4, scale: (by: number) => by * 5 };
  if (measure(s) !== 20) { return 1; }
  return 0;
}
