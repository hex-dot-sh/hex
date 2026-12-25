; Scopes, definitions and references in Helix (T441): editors/tree-sitter-
; hex/queries/locals.scm with Helix's names, checked as highlights.scm is.

[
  (source_file)
  (declaration_list)
  (block)
  (function_expression)
  (switch_arm)
  (for_expression)
] @local.scope

(let_declaration pattern: (identifier) @local.definition.variable)
(rec_binding name: (identifier) @local.definition.function)
(for_expression pattern: (identifier) @local.definition.variable)
(switch_arm pattern: (identifier) @local.definition.variable)

(tuple_pattern (identifier) @local.definition.variable)
(parenthesized_pattern (identifier) @local.definition.variable)
(constructor_pattern (identifier) @local.definition.variable)
(array_pattern (identifier) @local.definition.variable)
(rest_pattern (identifier) @local.definition.variable)
(or_pattern (identifier) @local.definition.variable)
(as_pattern (identifier) @local.definition.variable)
(field_pattern name: (identifier) @local.definition.variable !pattern)
(field_pattern pattern: (identifier) @local.definition.variable)

(parameter pattern: (identifier) @local.definition.variable.parameter)
(labeled_parameter label: (identifier) @local.definition.variable.parameter)
(function_expression parameter: (identifier) @local.definition.variable.parameter)

(identifier) @local.reference
