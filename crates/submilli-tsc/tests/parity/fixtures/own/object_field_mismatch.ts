// A value of the wrong field type assigned to an interface.
interface Point { x: number; y: number }
declare const v: { x: number; y: string };
const p: Point = v;
