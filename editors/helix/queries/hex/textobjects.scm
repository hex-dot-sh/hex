; Text objects in Helix (T441): `mif`/`maf` for a function, `mit`/`mat`
; for a type, trait, impl or derive, `mia`/`maa` for a parameter or an
; argument, and `mic`/`mac` for a comment.

(function_expression body: (_) @function.inside) @function.around

[
  (type_declaration)
  (trait_declaration)
  (impl_declaration)
  (derive_declaration)
] @class.around

(record_type) @class.inside

(parameters (parameter) @parameter.inside @parameter.around)
(arguments (_) @parameter.inside @parameter.around)

[
  (line_comment)
  (block_comment)
  (doc_comment)
] @comment.inside

[
  (line_comment)
  (block_comment)
  (doc_comment)
] @comment.around
