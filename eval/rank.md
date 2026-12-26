# rank

rank(scores: List[Int]) -> List[Int]

Return the rank of each score, in the same order as the input. The highest score
has rank 1. Equal scores share a rank, and the ranks after them are skipped: two
scores at rank 1 are followed by rank 3.

## Examples

- rank([10, 30, 20]) == [3, 1, 2]
- rank([]) == []

## Invariants

- for s: List[Int], len(rank(s)) == len(s)
