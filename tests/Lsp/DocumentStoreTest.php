<?php
declare(strict_types=1);
namespace Fel\Tests\Lsp;

use Fel\Lsp\DocumentStore;
use Fel\Ast\Node\Program;
use PHPUnit\Framework\TestCase;

final class DocumentStoreTest extends TestCase {
    public function test_open_stores_text_and_parses_ast(): void {
        $store = new DocumentStore();
        $store->open('file:///a.fel', "let x = 1;");
        $this->assertSame("let x = 1;", $store->text('file:///a.fel'));
        $this->assertInstanceOf(Program::class, $store->ast('file:///a.fel'));
    }

    public function test_update_replaces_text(): void {
        $store = new DocumentStore();
        $store->open('file:///a.fel', "let x = 1;");
        $store->update('file:///a.fel', "let y = 2;");
        $this->assertSame("let y = 2;", $store->text('file:///a.fel'));
    }

    public function test_keeps_last_good_ast_on_parse_failure(): void {
        $store = new DocumentStore();
        $store->open('file:///a.fel', "let x = 1;");
        $good = $store->ast('file:///a.fel');
        $store->update('file:///a.fel', "let x = ;"); // broken
        $this->assertSame($good, $store->lastGoodAst('file:///a.fel'));
    }
}
