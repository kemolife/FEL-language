<?php
declare(strict_types=1);
namespace Fel\Lsp\Handler;

use Fel\Lsp\{DocumentStore, Position, Symbols};

final class SignatureHelp {
    // Built-in parameter lists (subset with meaningful names; others omitted).
    private const BUILTIN_SIGS = [
        'map'    => ['array', 'fn'],
        'filter' => ['array', 'fn'],
        'reduce' => ['array', 'fn', 'start'],
        'push'   => ['array', 'value'],
        'range'  => ['start', 'end'],
        'split'  => ['str', 'sep'],
        'join'   => ['array', 'sep'],
        'slice'  => ['array', 'start', 'len'],
        'sort_by' => ['array', 'fn'],
        'every'  => ['array', 'fn'],
        'some'   => ['array', 'fn'],
        'find'   => ['array', 'fn'],
        'zip'    => ['a', 'b'],
        'concat' => ['a', 'b'],
    ];

    public function handle(array $params, DocumentStore $docs): ?array {
        $uri  = $params['textDocument']['uri'];
        $text = $docs->text($uri) ?? '';
        $ast  = $docs->ast($uri) ?? $docs->lastGoodAst($uri);

        $offset = Position::lineCharToOffset($text, $params['position']['line'], $params['position']['character']);
        $call   = $this->enclosingCall($text, $offset);
        if ($call === null) {
            return null;
        }
        [$name, $activeParam] = $call;

        $userSigs = $ast !== null ? (new Symbols())->functionSignatures($ast) : [];
        $paramNames = $userSigs[$name] ?? self::BUILTIN_SIGS[$name] ?? null;
        if ($paramNames === null) {
            return null;
        }

        $label = $name . '(' . implode(', ', $paramNames) . ')';
        return [
            'signatures' => [[
                'label'      => $label,
                'parameters' => array_map(fn($p) => ['label' => $p], $paramNames),
            ]],
            'activeSignature' => 0,
            'activeParameter' => min($activeParam, max(0, count($paramNames) - 1)),
        ];
    }

    /**
     * Walk back from $offset to find the innermost call being typed.
     * Returns [functionName, activeParamIndex] or null.
     * @return array{0:string,1:int}|null
     */
    private function enclosingCall(string $text, int $offset): ?array {
        $depth  = 0;       // nesting of () to the right of our target paren
        $commas = 0;       // commas at the target call's argument level
        $i = min($offset, strlen($text)) - 1;

        while ($i >= 0) {
            $ch = $text[$i];
            if ($ch === ')') {
                $depth++;
            } elseif ($ch === '(') {
                if ($depth === 0) {
                    // found the opening paren of the enclosing call
                    $name = $this->identifierBefore($text, $i);
                    return $name === null ? null : [$name, $commas];
                }
                $depth--;
            } elseif ($ch === ',' && $depth === 0) {
                $commas++;
            }
            $i--;
        }
        return null;
    }

    private function identifierBefore(string $text, int $parenIndex): ?string {
        $j = $parenIndex - 1;
        while ($j >= 0 && $text[$j] === ' ') { $j--; }
        $end = $j;
        while ($j >= 0 && preg_match('/[A-Za-z0-9_]/', $text[$j])) { $j--; }
        $name = substr($text, $j + 1, $end - $j);
        return $name === '' ? null : $name;
    }
}
