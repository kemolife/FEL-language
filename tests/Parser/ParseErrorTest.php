<?php
declare(strict_types=1);
namespace Fel\Tests\Parser;

use Fel\Parser\ParseError;
use PHPUnit\Framework\TestCase;

final class ParseErrorTest extends TestCase {
    public function test_exposes_fields(): void {
        $e = new ParseError('expected }, got EOF', 3, 5, 1);
        $this->assertSame('expected }, got EOF', $e->message);
        $this->assertSame(3, $e->line);
        $this->assertSame(5, $e->col);
        $this->assertSame(1, $e->length);
    }

    public function test_stringifies_with_line_for_backcompat(): void {
        $e = new ParseError('boom', 7, 2, 1);
        $this->assertSame('boom (line 7)', (string) $e);
    }
}
