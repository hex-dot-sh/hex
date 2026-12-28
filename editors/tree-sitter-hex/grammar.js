/**
 * tree-sitter grammar of Hex (docs/spec/reference.md, T440).
 *
 * It follows the parser of `hex-syntax`, but it is tolerant where that one
 * reports: an editor wants a tree for code that is half written.
 *
 * Two things in Hex are about lines, which tree-sitter does not see, so
 * `src/scanner.c` reports them:
 *  - `(` and `[` after an expression start a call or an index only on the
 *    same line (`_call_start`); on the next line they start a statement;
 *  - `return` takes a value only when it starts on the same line
 *    (`_value_start`).
 * Block comments nest, which a regular expression cannot do, so the scanner
 * reads them too.
 */

/* eslint-disable arrow-parens */
/* eslint-disable camelcase */
/* eslint-disable-next-line spaced-comment */
/// <reference types="tree-sitter-cli/dsl" />
// @ts-check

const PREC = {
  lambda: -1,
  assign: 1,
  coalesce: 2,
  or: 3,
  and: 4,
  compare: 5,
  add: 6,
  mul: 7,
  unary: 8,
  postfix: 9,
  as: 1,
  alternative: 2,
};

/** The decorators and the visibility that start an item. */
function head($) {
  return [repeat($.decorator), optional($.visibility)];
}

/** One or more `rule`, separated by commas; a trailing comma is allowed. */
function commaSep1(rule) {
  return seq(rule, repeat(seq(',', rule)), optional(','));
}

/** Any number of `rule`, separated by commas. */
function commaSep(rule) {
  return optional(commaSep1(rule));
}

