<?php
declare(strict_types=1);
namespace Fel\Lsp\Handler;

use Fel\Lsp\DocumentStore;
use Fel\Ast\Node\LetStatement;
use Fel\Token\Token;

final class Completion {
    private const KEYWORDS = [
        'fn', 'let', 'true', 'false', 'if', 'else', 'return', 'while', 'for',
        'in', 'break', 'continue', 'import', 'null', 'try', 'catch', 'throw',
        'match', 'struct', 'interface', 'yield',
    ];

    private const BUILTINS = [
        'display', 'implements', 'len', 'first', 'last', 'rest', 'push', 'type',
        'to_int', 'to_float', 'to_str', 'split', 'join', 'trim', 'upper', 'lower',
        'contains', 'substr', 'pad_left', 'pad_right', 'keys', 'values', 'map',
        'filter', 'reduce', 'range', 'lazy_range', 'count_from', 'take', 'to_array',
        'sqrt', 'pow', 'abs', 'floor', 'ceil', 'round', 'min', 'max', 'log', 'sin',
        'cos', 'tan', 'sort', 'sort_by', 'reverse', 'flatten', 'unique', 'zip',
        'slice', 'concat', 'every', 'some', 'find', 'read_file', 'write_file',
        'readline', 'json_encode', 'json_decode',
    ];

    /** @return list<string> */
    public static function builtinNames(): array {
        return self::BUILTINS;
    }

    /** @return list<array{label:string,kind:int}> */
    public function handle(array $params, DocumentStore $docs): array {
        $items = [];
        foreach (self::KEYWORDS as $k) {
            $items[] = ['label' => $k, 'kind' => 14]; // 14 = Keyword
        }
        foreach (self::BUILTINS as $b) {
            $items[] = ['label' => $b, 'kind' => 3];  // 3 = Function
        }

        $uri = $params['textDocument']['uri'];
        $ast = $docs->ast($uri) ?? $docs->lastGoodAst($uri);
        if ($ast !== null) {
            foreach ($this->letNames($ast) as $name) {
                $items[] = ['label' => $name, 'kind' => 6]; // 6 = Variable
            }
        }
        return $items;
    }

    /** @return list<string> */
    private function letNames(object $program): array {
        $names = [];
        $walk = function ($node) use (&$walk, &$names): void {
            if ($node instanceof LetStatement) {
                $names[] = $node->name->value;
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
        return array_values(array_unique($names));
    }
}
