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

    public function test_member_context_offers_fields_and_methods_only(): void {
        $src = "struct Point { x, y }\nfn (p Point) dist() { p.x }\nlet z = p.";
        $store = new DocumentStore();
        $store->open('file:///a.fel', $src);
        // cursor right after the `.` on line 2 (char 10)
        $items = (new Completion())->handle(
            ['textDocument' => ['uri' => 'file:///a.fel'], 'position' => ['line' => 2, 'character' => 10]],
            $store
        );
        $labels = array_column($items, 'label');
        $this->assertContains('x', $labels);
        $this->assertContains('dist', $labels);
        // keywords/builtins must NOT leak into member completion
        $this->assertNotContains('fn', $labels);
        $this->assertNotContains('display', $labels);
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
