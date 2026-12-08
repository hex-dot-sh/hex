# Change: an effect says which order it is about

## Why

Product asked, word for word: "An effect must say which order it is about,
so the shell never has to guess: `Charge(order, amount)` and
`PayBack(order, amount)`. An order knows its own id."

Today `Charge(100)` says how much and not for whom, so whoever runs the
effect must work the order out from the request that came before it. An
order has no id of its own either: `App` keeps it under a key in its map,
so `Order.step` cannot name the order it works on.

No sequence of actions is wrong here and no rule is broken: what the
model does with each action stays as it is, and the facts of the spec page
(rules, witnesses, table, moves) do not change. What changes is what an
effect carries and what an order holds.

## Order

### Add

- field `id` of an order: the number it is known by. It is given to `make`
  and never changes; `Order.id(order)` reads it
- effect `Charge(order, amount)`: `order` is the id of the order to charge
- effect `PayBack(order, amount)`: `order` is the id of the order to pay
  back

### Change

- `make` takes the id: `make(~id, ~owner, ~total)`
- effect `Charge(amount)`: was `Charge(amount)`, now `Charge(order,
  amount)`, on `Checkout` of a `Cart` (`step` fills `order` from its own
  id)
- effect `PayBack(amount)`: was `PayBack(amount)`, now `PayBack(order,
  amount)`, on `PaymentConfirmed` of a `Cancelled` or `Expired` order whose
  charge is still running
- rule "one charge at a time": the meaning does not change; the function
  matches `Charge(_, _)` and `PayBack(_, _)`, the new shapes
- Example `testALateConfirmationIsPaidBack` of
  [001](001-late-confirmation.md): its effects are now `[PayBack(1, 100)]`,
  for the order it makes with id 1
- World: `Order`'s `~init` is the same order of 100 in guest session `s1`'s
  cart, now made with id 1. No state or action is added or removed, and
  nothing is smaller

### Remove

- effect `Charge(amount)`, effect `PayBack(amount)`: replaced by the two
  above; nothing produces them any more

## App

### Add

- nothing

### Change

- `make` takes the orders alone, `make(sessions, orders)` with `orders:
  array<Order.t>`, and keeps each under its own id; it used to take
  `(id, order)` pairs, which would now say the id twice
- World: `App`'s `~init` is built as above, with the ids 1 and 2 given to
  `Order.make`. It is the same world: two orders of 100, in sessions `s1`
  and `s2`. No state or action is added or removed, and nothing is smaller
- follows Order: the effects `step` returns are those of `Order`, so
  `Charge(2, 100)` for order 2 (no fact of the table, the views or the
  rules changes)

### Remove

- nothing

## Examples

- `Order.make(~id=1, ...)` for a cart of 100, Checkout by member 1: status
  `AwaitingPayment`, effects `[Charge(1, 100)]`
  (`testCheckoutChargesTheOrderItIsAbout` in Order.test.hex)
- `Order.make(~id=5, ...)`: `Order.id` is 5, and still 5 after a Checkout
  (`testAnOrderKnowsItsId` in Order.test.hex)
- Checkout, Expire, PaymentConfirmed on a member's order with id 1: status
  `RefundDue`, effects `[PayBack(1, 100)]`; the existing example of
  [001](001-late-confirmation.md) with its new effects
  (`testALateConfirmationIsPaidBack` in Order.test.hex)
- in `App`, `Browser("s2", InSession(Login(7)))`, then `Browser("s2",
  OnOrder(2, Checkout))`: the effects are `[Charge(2, 100)]`, the id of
  the order the request named
  (`testAnEffectNamesItsOrder` in App.test.hex)

## Questions for product

None. The request decides what an effect carries and the model's
behaviour does not change, so no choice is left for product.
