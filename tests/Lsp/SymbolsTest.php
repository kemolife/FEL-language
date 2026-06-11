<?php
declare(strict_types=1);
namespace Fel\Tests\Lsp;

use Fel\Lsp\Symbols;
use Fel\Parser\ParserFactory;
use PHPUnit\Framework\TestCase;

final class SymbolsTest extends TestCase {
    private function ast(string $src) {
        return ParserFactory::fromSource($src)->parseProgram();
    }

    public function test_top_level_classifies_let_struct_interface_method(): void {
        $src = "let n = 1;\nlet f = fn(a) { a };\nstruct Point { x, y }\ninterface Shape { dist }\nfn (p Point) dist() { p.x }";
        $syms = (new Symbols())->topLevel($this->ast($src));
        $byName = [];
        foreach ($syms as $s) { $byName[$s['name']] = $s['kind']; }
        $this->assertSame('variable', $byName['n']);
        $this->assertSame('function', $byName['f']);
        $this->assertSame('struct', $byName['Point']);
        $this->assertSame('interface', $byName['Shape']);
        $this->assertSame('method', $byName['dist']);
    }

    public function test_struct_has_field_children(): void {
        $syms = (new Symbols())->topLevel($this->ast("struct Point { x, y }"));
        $children = $syms[0]['children'];
        $this->assertSame(['x', 'y'], array_column($children, 'name'));
    }

    public function test_declarations_include_params(): void {
        $decls = (new Symbols())->declarations($this->ast("let f = fn(a, b) { a };"));
        $names = array_column($decls, 'name');
        $this->assertContains('f', $names);
        $this->assertContains('a', $names);
        $this->assertContains('b', $names);
    }

    public function test_member_names_collect_fields_and_methods(): void {
        $src = "struct Point { x, y }\nfn (p Point) dist() { p.x }";
        $members = (new Symbols())->memberNames($this->ast($src));
        $labels = array_column($members, 'label');
        $this->assertContains('x', $labels);
        $this->assertContains('y', $labels);
        $this->assertContains('dist', $labels);
    }
}
