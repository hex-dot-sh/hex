; Scopes, definitions and references of names (T440).

[
  (source_file)
  (declaration_list)
  (block)
  (function_expression)
  (switch_arm)
  (for_expression)
] @local.scope

; `let x = ...`, `let (a, b) = ...`, `let Some(x) = ... else { ... }`
(let_declaration pattern: (identifier) @local.definition.var)
(rec_binding name: (identifier) @local.definition.function)
(for_expression pattern: (identifier) @local.definition.var)
(switch_arm pattern: (identifier) @local.definition.var)

; Names bound inside a pattern.
(tuple_pattern (identifier) @local.definition.var)
(parenthesized_pattern (identifier) @local.definition.var)
(constructor_pattern (identifier) @local.definition.var)
(array_pattern (identifier) @local.definition.var)
(rest_pattern (identifier) @local.definition.var)
(or_pattern (identifier) @local.definition.var)
(as_pattern (identifier) @local.definition.var)
(field_pattern name: (identifier) @local.definition.var !pattern)
(field_pattern pattern: (identifier) @local.definition.var)

; Parameters.
(parameter pattern: (identifier) @local.definition.parameter)
(labeled_parameter label: (identifier) @local.definition.parameter)
(function_expression parameter: (identifier) @local.definition.parameter)

(identifier) @local.reference
