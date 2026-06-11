<?php
declare(strict_types=1);
namespace Fel\Tests\Lsp\Handler;

use Fel\Lsp\Handler\DocumentSymbol;
use Fel\Lsp\DocumentStore;
use PHPUnit\Framework\TestCase;

final class DocumentSymbolTest extends TestCase {
    public function test_returns_hierarchical_symbols(): void {
        $src = "let n = 1;\nstruct Point { x, y }";
        $store = new DocumentStore();
        $store->open('file:///a.fel', $src);
        $syms = (new DocumentSymbol())->handle(
            ['textDocument' => ['uri' => 'file:///a.fel']],
            $store
        );
        $byName = [];
        foreach ($syms as $s) { $byName[$s['name']] = $s; }

        $this->assertSame(13, $byName['n']['kind']);       // Variable
        $this->assertSame(23, $byName['Point']['kind']);   // Struct
        $this->assertSame(['x', 'y'], array_column($byName['Point']['children'], 'name'));
        $this->assertSame(8, $byName['Point']['children'][0]['kind']); // Field
        // every symbol carries a range + selectionRange
        $this->assertArrayHasKey('range', $byName['n']);
        $this->assertArrayHasKey('selectionRange', $byName['n']);
    }
}
