<?php
declare(strict_types=1);
namespace Fel\Lsp\Handler;

use Fel\Lsp\{DocumentStore, Position, Symbols};

final class DocumentSymbol {
    // FEL symbol kind -> LSP SymbolKind
    private const KIND = [
        'variable'  => 13,
        'function'  => 12,
        'struct'    => 23,
        'field'     => 8,
        'interface' => 11,
        'method'    => 6,
    ];

    /** @return list<array> LSP DocumentSymbol[] (hierarchical) */
    public function handle(array $params, DocumentStore $docs): array {
        $uri = $params['textDocument']['uri'];
        $ast = $docs->ast($uri) ?? $docs->lastGoodAst($uri);
        if ($ast === null) {
            return [];
        }
        return array_map(
            fn($s) => $this->toLsp($s),
            (new Symbols())->topLevel($ast)
        );
    }

    private function toLsp(array $sym): array {
        $tok   = $sym['token'];
        $start = Position::fromLexer($tok->line, $tok->col);
        $end   = ['line' => $start['line'], 'character' => $start['character'] + strlen($sym['name'])];
        $range = ['start' => $start, 'end' => $end];

        $out = [
            'name'           => $sym['name'],
            'detail'         => $sym['detail'] ?? '',
            'kind'           => self::KIND[$sym['kind']] ?? 13,
            'range'          => $range,
            'selectionRange' => $range,
        ];
        if (!empty($sym['children'])) {
            $out['children'] = array_map(fn($c) => $this->toLsp($c), $sym['children']);
        }
        return $out;
    }
}
