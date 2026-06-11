<?php
declare(strict_types=1);
namespace Fel\Tests\Lsp\Handler;

use Fel\Lsp\Handler\Completion;
use Fel\Lsp\DocumentStore;
use PHPUnit\Framework\TestCase;

final class CompletionTest extends TestCase {
    public function test_offers_keywords_and_builtins(): void {
        $store = new DocumentStore();
        $store->open('file:///a.fel', "let x = 1;");
        $items = (new Completion())->handle(
            ['textDocument' => ['uri' => 'file:///a.fel'], 'position' => ['line' => 0, 'character' => 9]],
            $store
        );
        $labels = array_column($items, 'label');
        $this->assertContains('fn', $labels);
        $this->assertContains('display', $labels);
        $this->assertContains('map', $labels);
    }

    public function test_offers_in_scope_let_names(): void {
        $store = new DocumentStore();
        $store->open('file:///a.fel', "let total = 1;\nlet other = total;");
        $items = (new Completion())->handle(
            ['textDocument' => ['uri' => 'file:///a.fel'], 'position' => ['line' => 1, 'character' => 12]],
            $store
        );
        $labels = array_column($items, 'label');
        $this->assertContains('total', $labels);
    }
}
