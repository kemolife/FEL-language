use fel_token::TokenType;

pub const LOWEST: u8 = 1;
pub const OR: u8 = 2;
pub const AND: u8 = 3;
pub const EQUALS: u8 = 4;
pub const LESS_GREATER: u8 = 5;
pub const SUM: u8 = 6;
pub const PRODUCT: u8 = 7;
pub const PREFIX: u8 = 8;
pub const CALL: u8 = 9;
pub const INDEX: u8 = 10;

pub fn precedence_of(t: TokenType) -> u8 {
    use TokenType::*;
    match t {
        Or => OR,
        And => AND,
        Eq | NotEq => EQUALS,
        Lt | Gt | LtEq | GtEq => LESS_GREATER,
        Plus | Minus => SUM,
        Slash | Asterisk | Percent => PRODUCT,
        LParen => CALL,
        LBrace => CALL,
        LBracket => INDEX,
        Dot => INDEX,
        _ => LOWEST,
    }
}
