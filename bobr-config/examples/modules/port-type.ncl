std.contract.all_of [
  std.number.Nat,
  std.contract.from_predicate (fun value => value >= 1 && value <= 65535),
]
