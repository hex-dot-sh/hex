; Rainbow brackets in Helix (T441). `<` and `>` compare as well, so they
; count only around types.

[
  (block)
  (declaration_list)
  (record_expression)
  (record_type)
  (record_pattern)
  (array_expression)
  (array_pattern)
  (index_expression)
  (arguments)
  (parameters)
  (constructor_payload)
  (constructor_pattern)
  (parenthesized_expression)
  (parenthesized_pattern)
  (parenthesized_type)
  (parameter_types)
  (tuple_expression)
  (tuple_pattern)
  (tuple_type)
  (switch_expression)
  (interpolation)
] @rainbow.scope

["(" ")" "[" "]" "{" "}"] @rainbow.bracket

(type_arguments ["<" ">"] @rainbow.bracket) @rainbow.scope
(type_parameters ["<" ">"] @rainbow.bracket) @rainbow.scope
