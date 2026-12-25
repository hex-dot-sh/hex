; Indentation in Helix (T441). A `switch` does not indent its cases: they
; start at its own column, as `hex fmt` writes them.

[
  (block)
  (record_expression)
  (record_type)
  (record_pattern)
  (array_expression)
  (array_pattern)
  (arguments)
  (parameters)
  (tuple_expression)
  (tuple_pattern)
  (declaration_list)
  (constructor_payload)
] @indent

[
  "}"
  "]"
  ")"
] @outdent
