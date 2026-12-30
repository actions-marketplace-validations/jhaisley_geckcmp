"""A tiny safe evaluator for the integer expressions in plugin sources (enum values).

The comparison tools read enum values like `kParamType_A | kParamType_B` or `1 << 4` out of
source code cloned from other projects, so they must not hand that text to Python's `eval`.
This accepts only integer literals, names looked up in the given dict, parentheses, unary
`+ - ~`, and the binary operators `+ - * << >> | & ^`. Anything else raises ValueError.
"""
import ast
import operator

_BINARY = {
    ast.Add: operator.add,
    ast.Sub: operator.sub,
    ast.Mult: operator.mul,
    ast.LShift: operator.lshift,
    ast.RShift: operator.rshift,
    ast.BitOr: operator.or_,
    ast.BitAnd: operator.and_,
    ast.BitXor: operator.xor,
}
_UNARY = {ast.UAdd: operator.pos, ast.USub: operator.neg, ast.Invert: operator.invert}
_MAX_LEN = 500
_MAX_SHIFT = 64


def safe_eval(expr, names):
    """The integer value of `expr`, with identifiers looked up in `names`."""
    expr = expr.strip()
    if len(expr) > _MAX_LEN:
        raise ValueError("expression too long")
    return _eval(ast.parse(expr, mode="eval").body, names)


def _eval(node, names):
    if isinstance(node, ast.Constant):
        if type(node.value) is int:
            return node.value
        raise ValueError("only integer literals are allowed")
    if isinstance(node, ast.Name):
        v = names[node.id]
        if type(v) is not int:
            raise ValueError("%s is not an integer" % node.id)
        return v
    if isinstance(node, ast.UnaryOp) and type(node.op) in _UNARY:
        return _UNARY[type(node.op)](_eval(node.operand, names))
    if isinstance(node, ast.BinOp) and type(node.op) in _BINARY:
        a, b = _eval(node.left, names), _eval(node.right, names)
        if isinstance(node.op, (ast.LShift, ast.RShift)) and not 0 <= b <= _MAX_SHIFT:
            raise ValueError("shift count out of range")
        return _BINARY[type(node.op)](a, b)
    raise ValueError("unsupported expression")
