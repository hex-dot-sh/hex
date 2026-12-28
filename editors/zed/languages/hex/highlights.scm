; Highlights for Hex in Zed (T441): editors/tree-sitter-hex/queries/
; highlights.scm with Zed's capture names, in the same order (a later
; pattern wins in Zed). crates/hex-cli/tests/editors.rs checks that the two
; stay the same apart from the names.

(line_comment) @comment
(block_comment) @comment
(doc_comment) @comment.doc

(identifier) @variable
(upper_identifier) @constructor
(wildcard) @variable.special
(placeholder) @variable.special
(self_type) @variable.special

["," ":" "."] @punctuation.delimiter
["(" ")" "[" "]" "{" "}"] @punctuation.bracket
[
  "+" "-" "*" "/" "%" "+%" "-%" "*%"
  "==" "!=" "<" "<=" ">" ">="
  "&&" "||" "??" "!"
  "=" "=>" "->" ".." "..."
  "?" "|"
] @operator
(partial) @operator
(optional_default) @operator

[
  "let"
  "mut"
  "rec"
  "and"
  "as"
  "where"
  "in"
  "to"
  "downto"
  "type"
  "trait"
  "impl"
  "derive"
  "module"
  "open"
  "include"
  "opaque"
  "for"
] @keyword

[
  "pub"
  "package"
] @keyword.modifier

(for_expression "for" @keyword.repeat)
(while_expression "while" @keyword.repeat)
(break_expression) @keyword.repeat
(continue_expression) @keyword.repeat
"return" @keyword.return
"if" @keyword.conditional
"else" @keyword.conditional
"switch" @keyword.conditional
"try" @keyword.conditional
"catch" @keyword.conditional

(integer) @number
(float) @number
(boolean) @boolean
(string) @string
(string_content) @string
(character) @string
(template_string) @string
(template_content) @string
(escape_sequence) @string.escape
(interpolation
  "${" @punctuation.special
  "}" @punctuation.special)

(type_identifier) @type
((type_identifier) @type.builtin
  (#any-of? @type.builtin
    "bool" "char" "float" "int" "string" "unit" "array" "option" "result"
    "f32" "i8" "i16" "i32" "i64" "i128" "u8" "u16" "u32" "u64" "u128"))
(type_variable) @type.parameter
(trait_declaration name: (upper_identifier) @type)
(derive_shape) @keyword

(type_path (upper_identifier) @module)
(module_declaration name: (upper_identifier) @module)
(module_path (upper_identifier) @module)
(member_expression object: (upper_identifier) @module)
(member_expression
  object: (member_expression property: (upper_identifier) @module))
(pipe_path (upper_identifier) @module)
(trait_reference name: (module_path (upper_identifier) @type .))
(bound trait: (module_path (upper_identifier) @type .))

(constructor_declaration name: (upper_identifier) @constructor)
(member_expression property: (upper_identifier) @constructor)
(pipe_expression function: (upper_identifier) @constructor)
(constructor_path (upper_identifier) @module . ".")
(constructor_path (upper_identifier) @constructor .)

(decorator "@" @attribute)
(decorator_name (_) @attribute)

(member_expression property: (identifier) @property)
(field_declaration name: (identifier) @property)
(record_field name: (identifier) @property)
(field_pattern name: (identifier) @property)

(let_declaration
  pattern: (identifier) @function
  value: (function_expression))
(let_declaration
  pattern: (identifier) @function
  type: (function_type))
(rec_binding name: (identifier) @function)
(call_expression function: (identifier) @function.call)
(call_expression
  function: (member_expression property: (identifier) @function.call))
(pipe_expression function: (identifier) @function.call)
(pipe_path (identifier) @function.call .)

(parameter pattern: (identifier) @variable.parameter)
(function_expression parameter: (identifier) @variable.parameter)
(labeled_parameter "~" @punctuation.special label: (identifier) @variable.parameter)
(labeled_argument "~" @punctuation.special label: (identifier) @variable.parameter)
