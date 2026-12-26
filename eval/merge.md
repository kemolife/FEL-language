# merge

merge(pairs: List[Int]) -> List[Int]

The list holds intervals as start, end, start, end and so on, in any order. Merge
intervals that overlap or share an end point, and return the result in the same
flat form, sorted by start. Ignore an interval whose end is before its start, and
ignore a last number that has no partner.

## Examples

- merge([1, 3, 2, 5]) == [1, 5]
- merge([5, 6, 1, 2]) == [1, 2, 5, 6]
- merge([]) == []

## Invariants

- for p: List[Int], merge(merge(p)) == merge(p)
