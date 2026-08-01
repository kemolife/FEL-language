module.exports = grammar({
  name: 'fel',

  extras: $ => [/\s/, $.comment],

  rules: {
    source_file: $ => repeat($._statement),

    _statement: $ => choice(
      $.let_statement,
      $.return_statement,
      $.import_statement,
      $.break_statement,
      $.continue_statement,
      $.throw_statement,
      $.struct_definition,
      $.interface_definition,
      $.method_definition,
      $.assign_statement,
      $.expression_statement,
    ),

    // Optional type annotation: `: type`
    type_annotation: $ => seq(':', $.type),

    // A type is an identifier or an array type `[]identifier`
    type: $ => choice(
      $.identifier,
      seq('[', ']', $.identifier),
    ),

    let_statement: $ => seq(
      'let', field('name', $.identifier),
      optional(field('type', $.type_annotation)),
      '=', field('value', $._expression), optional(';')
    ),

    assign_statement: $ => prec(1, seq(
      field('name', $.identifier),
      choice('=', '+=', '-=', '*=', '/=', '%='),
      field('value', $._expression),
      optional(';')
    )),

    return_statement: $ => prec.right(seq('return', optional($._expression), optional(';'))),
    break_statement: $ => seq('break', optional(';')),
    continue_statement: $ => seq('continue', optional(';')),
    throw_statement: $ => seq('throw', $._expression, optional(';')),
    import_statement: $ => seq('import', $.string, optional(';')),

    struct_definition: $ => seq(
      'struct', field('name', $.identifier),
      '{', optional(seq($.struct_field, repeat(seq(',', $.struct_field)), optional(','))), '}'
    ),

    struct_field: $ => seq($.identifier, optional($.type_annotation)),

    interface_definition: $ => seq(
      'interface', field('name', $.identifier),
      '{', optional(seq($.interface_field, repeat(seq(',', $.interface_field)), optional(','))), '}'
    ),

    interface_field: $ => seq($.identifier, optional($.type_annotation)),

    // fn (recv Type) name(params) : ReturnType { body }
    method_definition: $ => seq(
      'fn', '(', field('receiver', $.identifier), field('receiver_type', $.identifier), ')',
      field('name', $.identifier), $.parameters,
      optional(field('return_type', $.type_annotation)),
      $.block
    ),

    expression_statement: $ => seq($._expression, optional(';')),

    _expression: $ => choice(
      $.identifier,
      $.integer,
      $.float,
      $.string,
      $.boolean,
      $.null,
      $.function_literal,
      $.call_expression,
      $.binary_expression,
      $.unary_expression,
      $.if_expression,
      $.while_expression,
      $.for_in_expression,
      $.match_expression,
      $.try_expression,
      $.yield_expression,
      $.array,
      $.hash,
      $.struct_literal,
      $.index_expression,
      $.member_expression,
      $.grouped_expression,
    ),

    grouped_expression: $ => seq('(', $._expression, ')'),

    // fn(params) : ReturnType { body }
    function_literal: $ => seq(
      'fn', $.parameters,
      optional(field('return_type', $.type_annotation)),
      $.block
    ),

    parameters: $ => seq(
      '(', optional(seq($.parameter, repeat(seq(',', $.parameter)), optional(','))), ')'
    ),

    // A single parameter: name with optional type annotation
    parameter: $ => seq($.identifier, optional($.type_annotation)),

    block: $ => seq('{', repeat($._statement), '}'),

    call_expression: $ => prec(12, seq(
      field('function', $._expression),
      '(',
      optional(seq($._expression, repeat(seq(',', $._expression)), optional(','))),
      ')'
    )),

    index_expression: $ => prec(12, seq(
      $._expression, '[', $._expression, ']'
    )),

    member_expression: $ => prec(12, seq(
      $._expression, '.', $.identifier
    )),

    struct_literal: $ => prec(11, seq(
      field('type', $.identifier),
      '{', optional(seq($.pair, repeat(seq(',', $.pair)), optional(','))), '}'
    )),

    unary_expression: $ => prec(8, seq(choice('-', '!'), $._expression)),

    binary_expression: $ => {
      const table = [
        ['||', 1], ['&&', 2],
        ['==', 3], ['!=', 3], ['<', 4], ['>', 4], ['<=', 4], ['>=', 4],
        ['+', 5], ['-', 5], ['*', 6], ['/', 6], ['%', 6],
      ];
      return choice(...table.map(([op, p]) =>
        prec.left(p, seq($._expression, op, $._expression))
      ));
    },

    if_expression: $ => prec.right(seq(
      'if', '(', $._expression, ')', $.block,
      optional(seq('else', choice($.block, $.if_expression)))
    )),

    while_expression: $ => seq('while', '(', $._expression, ')', $.block),

    for_in_expression: $ => seq(
      'for', '(', field('var', $.identifier), 'in', $._expression, ')', $.block
    ),

    match_expression: $ => seq(
      'match', $._expression, '{', repeat($.match_arm), '}'
    ),

    match_arm: $ => seq($._expression, '=>', $._expression, optional(',')),

    try_expression: $ => seq(
      'try', $.block, 'catch', '(', $.identifier, ')', $.block
    ),

    yield_expression: $ => prec.right(seq('yield', optional($._expression))),

    array: $ => seq(
      '[', optional(seq($._expression, repeat(seq(',', $._expression)), optional(','))), ']'
    ),

    hash: $ => seq(
      '{', optional(seq($.pair, repeat(seq(',', $.pair)), optional(','))), '}'
    ),

    pair: $ => seq($._expression, ':', $._expression),

    identifier: $ => /[a-zA-Z_][a-zA-Z0-9_]*/,
    integer: $ => /\d+/,
    float: $ => /\d+\.\d+/,
    string: $ => /"([^"\\]|\\.)*"/,
    boolean: $ => choice('true', 'false'),
    null: $ => 'null',
    comment: $ => token(seq('//', /.*/)),
  }
});
