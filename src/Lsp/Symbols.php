<?php
declare(strict_types=1);
namespace Fel\Lsp;

use Fel\Ast\Node\{
    Program, LetStatement, StructDefinition, InterfaceDefinition,
    MethodDefinition, FunctionLiteral, Identifier
};
use Fel\Token\Token;

/**
 * Extracts named symbols from a FEL AST. Shared by Definition, Completion,
 * and DocumentSymbol so symbol discovery lives in one place.
 *
 * A symbol is: array{name:string, kind:string, token:Token, detail:string,
 *              children?:list<symbol>}
 * `kind` is a FEL-level label ('variable','function','struct','field',
 * 'interface','method','parameter'); map to LSP SymbolKind where needed.
 */
final class Symbols {
    /** Hierarchical top-level symbols (for documentSymbol / outline). */
    public function topLevel(Program $program): array {
        $out = [];
        foreach ($program->statements as $stmt) {
            $out = array_merge($out, $this->symbolsFor($stmt, true));
        }
        return $out;
    }

    /**
     * Flat name→declaration list (for go-to-definition). Includes lets,
     * structs, interfaces, methods, and function/method parameters.
     * @return list<array{name:string,token:Token}>
     */
    public function declarations(Program $program): array {
        $decls = [];
        $this->walk($program, function ($node) use (&$decls): void {
            if ($node instanceof LetStatement) {
                $decls[] = ['name' => $node->name->value, 'token' => $node->name->token];
            } elseif ($node instanceof StructDefinition) {
                $decls[] = ['name' => $node->name, 'token' => $node->token];
            } elseif ($node instanceof InterfaceDefinition) {
                $decls[] = ['name' => $node->name, 'token' => $node->token];
            } elseif ($node instanceof MethodDefinition) {
                $decls[] = ['name' => $node->name, 'token' => $node->token];
                foreach ($node->parameters as $p) {
                    if ($p instanceof Identifier) {
                        $decls[] = ['name' => $p->value, 'token' => $p->token];
                    }
                }
            } elseif ($node instanceof FunctionLiteral) {
                foreach ($node->parameters as $p) {
                    if ($p instanceof Identifier) {
                        $decls[] = ['name' => $p->value, 'token' => $p->token];
                    }
                }
            }
        });
        return $decls;
    }

    /**
     * Struct fields + method names, deduped (for member completion after `.`).
     * @return list<array{label:string,kind:int}>
     */
    public function memberNames(Program $program): array {
        $fields = [];
        $methods = [];
        $this->walk($program, function ($node) use (&$fields, &$methods): void {
            if ($node instanceof StructDefinition) {
                foreach ($node->fields as $f) { $fields[$f] = true; }
            } elseif ($node instanceof InterfaceDefinition) {
                foreach ($node->methods as $m) { $methods[$m] = true; }
            } elseif ($node instanceof MethodDefinition) {
                $methods[$node->name] = true;
            }
        });
        $out = [];
        foreach (array_keys($fields) as $f)  { $out[] = ['label' => $f, 'kind' => 5]; }  // 5 = Field
        foreach (array_keys($methods) as $m) { $out[] = ['label' => $m, 'kind' => 2]; }  // 2 = Method
        return $out;
    }

    /**
     * Map of function name -> ordered parameter names, for signature help.
     * Covers `let f = fn(...)` bindings and method definitions.
     * @return array<string, list<string>>
     */
    public function functionSignatures(Program $program): array {
        $sigs = [];
        $this->walk($program, function ($node) use (&$sigs): void {
            if ($node instanceof LetStatement && $node->value instanceof FunctionLiteral) {
                $sigs[$node->name->value] = $this->paramNames($node->value->parameters);
            } elseif ($node instanceof MethodDefinition) {
                $sigs[$node->name] = $this->paramNames($node->parameters);
            }
        });
        return $sigs;
    }

    /** @return list<string> */
    private function paramNames(array $parameters): array {
        $names = [];
        foreach ($parameters as $p) {
            if ($p instanceof Identifier) { $names[] = $p->value; }
        }
        return $names;
    }

    /** Top-level symbols produced by a single statement. */
    private function symbolsFor($stmt, bool $topLevel): array {
        if ($stmt instanceof LetStatement) {
            $isFn = $stmt->value instanceof FunctionLiteral;
            return [[
                'name'   => $stmt->name->value,
                'kind'   => $isFn ? 'function' : 'variable',
                'token'  => $stmt->name->token,
                'detail' => $isFn ? 'fn' : 'let',
            ]];
        }
        if ($stmt instanceof StructDefinition) {
            $children = array_map(
                fn($f) => ['name' => $f, 'kind' => 'field', 'token' => $stmt->token, 'detail' => ''],
                $stmt->fields
            );
            return [[
                'name' => $stmt->name, 'kind' => 'struct', 'token' => $stmt->token,
                'detail' => 'struct', 'children' => $children,
            ]];
        }
        if ($stmt instanceof InterfaceDefinition) {
            $children = array_map(
                fn($m) => ['name' => $m, 'kind' => 'method', 'token' => $stmt->token, 'detail' => ''],
                $stmt->methods
            );
            return [[
                'name' => $stmt->name, 'kind' => 'interface', 'token' => $stmt->token,
                'detail' => 'interface', 'children' => $children,
            ]];
        }
        if ($stmt instanceof MethodDefinition) {
            return [[
                'name'   => $stmt->name,
                'kind'   => 'method',
                'token'  => $stmt->token,
                'detail' => "({$stmt->receiverVar} {$stmt->receiverType})",
            ]];
        }
        return [];
    }

    /** Depth-first walk invoking $visit on every AST node. */
    private function walk($node, callable $visit): void {
        $visit($node);
        if (is_array($node)) {
            foreach ($node as $n) { $this->walk($n, $visit); }
            return;
        }
        if (!is_object($node)) { return; }
        $ref = new \ReflectionObject($node);
        foreach ($ref->getProperties(\ReflectionProperty::IS_PUBLIC) as $p) {
            $v = $p->getValue($node);
            if ($v instanceof Token) { continue; }
            if (is_object($v) || is_array($v)) { $this->walk($v, $visit); }
        }
    }
}
