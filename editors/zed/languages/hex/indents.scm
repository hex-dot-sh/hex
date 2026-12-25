; Indentation in Zed (T441). A `switch` does not indent its cases: they
; start at its own column, as `hex fmt` writes them.

(block "}" @end) @indent
(record_expression "}" @end) @indent
(record_type "}" @end) @indent
(record_pattern "}" @end) @indent
(declaration_list "}" @end) @indent
(array_expression "]" @end) @indent
(array_pattern "]" @end) @indent
(arguments ")" @end) @indent
(parameters ")" @end) @indent
(tuple_expression ")" @end) @indent
(tuple_pattern ")" @end) @indent
