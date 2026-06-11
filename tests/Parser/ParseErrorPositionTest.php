<?php
declare(strict_types=1);
namespace Fel\Tests\Parser;

use Fel\Parser\{ParserFactory, ParseError};
use PHPUnit\Framework\TestCase;

final class ParseErrorPositionTest extends TestCase {
    public function test_errors_are_parseerror_objects_with_position(): void {
        $parser = ParserFactory::fromSource("let x = {1: 2;");
        $parser->parseProgram();
        $errors = $parser->errors();

        $this->assertNotEmpty($errors);
        $this->assertInstanceOf(ParseError::class, $errors[0]);
        $this->assertGreaterThanOrEqual(1, $errors[0]->line);
        $this->assertGreaterThanOrEqual(1, $errors[0]->col);
    }

    public function test_no_prefix_parse_fn_reports_position(): void {
        $parser = ParserFactory::fromSource("let x = ;");
        $parser->parseProgram();
        $errors = $parser->errors();
        $this->assertInstanceOf(ParseError::class, $errors[0]);
        $this->assertSame(1, $errors[0]->line);
    }
}
