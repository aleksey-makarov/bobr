fun types =>
  types.refine
    types.nat
    (std.contract.from_predicate (fun value => value >= 1 && value <= 65535))
