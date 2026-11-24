let Module = {
  options | default = {},
  definitions | default = {},
}
in

let types = {
  bool = { shape = { kind = "bool" }, contract = Bool },
  string = { shape = { kind = "string" }, contract = String },
  nat = { shape = { kind = "nat" }, contract = std.number.Nat },
  listOf = fun item_type =>
    {
      shape = { kind = "list", element = item_type.shape },
      contract = Array item_type.contract,
    },
  attrsOf = fun value_type =>
    {
      shape = { kind = "attrs", element = value_type.shape },
      contract = { _ | value_type.contract },
    },
  refine = fun base constraint =>
    {
      shape = base.shape,
      contract = std.contract.all_of [base.contract, constraint],
    },
}
in

let Option = {
  type,
  description | String,
  default | optional,
  merge | optional,
}
in
let mkOption = fun spec => 'ModuleOption (spec | Option) in
let mkIf = fun condition value => 'ModuleIf { include condition, include value } in
let mkOverride = fun rank value => 'ModuleOverride { include rank, include value } in
let helpers = {
  include types,
  include mkOption,
  include mkIf,
  include mkOverride,
  mkDefault = mkOverride 1000,
  mkForce = mkOverride 50,
}
in

let rec active_definitions = fun definition =>
  definition
  |> match {
    'ModuleIf { condition, value } =>
      if condition then active_definitions value else [],
    'ModuleOverride { rank, value } => [{ include rank, include value }],
    _ => [{ rank = 100, value = definition }],
  }
in

let resolve_option = fun path spec definitions =>
  let active = std.array.flat_map active_definitions definitions in
  let value =
    if std.array.length active == 0 then
      if std.record.has_field "default" spec then
        spec.default
      else
        std.fail_with "No definition for option `%{std.string.join "." path}`"
    else
      let rank =
        std.array.fold_left
          (fun best definition => std.number.min best definition.rank)
          (std.array.first active).rank
          active
      in
      let values =
        active
        |> std.array.filter (fun definition => definition.rank == rank)
        |> std.array.map (fun definition => definition.value)
      in
      if std.record.has_field "merge" spec then
        spec.merge values
      else
        std.array.fold_left (&) (std.array.first values) (std.array.drop_first values)
  in
  value | spec.type.contract
in

let rec resolve_options = fun path options definitions =>
  # Only inspect names here. Definition values can read the final configuration.
  let unknown =
    definitions
    |> std.array.flat_map std.record.fields
    |> std.array.filter (fun name => !std.record.has_field name options)
  in
  if std.array.length unknown > 0 then
    let name = std.string.join "." (path @ [std.array.first unknown]) in
    std.fail_with "Unknown option `%{name}`"
  else
    std.record.map
      (fun name option =>
        let child_path = path @ [name] in
        let child_definitions =
          definitions
          |> std.array.filter (std.record.has_field name)
          |> std.array.map (std.record.get name)
        in
        option
        |> match {
          'ModuleOption spec => resolve_option child_path spec child_definitions,
          _ => resolve_options child_path option child_definitions,
        }
      )
      options
in

let rec describe_options = fun options config =>
  std.record.map
    (fun name option =>
      let current = std.record.get name config in
      option
      |> match {
        'ModuleOption spec =>
          let shape = spec.type.shape in
          {
            type = shape,
            description = spec.description,
            value = current,
          }
          & (
            if shape.kind == "attrs" then
              { default = {} }
            else if shape.kind == "list" && std.record.has_field "merge" spec then
              { default = [] }
            else
              {}
          ),
        _ => describe_options option current,
      }
    )
    options
in

let meta_options = {
  work_dir =
    mkOption {
      type = types.string,
      description = "Working directory for this configuration.",
    },
  entry_path =
    mkOption {
      type = types.string,
      description = "Entry file path available to project rules.",
    },
}
in

let evalModules = fun modules =>
  let rec result =
    let parts = std.array.map (fun module => (module { config = result.config, lib = helpers }) | Module) modules in
    let declarations = std.array.fold_left (fun options part => options & part.options) { meta = meta_options } parts in
    let definitions = std.array.map (fun part => part.definitions) parts in
    {
      config = resolve_options [] declarations definitions,
      options = describe_options declarations result.config,
    }
  in
  result
in
{ include evalModules }
