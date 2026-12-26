# split_bill

split_bill(total: Int, people: Int) -> List[Int]

Split a bill, given in cents, between people. Everyone pays a whole number of
cents. When the total does not divide evenly, the first people in the list each
pay one cent more until the remainder is covered. The total is never negative
and there is always at least one person.

## Examples

- split_bill(10, 2) == [5, 5]
