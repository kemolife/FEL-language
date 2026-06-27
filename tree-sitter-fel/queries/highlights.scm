; keywords
["let" "fn" "if" "else" "return" "while" "for" "in" "break" "continue"
 "import" "try" "catch" "throw" "match" "struct" "interface" "yield"] @keyword

; literals
(integer) @number
(float) @number
(string) @string
(boolean) @constant.builtin
(null) @constant.builtin
(comment) @comment

; type annotations
(type_annotation (type (identifier) @type))
(method_definition receiver_type: (identifier) @type)

; identifiers
(identifier) @variable
(call_expression function: (identifier) @function)
(struct_definition name: (identifier) @type)
(interface_definition name: (identifier) @type)
(struct_literal type: (identifier) @type)
(member_expression (identifier) @property)

; operators
["+" "-" "*" "/" "%" "==" "!=" "<" ">" "<=" ">=" "&&" "||"
 "=" "+=" "-=" "*=" "/=" "%=" "=>" "!" ":"] @operator
