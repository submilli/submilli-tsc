// result: 20200001
// A `Temporal` constructor's `fromJson`, which the prelude declares since
// `3f7ba121` (SUB-2332; INT-029's re-pin, D-240): a value that JSON gave
// back, read as the type it names: 2020, 0 and 1 as one number. (No
// JavaScript engine has `Temporal.*.fromJson`; the results are the
// runtime's library's, O-112.)
function main(): number {
  const date = Temporal.PlainDate.fromJson("2020-01-01");
  const instant = Temporal.Instant.fromJson("1970-01-01T00:00:00Z");
  const duration = Temporal.Duration.fromJson("PT1H");
  return date.year * 10000 + instant.epochMilliseconds * 100 + duration.hours;
}
