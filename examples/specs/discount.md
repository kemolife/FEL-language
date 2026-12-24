# discount

discount(price: Float, percent: Int) -> Float

Return the price after a percentage discount. A percent below 0 counts as 0,
and a percent above 100 counts as 100. Do not round the result.

## Examples

- discount(200.0, 10) == 180.0
- discount(19.99, 0) == 19.99
- discount(50.0, 100) == 0.0
- discount(50.0, 150) == 0.0
- discount(50.0, -20) == 50.0

## Invariants

- for price: Float, percent: Int, price < 0.0 || discount(price, percent) <= price
