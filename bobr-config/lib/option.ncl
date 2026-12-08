{
  FromProfile = std.contract.custom (fun _ value =>
    'Ok (
      if value == false then 'None
      else if std.is_record value then 'Some value
      else value
    )),
  Option = fun T => [| 'None, 'Some T |],
}
