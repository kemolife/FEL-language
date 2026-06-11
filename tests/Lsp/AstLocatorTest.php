<?php
declare(strict_types=1);
namespace Fel\Tests\Lsp;

use Fel\Lsp\AstLocator;
use Fel\Parser\ParserFactory;
use Fel\Ast\Node\Identifier;
use PHPUnit\Framework\TestCase;

final class AstLocatorTest extends TestCase {
    private function ast(string $src) {
        return ParserFactory::fromSource($src)->parseProgram();
    }

    public function test_finds_identifier_at_position(): void {
        $program = $this->ast("let total = 5;");
        $node = (new AstLocator())->identifierAt($program, 0, 5);
        $this->assertInstanceOf(Identifier::class, $node);
        $this->assertSame('total', $node->value);
    }

    public function test_returns_null_when_no_identifier(): void {
        $program = $this->ast("let total = 5;");
        $node = (new AstLocator())->identifierAt($program, 0, 0); // on 'let' keyword
        $this->assertNull($node);
    }
}
