; The outline of a file in Zed (T441): its items, and those of its
; modules, not the `let`s inside functions.

(source_file
  (let_declaration
    "let" @context
    pattern: (identifier) @name) @item)

(declaration_list
  (let_declaration
    "let" @context
    pattern: (identifier) @name) @item)

(type_definition
  name: (type_identifier) @name) @item

(trait_declaration
  "trait" @context
  name: (upper_identifier) @name) @item

(module_declaration
  "module" @context
  name: (upper_identifier) @name) @item
