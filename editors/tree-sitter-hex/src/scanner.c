// The external scanner of the Hex grammar (T440).
//
// It reads what a grammar of tokens cannot:
//
//  - block comments, which nest (`/* a /* b */ c */`), and the doc comments
//    among them (reference section 1): `/** ... */` and `/*** ... */`, but
//    not `/**/`, `/***/` or `/**** ... */`;
//  - `_call_start`, a token of no width before a `(` or `[` that follows an
//    expression on the same line. On the next line the same bracket starts a
//    statement, so there it is not reported;
//  - `_template_chars`, the text of a template string (`a ${b} c`), which
//    keeps its leading and trailing spaces;
//  - `_value_start`, a token of no width after `return` when a value follows
//    on the same line. `return` alone, at the end of a line or before a
//    closing bracket, `,`, `|` or `else`, returns `()`.

#include "tree_sitter/parser.h"

#include <stdbool.h>
#include <stdint.h>
#include <string.h>

enum TokenType {
  BLOCK_COMMENT,
  DOC_COMMENT,
  CALL_START,
  VALUE_START,
  TEMPLATE_CHARS,
  ERROR_SENTINEL,
};

void *tree_sitter_hex_external_scanner_create(void) { return NULL; }

void tree_sitter_hex_external_scanner_destroy(void *payload) { (void)payload; }

unsigned tree_sitter_hex_external_scanner_serialize(void *payload, char *buffer) {
  (void)payload;
  (void)buffer;
  return 0;
}

void tree_sitter_hex_external_scanner_deserialize(void *payload, const char *buffer,
                                                  unsigned length) {
  (void)payload;
  (void)buffer;
  (void)length;
}

static void advance(TSLexer *lexer) { lexer->advance(lexer, false); }

static void skip(TSLexer *lexer) { lexer->advance(lexer, true); }

// Reads a block comment to its end, after its opening `/*` and any extra
// stars, which are already consumed. `depth` is the number of comments open.
static bool finish_block(TSLexer *lexer, unsigned depth) {
  while (lexer->lookahead != 0) {
    if (lexer->lookahead == '/') {
      advance(lexer);
      if (lexer->lookahead == '*') {
        advance(lexer);
        depth++;
      }
    } else if (lexer->lookahead == '*') {
      advance(lexer);
      if (lexer->lookahead == '/') {
        advance(lexer);
        depth--;
        if (depth == 0) {
          return true;
        }
      }
    } else {
      advance(lexer);
    }
  }
  // Never closed: the comment runs to the end of the file, as in the lexer.
  return true;
}

// After the `/` of a `/*`, at its `*`. `/** x */` and `/*** x */` document;
// `/**/`, `/***/` and `/**** x */` are plain blocks.
static bool scan_block_comment(TSLexer *lexer) {
  advance(lexer);  // `*`
  lexer->result_symbol = BLOCK_COMMENT;
  if (lexer->lookahead != '*') {
    return finish_block(lexer, 1);
  }
  advance(lexer);  // second `*`
  if (lexer->lookahead == '/') {
    advance(lexer);
    return true;  // `/**/`
  }
  if (lexer->lookahead != '*') {
    lexer->result_symbol = DOC_COMMENT;
    return finish_block(lexer, 1);
  }
  advance(lexer);  // third `*`
  if (lexer->lookahead == '/') {
    advance(lexer);
    return true;  // `/***/`
  }
  if (lexer->lookahead == '*') {
    return finish_block(lexer, 1);  // `/****`
  }
  lexer->result_symbol = DOC_COMMENT;
  return finish_block(lexer, 1);
}

// Whether `else` is next, as a whole word.
static bool at_else(TSLexer *lexer) {
  const char *word = "else";
  for (int i = 0; i < 4; i++) {
    if (lexer->lookahead != (int32_t)word[i]) {
      return false;
    }
    advance(lexer);
  }
  int32_t c = lexer->lookahead;
  return !((c >= 'a' && c <= 'z') || (c >= 'A' && c <= 'Z') || (c >= '0' && c <= '9') ||
           c == '_' || c > 127);
}

bool tree_sitter_hex_external_scanner_scan(void *payload, TSLexer *lexer,
                                           const bool *valid_symbols) {
  (void)payload;
  // While the parser recovers from an error every token is valid; a token of
  // no width would then be reported again and again.
  if (valid_symbols[ERROR_SENTINEL]) {
    return false;
  }

  // The text of a template string, up to a backtick, a backslash or a `${`.
  // Whitespace is part of it, so it is read before anything is skipped.
  if (valid_symbols[TEMPLATE_CHARS]) {
    bool has_text = false;
    for (;;) {
      int32_t c = lexer->lookahead;
      if (c == 0 || c == '`' || c == '\\') {
        break;
      }
      if (c == '$') {
        lexer->mark_end(lexer);
        advance(lexer);
        if (lexer->lookahead == '{') {
          lexer->result_symbol = TEMPLATE_CHARS;
          return has_text;
        }
        has_text = true;
        continue;
      }
      advance(lexer);
      has_text = true;
    }
    if (has_text) {
      lexer->mark_end(lexer);
      lexer->result_symbol = TEMPLATE_CHARS;
      return true;
    }
    return false;
  }

  bool newline = false;
  while (lexer->lookahead == ' ' || lexer->lookahead == '\t' || lexer->lookahead == '\r' ||
         lexer->lookahead == '\n') {
    if (lexer->lookahead == '\n') {
      newline = true;
    }
    skip(lexer);
  }

  if (lexer->lookahead == '/') {
    // Only `/*` is read here; a `//` comment belongs to the grammar, and a
    // slash is a division.
    advance(lexer);
    if (lexer->lookahead == '*' && (valid_symbols[BLOCK_COMMENT] || valid_symbols[DOC_COMMENT])) {
      return scan_block_comment(lexer);
    }
    return false;
  }

  // After `return`, a `(` or `[` on the same line starts its value: a bare
  // `return` is never called or indexed.
  if (valid_symbols[CALL_START] && !newline && !valid_symbols[VALUE_START] &&
      (lexer->lookahead == '(' || lexer->lookahead == '[')) {
    lexer->result_symbol = CALL_START;
    lexer->mark_end(lexer);
    return true;
  }

  if (valid_symbols[VALUE_START] && !newline) {
    int32_t c = lexer->lookahead;
    if (c == 0 || c == '}' || c == ')' || c == ']' || c == ',' || c == '|') {
      return false;
    }
    lexer->mark_end(lexer);
    if (c == 'e' && at_else(lexer)) {
      return false;
    }
    lexer->result_symbol = VALUE_START;
    return true;
  }

  return false;
}
