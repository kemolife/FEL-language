<?php
declare(strict_types=1);
namespace Fel\Tests\Lsp;

use Fel\Lsp\Position;
use PHPUnit\Framework\TestCase;

final class PositionTest extends TestCase {
    public function test_offset_to_line_char_zero_based(): void {
        $text = "ab\ncde\nf";
        $this->assertSame([0, 0], Position::offsetToLineChar($text, 0));
        $this->assertSame([1, 1], Position::offsetToLineChar($text, 4));
    }

    public function test_one_based_line_col_to_lsp_position(): void {
        $this->assertSame(['line' => 0, 'character' => 0], Position::fromLexer(1, 1));
        $this->assertSame(['line' => 2, 'character' => 4], Position::fromLexer(3, 5));
    }

    public function test_lsp_position_to_offset(): void {
        $text = "ab\ncde\nf";
        $this->assertSame(4, Position::lineCharToOffset($text, 1, 1));
    }
}
