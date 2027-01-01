// result: 0
// A class's members of every visibility (INT-024, D-414): `public`,
// `private` and `protected` fields and methods, read, written and called
// from the class's own members; parameter properties of each visibility
// and `readonly`. (A `#private` member is INT-065's.)
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
class Account {
  private balance: number = 0;
  private history: string = "";
  protected fee: number = 1;
  public owner: string;
  constructor(owner: string, private readonly limit: number, protected bank: string, public open = true) {
    this.owner = owner;
  }
  private record(entry: string): void {
    this.history = this.history + entry;
  }
  private allowed(amount: number): boolean {
    return amount <= this.limit;
  }
  deposit(amount: number): number {
    this.balance += amount;
    this.record(`+${amount};`);
    return this.balance;
  }
  withdraw(amount: number): boolean {
    if (!this.allowed(amount) || amount + this.fee > this.balance) {
      return false;
    }
    this.balance = this.balance - amount - this.fee;
    this.record(`-${amount};`);
    return true;
  }
  summary(): string {
    return `${this.owner}@${this.bank}:${this.balance}:${this.history}:${this.open}`;
  }
}
function main(): number {
  const a = new Account("ann", 50, "b1");
  check(a.deposit(100) === 100, 1);
  check(!a.withdraw(60) && a.withdraw(40), 2);
  check(a.summary() === "ann@b1:59:+100;-40;:true", 3);
  a.owner = "bob";
  a.open = false;
  check(a.summary() === "bob@b1:59:+100;-40;:false", 4);
  const b = new Account("cy", 1, "b2", true);
  check(b.open && b.summary() === "cy@b2:0::true", 5);
  return failed;
}
