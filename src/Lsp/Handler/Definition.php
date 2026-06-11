<?php
declare(strict_types=1);
namespace Fel\Lsp\Handler;

use Fel\Lsp\{DocumentStore, AstLocator, Position, Symbols};

final class Definition {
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

        // Prefer the nearest declaration at or before the usage (so a parameter
        // shadows an outer let of the same name). Declarations are scanned in
        // source order; keep the last one that starts before the usage.
        $usageLine = $id->token->line;
        $usageCol  = $id->token->col;
        $best = null;
        foreach ((new Symbols())->declarations($ast) as $decl) {
            if ($decl['name'] !== $id->value) {
                continue;
            }
            $t = $decl['token'];
            $before = $t->line < $usageLine
                || ($t->line === $usageLine && $t->col <= $usageCol);
            if ($before) {
                $best = $decl;
            } elseif ($best === null) {
                $best = $decl; // forward reference (e.g. recursion) — fall back
            }
        }
        if ($best === null) {
            return null;
        }

        $tok   = $best['token'];
        $start = Position::fromLexer($tok->line, $tok->col);
        $end   = ['line' => $start['line'], 'character' => $start['character'] + strlen($best['name'])];
        return ['uri' => $uri, 'range' => ['start' => $start, 'end' => $end]];
    }
}
