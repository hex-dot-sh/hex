; Indentation in Helix (T441), checked against what `hex fmt` writes. A
; `switch` does not indent its cases: they start at its own column.
;
; `"scope" "all"` is what Helix 25.07 reads; newer ones call it "header".

[
  (block)
  (declaration_list)
  (record_expression)
  (record_type)
  (record_pattern)
  (array_expression)
  (array_pattern)
  (arguments)
  (parameters)
  (parameter_types)
  (parenthesized_expression)
  (parenthesized_pattern)
  (parenthesized_type)
  (tuple_expression)
  (tuple_pattern)
  (tuple_type)
  (constructor_payload)
  (constructor_pattern)
] @indent

[
  "}"
  "]"
  ")"
] @outdent

; The `}` of a `switch` or a `catch` closes nothing that was indented.
(switch_expression "}" @indent)
(try_expression "}" @indent)

; A value on the line after its `=`, `=>` or `:`.
((let_declaration "=" @head value: (_) @indent)
  (#not-same-line? @head @indent)
  (#set! "scope" "all"))
((rec_binding "=" @head value: (_) @indent)
  (#not-same-line? @head @indent)
  (#set! "scope" "all"))
((function_expression "=>" @head body: (_) @indent)
  (#not-same-line? @head @indent)
  (#set! "scope" "all"))
((switch_arm "=>" @head value: (_) @indent)
  (#not-same-line? @head @indent)
  (#set! "scope" "all"))
((record_field name: (_) @head value: (_) @indent)
  (#not-same-line? @head @indent)
  (#set! "scope" "all"))
((labeled_argument label: (_) @head value: (_) @indent)
  (#not-same-line? @head @indent)
  (#set! "scope" "all"))
((type_definition "=" @head body: (_) @indent)
  (#not-same-line? @head @indent)
  (#set! "scope" "all"))

[
  (block_comment)
  (doc_comment)
  (template_string)
] @opaque