module.exports = grammar({
  name: 'hex',

  word: ($) => $.identifier,

  externals: ($) => [
    $.block_comment,
    $.doc_comment,
    $._call_start,
    $._value_start,
    $._template_chars,
    $._error_sentinel,
  ],

  extras: ($) => [/\s/, $.line_comment, $.block_comment, $.doc_comment],

  supertypes: ($) => [$._expression, $._pattern, $._type, $._literal],

  inline: ($) => [$._item, $._statement],

  conflicts: ($) => [
    [$.pipe_path],
    [$.tuple_type],
    [$._pipe_target, $.pipe_path],
    [$.if_expression],
    [$._literal, $.negative_number],
    [$._record_field_punned, $.field_pattern],
    [$._primary_identifier, $.field_pattern],
    [$.block, $.record_pattern],
    [$.parameter, $.tuple_pattern],
    [$.parameter, $.parenthesized_pattern],
    [$.parameters, $.unit_pattern],
    // `(a, b)`: a tuple, or the parameters of a function, until `=>`.
    [$._primary_identifier, $._pattern_identifier],
    [$.unit_expression, $.parameters],
    [$.unit_expression, $.unit_pattern],
    [$.array_expression, $.array_pattern],
    [$._literal_expression, $._literal_pattern],
    [$._primary_expression, $.constructor_path],
  ],

  rules: {
    source_file: ($) => repeat($._item),

    // ---------------------------------------------------------------- items

    _item: ($) =>
      choice(
        $.let_declaration,
        $.let_rec_declaration,
        $.type_declaration,
        $.module_declaration,
        $.trait_declaration,
        $.impl_declaration,
        $.derive_declaration,
        $.open_statement,
        $.include_statement,
      ),

    visibility: ($) =>
      seq('pub', optional(seq($._call_start, '(', 'package', ')'))),

    decorator: ($) =>
      seq(
        '@',
        field('name', $.decorator_name),
        optional(seq($._call_start, field('arguments', $.arguments))),
      ),

    decorator_name: ($) =>
      seq(
        choice($.identifier, $.upper_identifier),
        repeat(seq('.', choice($.identifier, $.upper_identifier))),
      ),

    let_declaration: ($) =>
      seq(
        ...head($),
        'let',
        optional('mut'),
        field('pattern', $._pattern),
        optional(seq(':', field('type', $._type))),
        optional($.where_clause),
        optional(
          seq(
            '=',
            field('value', $._expression),
            optional(seq('else', field('alternative', $.block))),
          ),
        ),
      ),

    let_rec_declaration: ($) =>
      seq(
        ...head($),
        'let',
        'rec',
        $.rec_binding,
        repeat(seq('and', $.rec_binding)),
      ),

    rec_binding: ($) =>
      seq(
        field('name', $.identifier),
        optional(seq(':', field('type', $._type))),
        '=',
        field('value', $._expression),
      ),

    open_statement: ($) =>
      seq('open', field('module', $.module_path)),

    include_statement: ($) =>
      seq(...head($), 'include', field('module', $.module_path)),

    module_path: ($) => seq($.upper_identifier, repeat(seq('.', $.upper_identifier))),

    module_declaration: ($) =>
      seq(
        ...head($),
        'module',
        field('name', $.upper_identifier),
        '=',
        field('body', $.declaration_list),
      ),

    declaration_list: ($) => seq('{', repeat($._item), '}'),

    trait_declaration: ($) =>
      seq(
        ...head($),
        'trait',
        field('name', $.upper_identifier),
        optional(field('type_parameters', $.type_parameters)),
        '=',
        field('body', $.declaration_list),
      ),

    impl_declaration: ($) =>
      seq(
        ...head($),
        'impl',
        field('trait', $.trait_reference),
        'for',
        field('type', $._type),
        optional($.where_clause),
        '=',
        field('body', $.declaration_list),
      ),

    // `derive Encode for record where 'field: Encode = { ... }` (D329):
    // `record` and `variant` are words only here, not keywords.
    derive_declaration: ($) =>
      seq(
        ...head($),
        'derive',
        field('trait', $.trait_reference),
        'for',
        field('shape', $.derive_shape),
        optional($.where_clause),
        '=',
        field('body', $.declaration_list),
      ),

    derive_shape: ($) => choice('record', 'variant'),

    trait_reference: ($) =>
      seq(
        field('name', $.module_path),
        optional(field('arguments', $.type_arguments)),
      ),

    where_clause: ($) => seq('where', commaSep1($.bound)),

    bound: ($) =>
      seq(field('variable', $.type_variable), ':', field('trait', $.module_path)),

    // ---------------------------------------------------------------- types

    type_declaration: ($) =>
      seq(
        ...head($),
        optional('opaque'),
        'type',
        optional('rec'),
        $.type_definition,
        // Each type after `and` has decorators of its own (R25, D368).
        repeat(seq('and', repeat($.decorator), $.type_definition)),
      ),

    type_definition: ($) =>
      seq(
        field('name', alias($.identifier, $.type_identifier)),
        optional(field('type_parameters', $.type_parameters)),
        '=',
        field('body', choice($.record_type, $.variant_type, $._type)),
      ),

    type_parameters: ($) => seq('<', commaSep1($.type_variable), '>'),

    record_type: ($) => seq('{', commaSep($._record_type_entry), '}'),

    _record_type_entry: ($) => choice($.field_declaration, $.type_spread),

    field_declaration: ($) =>
      seq(
        repeat($.decorator),
        optional('mut'),
        field('name', $.identifier),
        optional('?'),
        ':',
        field('type', $._type),
      ),

    type_spread: ($) => seq('...', $._type),

    variant_type: ($) =>
      seq(
        optional('|'),
        $.constructor_declaration,
        repeat(seq('|', $.constructor_declaration)),
      ),

    constructor_declaration: ($) =>
      seq(
        repeat($.decorator),
        field('name', $.upper_identifier),
        optional(field('payload', $.constructor_payload)),
      ),

    constructor_payload: ($) =>
      seq(
        '(',
        choice(commaSep1($._type), seq($.record_type, optional(','))),
        ')',
      ),

    _type: ($) =>
      choice(
        $.function_type,
        $.tuple_type,
        $.parenthesized_type,
        $.generic_type,
        $.type_path,
        $.type_variable,
        $.self_type,
      ),

    // A return type may not be a bare function type: its `=>` starts the
    // body. `(a => b)` in parentheses may.
    _type_no_arrow: ($) =>
      choice(
        $.tuple_type,
        $.parenthesized_type,
        $.generic_type,
        $.type_path,
        $.type_variable,
        $.self_type,
      ),

    function_type: ($) =>
      prec.right(
        seq(
          field(
            'parameters',
            choice($.parameter_types, $.generic_type, $.type_path, $.type_variable, $.self_type),
          ),
          '=>',
          field('return_type', $._type),
        ),
      ),

    parameter_types: ($) => seq('(', commaSep($._type), ')'),

    tuple_type: ($) => seq('(', $._type, ',', commaSep1($._type), ')'),

    parenthesized_type: ($) => seq('(', $._type, ')'),

    generic_type: ($) =>
      seq(
        field('type', choice($.type_path, $.self_type)),
        field('arguments', $.type_arguments),
      ),

    type_arguments: ($) => seq('<', commaSep1($._type), '>'),

    // `option<int>=?`: the lexer reads `>=` as one token.
    _generic_type_before_default: ($) =>
      seq(
        field('type', $.type_path),
        '<',
        commaSep1($._type),
        '>=',
      ),

    type_path: ($) =>
      seq(
        repeat(seq($.upper_identifier, '.')),
        alias($.identifier, $.type_identifier),
      ),

    self_type: () => 'self',

    type_variable: () => token(/'[\p{L}_][\p{L}\p{N}_]*/),

    // --------------------------------------------------------- expressions

    _expression: ($) =>
      choice(
        $.assignment_expression,
        $.binary_expression,
        $.unary_expression,
        $.call_expression,
        $.member_expression,
        $.index_expression,
        $.pipe_expression,
        $.try_expression,
        $.function_expression,
        $._primary_expression,
      ),

    _primary_expression: ($) =>
      choice(
        $._literal_expression,
        $._primary_identifier,
        $.upper_identifier,
        $.template_string,
        $.parenthesized_expression,
        $.tuple_expression,
        $.unit_expression,
        $.array_expression,
        $.record_expression,
        $.block,
        $.if_expression,
        $.switch_expression,
        $.for_expression,
        $.while_expression,
        $.break_expression,
        $.continue_expression,
        $.return_expression,
      ),

    _primary_identifier: ($) => $.identifier,

    _literal_expression: ($) => $._literal,

    _literal: ($) =>
      choice($.integer, $.float, $.string, $.character, $.boolean),

    assignment_expression: ($) =>
      prec.right(
        PREC.assign,
        seq(field('left', $._expression), '=', field('right', $._expression)),
      ),

    // The compiler also refuses `??` next to `&&` and `||` without
    // parentheses (D409); an editor shows such code as it groups.
    binary_expression: ($) =>
      choice(
        prec.right(
          PREC.coalesce,
          seq(
            field('left', $._expression),
            field('operator', '??'),
            field('right', $._expression),
          ),
        ),
        ...[
          ['||', PREC.or],
          ['&&', PREC.and],
          ['==', PREC.compare],
          ['!=', PREC.compare],
          ['<', PREC.compare],
          ['<=', PREC.compare],
          ['>', PREC.compare],
          ['>=', PREC.compare],
          ['+', PREC.add],
          ['-', PREC.add],
          ['+%', PREC.add],
          ['-%', PREC.add],
          ['*', PREC.mul],
          ['/', PREC.mul],
          ['%', PREC.mul],
          ['*%', PREC.mul],
        ].map(([operator, precedence]) =>
          prec.left(
            precedence,
            seq(
              field('left', $._expression),
              field('operator', operator),
              field('right', $._expression),
            ),
          ),
        ),
      ),

    unary_expression: ($) =>
      prec(
        PREC.unary,
        seq(field('operator', choice('-', '!')), field('operand', $._expression)),
      ),

    call_expression: ($) =>
      prec.left(
        PREC.postfix,
        seq(
          field('function', $._expression),
          $._call_start,
          field('arguments', $.arguments),
        ),
      ),

    arguments: ($) =>
      seq(
        '(',
        commaSep(choice($._expression, $.labeled_argument, $.placeholder, $.partial)),
        ')',
      ),

    labeled_argument: ($) =>
      seq('~', field('label', $.identifier), optional(seq('=', field('value', $._expression)))),

    placeholder: () => '_',

    partial: () => '...',

    member_expression: ($) =>
      prec.left(
        PREC.postfix,
        seq(
          field('object', $._expression),
          '.',
          // `f.type`: the witness of a field in a derive (D335).
          field(
            'property',
            choice($.identifier, $.upper_identifier, alias('type', $.identifier)),
          ),
        ),
      ),

    index_expression: ($) =>
      prec.left(
        PREC.postfix,
        seq(
          field('value', $._expression),
          $._call_start,
          '[',
          field('index', $._expression),
          ']',
        ),
      ),

    // `try x`, or `try x catch { | E => ... }` (D410).
    try_expression: ($) =>
      prec.right(
        PREC.unary,
        seq(
          'try',
          field('value', $._expression),
          optional(seq('catch', '{', repeat($.switch_arm), '}')),
        ),
      ),

    // `x->f(a)`: the arguments are the pipe's own, so a `(` after the target
    // shifts instead of calling the pipe.
    pipe_expression: ($) =>
      prec.right(
        PREC.postfix,
        seq(
          field('value', $._expression),
          '->',
          field('function', $._pipe_target),
          optional(seq($._call_start, field('arguments', $.arguments))),
        ),
      ),

    _pipe_target: ($) => choice($.identifier, $.upper_identifier, $.pipe_path),

    // `Array.map` after `->` is one path, not `(x->Array).map`.
    pipe_path: ($) =>
      prec.dynamic(
        10,
        seq(
          $.upper_identifier,
          repeat1(seq('.', choice($.identifier, $.upper_identifier))),
        ),
      ),

    parenthesized_expression: ($) => seq('(', $._expression, ')'),

    tuple_expression: ($) =>
      seq('(', $._expression, ',', commaSep1($._expression), ')'),

    unit_expression: () => seq('(', ')'),

    array_expression: ($) => seq('[', commaSep($._expression), ']'),

    record_expression: ($) =>
      seq(
        '{',
        choice(
          seq($.spread, repeat(seq(',', $.record_field)), optional(',')),
          seq(
            $._record_field_with_value,
            repeat(seq(',', $.record_field)),
            optional(','),
          ),
          seq($._record_field_punned, ',', commaSep($.record_field)),
        ),
        '}',
      ),

    spread: ($) => seq('...', $._expression),

    record_field: ($) =>
      choice($._record_field_with_value, $._record_field_punned),

    _record_field_with_value: ($) =>
      seq(
        field('name', $.identifier),
        ':',
        optional('?'),
        field('value', $._expression),
      ),

    _record_field_punned: ($) => field('name', $.identifier),

    block: ($) => seq('{', repeat($._statement), '}'),

    _statement: ($) =>
      choice(
        $.let_declaration,
        $.let_rec_declaration,
        $.open_statement,
        $._expression,
      ),

    if_expression: ($) =>
      seq(
        'if',
        field('condition', $._expression),
        field('consequence', $.block),
        optional(
          seq('else', field('alternative', choice($.block, $.if_expression))),
        ),
      ),

    switch_expression: ($) =>
      seq(
        'switch',
        field('value', $._expression),
        '{',
        repeat($.switch_arm),
        '}',
      ),

    switch_arm: ($) =>
      seq(
        '|',
        field('pattern', $._pattern),
        optional($.guard),
        '=>',
        field('value', $._expression),
      ),

    guard: ($) => seq('if', field('condition', $._expression)),

    for_expression: ($) =>
      seq(
        'for',
        field('pattern', $._pattern),
        'in',
        field('iterable', $._expression),
        optional(seq(choice('to', 'downto'), field('end', $._expression))),
        field('body', $.block),
      ),

    while_expression: ($) =>
      seq(
        'while',
        field('condition', $._expression),
        field('body', $.block),
      ),

    break_expression: () => 'break',

    continue_expression: () => 'continue',

    return_expression: ($) =>
      prec.right(seq('return', optional(seq($._value_start, $._expression)))),

    function_expression: ($) =>
      prec.right(
        PREC.lambda,
        choice(
          seq(
            field('parameter', choice($.identifier, $.placeholder)),
            '=>',
            field('body', $._expression),
          ),
          seq(
            field('parameters', $.parameters),
            optional(seq(':', field('return_type', $._type_no_arrow))),
            optional($.where_clause),
            '=>',
            field('body', $._expression),
          ),
        ),
      ),

    parameters: ($) => seq('(', commaSep($.parameter), ')'),

    parameter: ($) =>
      choice(
        $.labeled_parameter,
        seq(
          optional('mut'),
          field('pattern', $._pattern),
          optional(seq(':', field('type', $._type))),
        ),
      ),

    labeled_parameter: ($) =>
      choice(
        seq(
          '~',
          field('label', $.identifier),
          optional(seq(':', field('type', $._type))),
          optional(seq('=', field('default', choice($.optional_default, $._expression)))),
        ),
        // `~port: option<int>=?` and `~port: option<int>=80`.
        seq(
          '~',
          field('label', $.identifier),
          ':',
          field('type', alias($._generic_type_before_default, $.generic_type)),
          field('default', choice($.optional_default, $._expression)),
        ),
      ),

    optional_default: () => '?',

    // ------------------------------------------------------------ patterns

    _pattern: ($) =>
      choice(
        $.wildcard,
        $._pattern_identifier,
        $._literal_pattern,
        $.negative_number,
        $.range_pattern,
        $.unit_pattern,
        $.tuple_pattern,
        $.record_pattern,
        $.array_pattern,
        $.constructor_pattern,
        $.or_pattern,
        $.as_pattern,
        $.parenthesized_pattern,
      ),

    wildcard: () => '_',

    _pattern_identifier: ($) => $.identifier,

    _literal_pattern: ($) => $._literal,

    negative_number: ($) => seq('-', choice($.integer, $.float)),

    range_pattern: ($) =>
      prec(
        1,
        seq(
          choice($.integer, $.character, $.negative_number),
          '..',
          choice($.integer, $.character, $.negative_number),
        ),
      ),

    unit_pattern: () => seq('(', ')'),

    tuple_pattern: ($) =>
      seq('(', $._pattern, ',', commaSep1($._pattern), ')'),

    parenthesized_pattern: ($) => seq('(', $._pattern, ')'),

    record_pattern: ($) => seq('{', commaSep($.field_pattern), '}'),

    field_pattern: ($) =>
      seq(field('name', $.identifier), optional(seq(':', field('pattern', $._pattern)))),

    array_pattern: ($) =>
      seq(
        '[',
        commaSep(choice($._pattern, $.rest_pattern)),
        ']',
      ),

    rest_pattern: ($) => seq('...', choice($.identifier, $.wildcard)),

    constructor_pattern: ($) =>
      seq(
        field('constructor', $.constructor_path),
        optional(
          seq($._call_start, '(', commaSep($._pattern), ')'),
        ),
      ),

    constructor_path: ($) =>
      seq($.upper_identifier, repeat(seq('.', $.upper_identifier))),

    or_pattern: ($) =>
      prec.left(PREC.alternative, seq($._pattern, '|', $._pattern)),

    as_pattern: ($) =>
      prec.left(PREC.as, seq($._pattern, 'as', field('name', $.identifier))),

    // ------------------------------------------------------------- literals

    integer: () =>
      token(
        seq(
          choice(
            /0[xX][0-9a-fA-F_]*/,
            /0[oO][0-7_]*/,
            /0[bB][01_]*/,
            /[0-9][0-9_]*/,
          ),
          optional(choice(/[iu](8|16|32|64|128)/, 'f32')),
        ),
      ),

    float: () =>
      token(
        seq(
          /[0-9][0-9_]*/,
          choice(
            seq('.', /[0-9][0-9_]*/, optional(seq(/[eE]/, optional(/[+-]/), /[0-9][0-9_]*/))),
            seq(/[eE]/, optional(/[+-]/), /[0-9][0-9_]*/),
          ),
          optional('f32'),
        ),
      ),

    boolean: () => choice('true', 'false'),

    string: ($) =>
      seq(
        '"',
        repeat(choice($.string_content, $.escape_sequence)),
        token.immediate('"'),
      ),

    string_content: () => token.immediate(prec(1, /[^"\\\n]+/)),

    template_string: ($) =>
      seq(
        '`',
        repeat(
          choice(alias($._template_chars, $.template_content), $.escape_sequence, $.interpolation),
        ),
        token.immediate('`'),
      ),

    interpolation: ($) =>
      seq(token.immediate('${'), $._expression, '}'),

    escape_sequence: () =>
      token.immediate(seq('\\', choice(/u\{[0-9a-fA-F]+\}/, /[^\n]/))),

    character: () =>
      token(
        seq(
          "'",
          choice(
            /[^'\\\n]/,
            seq('\\', choice(/u\{[0-9a-fA-F]+\}/, /[^\n]/)),
          ),
          "'",
        ),
      ),

    // ---------------------------------------------------------------- names

    identifier: () => /[\p{Ll}\p{Lo}\p{Lm}\p{Lt}_][\p{L}\p{N}_]*/,

    upper_identifier: () => /\p{Lu}[\p{L}\p{N}_]*/,

    line_comment: () => token(seq('//', /[^\n]*/)),
  },
});
