; Highlights for Hex in Helix (T441): editors/tree-sitter-hex/queries/
; highlights.scm with Helix's capture names, in the same order (since 25.07
; a later pattern wins in Helix too). crates/hex-cli/tests/editors.rs checks
; that the two stay the same apart from the names.

(line_comment) @comment
(block_comment) @comment
(doc_comment) @comment.block.documentation

(identifier) @variable
(upper_identifier) @constructor
(wildcard) @variable.builtin
(placeholder) @variable.builtin
(self_type) @variable.builtin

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
] @keyword.storage.modifier

(for_expression "for" @keyword.control.repeat)
(while_expression "while" @keyword.control.repeat)
(break_expression) @keyword.control.repeat
(continue_expression) @keyword.control.repeat
"return" @keyword.control.return
"if" @keyword.control.conditional
"else" @keyword.control.conditional
"switch" @keyword.control.conditional
"try" @keyword.control.conditional
"catch" @keyword.control.conditional

(integer) @constant.numeric.integer
(float) @constant.numeric.float
(boolean) @constant.builtin.boolean
(string) @string
(string_content) @string
(character) @string
(template_string) @string
(template_content) @string
(escape_sequence) @constant.character.escape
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

(type_path (upper_identifier) @namespace)
(module_declaration name: (upper_identifier) @namespace)
(module_path (upper_identifier) @namespace)
(member_expression object: (upper_identifier) @namespace)
(member_expression
  object: (member_expression property: (upper_identifier) @namespace))
(pipe_path (upper_identifier) @namespace)
(trait_reference name: (module_path (upper_identifier) @type .))
(bound trait: (module_path (upper_identifier) @type .))

(constructor_declaration name: (upper_identifier) @constructor)
(member_expression property: (upper_identifier) @constructor)
(pipe_expression function: (upper_identifier) @constructor)
(constructor_path (upper_identifier) @namespace . ".")
(constructor_path (upper_identifier) @constructor .)

(decorator "@" @attribute)
(decorator_name (_) @attribute)

(member_expression property: (identifier) @variable.other.member)
(field_declaration name: (identifier) @variable.other.member)
(record_field name: (identifier) @variable.other.member)
(field_pattern name: (identifier) @variable.other.member)

(let_declaration
  pattern: (identifier) @function
  value: (function_expression))
(let_declaration
  pattern: (identifier) @function
  type: (function_type))
(rec_binding name: (identifier) @function)
(call_expression function: (identifier) @function)
(call_expression
  function: (member_expression property: (identifier) @function))
(pipe_expression function: (identifier) @function)
(pipe_path (identifier) @function .)

(parameter pattern: (identifier) @variable.parameter)
(function_expression parameter: (identifier) @variable.parameter)
(labeled_parameter "~" @punctuation.special label: (identifier) @variable.parameter)
(labeled_argument "~" @punctuation.special label: (identifier) @variable.parameter)
