; Indentation (nvim-treesitter names; Helix and Zed take the same shapes).
; A `switch` does not indent its cases: they start at its own column.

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
] @indent.begin

(switch_arm
  "=>" @indent.begin)

(let_declaration
  "=" @indent.begin)

[
  "}"
  "]"
  ")"
] @indent.end @indent.branch

(switch_expression
  "}" @indent.branch)

(try_expression
  "}" @indent.branch)

[
  (block_comment)
  (doc_comment)
  (template_string)
] @indent.auto
