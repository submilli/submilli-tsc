// result: 0
// console: 4 5 6 1 2 3 s1,s2,s3,a,b,c
// The order auto-accessors' storages are initialized in among the fields,
// instance and static (INT-130).
let log: string[] = [];
function f(s: string): number { log.push(s); return log.length; }
class A { a = f("a"); accessor b = f("b"); c = f("c"); static s1 = f("s1"); static accessor s2 = f("s2"); static s3 = f("s3"); }
function main(): number { const a = new A(); console.log(a.a, a.b, a.c, A.s1, A.s2, A.s3, log.join(",")); return 0; }
