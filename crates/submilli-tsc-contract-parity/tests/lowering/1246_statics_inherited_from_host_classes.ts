// result: 0
// The statics a subclass inherits from a class the global scope renders as an
// interface beside its constructor's value (INT-132 (b), I-628): each one, by
// the subclass's name, runs as the built-in's own (`from` gives the
// built-in's class, whatever class it is called through).
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
class R extends RegExp {}
class Below extends R {}
class MyDuration extends Temporal.Duration {}
class MyInstant extends Temporal.Instant {}
class MyPlainDate extends Temporal.PlainDate {}
class MyPlainDateTime extends Temporal.PlainDateTime {}
class MyPlainMonthDay extends Temporal.PlainMonthDay {}
class MyPlainTime extends Temporal.PlainTime {}
class MyPlainYearMonth extends Temporal.PlainYearMonth {}
class MyZonedDateTime extends Temporal.ZonedDateTime {}
function main(): number {
  check(R.escape("a.b") === RegExp.escape("a.b"), 1);
  check(Below.escape("(") === "\\(", 2);
  check(MyDuration.from("P1D").days === 1, 3);
  check(!(MyDuration.from("P1D") instanceof MyDuration), 4);
  check(MyDuration.fromJson("P1D").days === 1, 5);
  check(MyDuration.compare("P1D", "P2D") === -1, 6);
  check(MyInstant.from("1970-01-01T00:00:00.001Z").epochMilliseconds === 1, 7);
  check(!(MyInstant.from("1970-01-01T00:00:00.001Z") instanceof MyInstant), 8);
  check(MyInstant.fromJson("1970-01-01T00:00:00.001Z").epochMilliseconds === 1, 9);
  check(MyInstant.compare("1970-01-01T00:00:00.001Z", "1970-01-01T00:00:00.002Z") === -1, 10);
  check(MyPlainDate.from("2020-01-02").day === 2, 11);
  check(!(MyPlainDate.from("2020-01-02") instanceof MyPlainDate), 12);
  check(MyPlainDate.fromJson("2020-01-02").day === 2, 13);
  check(MyPlainDate.compare("2020-01-02", "2020-01-03") === -1, 14);
  check(MyPlainDateTime.from("2020-01-02T03:00:00").day === 2, 15);
  check(!(MyPlainDateTime.from("2020-01-02T03:00:00") instanceof MyPlainDateTime), 16);
  check(MyPlainDateTime.fromJson("2020-01-02T03:00:00").day === 2, 17);
  check(MyPlainDateTime.compare("2020-01-02T03:00:00", "2020-01-03T03:00:00") === -1, 18);
  check(MyPlainMonthDay.from("01-02").day === 2, 19);
  check(!(MyPlainMonthDay.from("01-02") instanceof MyPlainMonthDay), 20);
  check(MyPlainMonthDay.fromJson("01-02").day === 2, 21);
  check(MyPlainTime.from("03:04:00").minute === 4, 22);
  check(!(MyPlainTime.from("03:04:00") instanceof MyPlainTime), 23);
  check(MyPlainTime.fromJson("03:04:00").minute === 4, 24);
  check(MyPlainTime.compare("03:04:00", "03:05:00") === -1, 25);
  check(MyPlainYearMonth.from("2020-01").month === 1, 26);
  check(!(MyPlainYearMonth.from("2020-01") instanceof MyPlainYearMonth), 27);
  check(MyPlainYearMonth.fromJson("2020-01").month === 1, 28);
  check(MyPlainYearMonth.compare("2020-01", "2020-02") === -1, 29);
  check(MyZonedDateTime.from("2020-01-02T00:00:00+00:00[UTC]").day === 2, 30);
  check(!(MyZonedDateTime.from("2020-01-02T00:00:00+00:00[UTC]") instanceof MyZonedDateTime), 31);
  check(MyZonedDateTime.fromJson("2020-01-02T00:00:00+00:00[UTC]").day === 2, 32);
  check(MyZonedDateTime.compare("2020-01-02T00:00:00+00:00[UTC]", "2020-01-03T00:00:00+00:00[UTC]") === -1, 33);
  check(MyInstant.fromEpochMilliseconds(5).epochMilliseconds === 5, 34);
  check(MyInstant.fromEpochNanoseconds(5000000n).epochMilliseconds === 5, 35);
  let text = "";
  try {
    MyPlainDate.from("no date");
  } catch (error) {
    text = error instanceof RangeError ? "range" : "other";
  }
  check(text === "range", 36);
  return failed;
}
