<?php
declare(strict_types=1);
namespace Fel\Lsp\Handler;

use Fel\Lsp\{DocumentStore, AstLocator, Position};
use Fel\Ast\Node\{LetStatement, StructDefinition};
use Fel\Token\Token;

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

        foreach ($this->declarations($ast) as $decl) {
            if ($decl['name'] === $id->value) {
                $tok   = $decl['token'];
                $start = Position::fromLexer($tok->line, $tok->col);
                $end   = ['line' => $start['line'], 'character' => $start['character'] + strlen($decl['name'])];
                return ['uri' => $uri, 'range' => ['start' => $start, 'end' => $end]];
            }
        }
        return null;
    }

    /** @return list<array{name:string,token:Token}> */
    private function declarations(object $program): array {
        $decls = [];
        $walk = function ($node) use (&$walk, &$decls): void {
            if ($node instanceof LetStatement) {
                $decls[] = ['name' => $node->name->value, 'token' => $node->name->token];
            }
            if ($node instanceof StructDefinition) {
                // StructDefinition->name is a plain string; use the statement token for range
                $decls[] = ['name' => $node->name, 'token' => $node->token];
            }
            if (is_array($node)) {
                foreach ($node as $n) { $walk($n); }
                return;
            }
            if (!is_object($node)) { return; }
            $ref = new \ReflectionObject($node);
            foreach ($ref->getProperties(\ReflectionProperty::IS_PUBLIC) as $p) {
                $v = $p->getValue($node);
                if ($v instanceof Token) { continue; }
                if (is_object($v) || is_array($v)) { $walk($v); }
            }
        };
        $walk($program);
        return $decls;
    }
}
