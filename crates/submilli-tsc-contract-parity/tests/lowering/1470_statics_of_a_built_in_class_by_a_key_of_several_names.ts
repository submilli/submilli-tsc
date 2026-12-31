// result: functionfunctionfunctionfalsetruetruetrue; 3functionfunctionstringfunctionfunctionfunctiontruefunctionfunctionfalsestringstringtrue; 0919
// `this[k]` of several names in a static of a class over a built-in class,
// one of which a class below redeclares (I-1584, INT-460): the class's own
// static for that name, the built-in constructor's for another.
class Day_1 extends Temporal.PlainDate { static pick(k: "compare" | "from"): string { const f = this[k]; return `${typeof f}`; } static same(k: "compare" | "from"): boolean { return this[k] === Temporal.PlainDate[k]; } }
class Q_1 extends Day_1 { static override compare(_a: unknown, _b: unknown): number { return 1; } }
function form1(): string { return Q_1.pick("compare") + Q_1.pick("from") + Day_1.pick("compare") + Q_1.same("compare") + Q_1.same("from") + Day_1.same("compare") + Day_1.same("from"); }
class Day_2 extends Temporal.PlainDate { static mine(): number { return 5; } static zed = "z"; static pick(k: "compare" | "mine" | "zed"): string { return `${typeof this[k]}`; } }
class Q_2 extends Day_2 { static override mine(): number { return 7; } }
function by_2(k: "from" | "mine" | "zed"): string { return typeof Day_2[k] + typeof Q_2[k] + (Day_2[k] === Q_2[k]); }
function form2(): string { return ["compare", "mine", "zed"].length + Q_2.pick("compare") + Q_2.pick("mine") + Q_2.pick("zed") + Day_2.pick("compare") + by_2("from") + by_2("mine") + by_2("zed"); }
class Day_3 extends Temporal.PlainDate { static go(k: "compare" | "other", a: Temporal.PlainDate, b: Temporal.PlainDate): number { return this[k](a, b); } static other(a: Temporal.PlainDate, b: Temporal.PlainDate): number { return 9; } }
class Q_3 extends Day_3 { static override compare(_a: unknown, _b: unknown): number { return 1; } }
const x_3 = new Temporal.PlainDate(2020, 1, 1); 
function form3(): string { return `${Day_3.go("compare", x_3, x_3)}${Day_3.go("other", x_3, x_3)}${Q_3.go("compare", x_3, x_3)}${Q_3.go("other", x_3, x_3)}`; }
function main(): string {
  return [form1(), form2(), form3()].join("; ");
}
