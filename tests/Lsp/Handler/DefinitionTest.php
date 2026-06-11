<?php
declare(strict_types=1);
namespace Fel\Tests\Lsp\Handler;

use Fel\Lsp\Handler\Definition;
use Fel\Lsp\DocumentStore;
use PHPUnit\Framework\TestCase;

final class DefinitionTest extends TestCase {
    public function test_jumps_to_let_declaration(): void {
        $src = "let total = 5;\nlet other = total;";
        $store = new DocumentStore();
        $store->open('file:///a.fel', $src);
        $res = (new Definition())->handle(
            ['textDocument' => ['uri' => 'file:///a.fel'], 'position' => ['line' => 1, 'character' => 13]],
            $store
        );
        $this->assertNotNull($res);
        $this->assertSame('file:///a.fel', $res['uri']);
        $this->assertSame(0, $res['range']['start']['line']);
    }

    public function test_unknown_identifier_returns_null(): void {
        $store = new DocumentStore();
        $store->open('file:///a.fel', "let other = missing;");
        $res = (new Definition())->handle(
            ['textDocument' => ['uri' => 'file:///a.fel'], 'position' => ['line' => 0, 'character' => 13]],
            $store
        );
        $this->assertNull($res);
    }
}
