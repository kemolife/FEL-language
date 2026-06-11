<?php
declare(strict_types=1);
namespace Fel\Lsp\Handler;

use Fel\Lsp\{DocumentStore, AstLocator, Symbols};

final class Hover {
    private const DOCS = [
        'display'  => 'display(value) — print a value',
        'len'      => 'len(collection) — length of array/string/hash',
        'map'      => 'map(array, fn) — apply fn to each element',
        'filter'   => 'filter(array, fn) — keep elements where fn is true',
        'reduce'   => 'reduce(array, fn, start) — fold to a single value',
        'push'     => 'push(array, value) — array with value appended',
        'to_str'   => 'to_str(value) — string representation',
        'range'    => 'range(start, end) — array of integers',
    ];

    public function handle(array $params, DocumentStore $docs): ?array {
        $uri  = $params['textDocument']['uri'];
        $line = $params['position']['line'];
        $char = $params['position']['character'];

        $ast = $docs->ast($uri) ?? $docs->lastGoodAst($uri);
        if ($ast === null) {
            return null;
        }
        $id = (new AstLocator())->identifierAt($ast, $line, $char);
        if ($id === null) {
            return null;
        }

        $name = $id->value;
        if (in_array($name, Completion::builtinNames(), true)) {
            $detail = self::DOCS[$name] ?? "{$name}(...)";
            $doc    = "builtin: {$detail}";
        } else {
            $doc = $this->describeSymbol($name, $ast) ?? "identifier: {$name}";
        }

        return [
            'contents' => ['kind' => 'markdown', 'value' => "**{$name}**\n\n{$doc}"],
        ];
    }

    /** Describe a user-defined symbol (function/struct/interface/method/var). */
    private function describeSymbol(string $name, $ast): ?string {
        $symbols = new Symbols();

        $sigs = $symbols->functionSignatures($ast);
        if (isset($sigs[$name])) {
            return "function: {$name}(" . implode(', ', $sigs[$name]) . ')';
        }

        foreach ($symbols->topLevel($ast) as $s) {
            if ($s['name'] !== $name) {
                continue;
            }
            return match ($s['kind']) {
                'struct'    => "struct: {$name}",
                'interface' => "interface: {$name}",
                'method'    => "method: {$name} {$s['detail']}",
                'variable'  => "variable: {$name}",
                default     => "{$s['kind']}: {$name}",
            };
        }
        return null;
    }
}
