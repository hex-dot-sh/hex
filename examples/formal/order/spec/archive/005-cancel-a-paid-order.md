# Change: a paid order may be cancelled until it ships, and the money goes back

## Why

Product asked: "a paid order may be cancelled until it ships, money back".
Today the table of `Order` refuses it: `Cancel` on `Paid` is rejected
`AlreadyPaid` for the member who owns the order and for an admin, so the
only way out of `Paid` is `Ship`.

## Order

### Add

- rule "a shipped order is never cancelled": no `Cancel` is accepted on a
  `Shipped` order, by anyone
- witness "a paid order can be cancelled and paid back": some `Cancel` on a
  `Paid` order is accepted and returns `PayBack`

### Change

- `Cancel` by the member who owns it on `Paid`: was rejected `AlreadyPaid`,
  now goes to `RefundDue` with the effect `PayBack(order, captured)`
- `Cancel` by an admin on `Paid`: was rejected `AlreadyPaid`, now goes to
  `RefundDue` with the effect `PayBack(order, captured)` (provisional,
  question 4)
- the meaning of action `Cancel`: was "The owner or an admin cancels the
  order before it is paid.", now "The owner or an admin cancels the order
  before it ships; money already taken goes back."
- the meaning of status `RefundDue`: was "A payment came in after the order
  was closed; the money goes back.", now "The order was closed with money
  taken (a payment came in after it was closed, or a paid order was
  cancelled); the money goes back."

### Remove

- error `AlreadyPaid`: nothing rejects with it any more (its line in the
  status codes of `shell/Routes.hex` goes with it)

## App

### Change

- follows Order: in the views "order 1" and "order 2", the move
  `Paid -[Browser OnOrder Cancel]-> RefundDue`, by the member who owns the
  order

## Examples

- Checkout, PaymentConfirmed, Cancel by member 1: status `RefundDue`,
  effect `PayBack(1, 100)`; then RefundDone: status `Refunded`
  (`testAPaidOrderIsCancelledAndPaidBack` in Order.test.hex)
- Checkout, PaymentConfirmed, Ship by an admin, Cancel by member 1:
  rejected `AlreadyShipped` (`testAShippedOrderIsNotCancelled` in
  Order.test.hex)
- Checkout, PaymentConfirmed, Cancel by an admin: status `RefundDue`,
  effect `PayBack(1, 100)` (`testAnAdminCancelsAPaidOrder` in
  Order.test.hex; provisional, question 4)

## Questions for product

- question 4 in [questions.md](../questions.md): may an admin cancel a
  paid order, and so set off the pay-back? Read as decided: the member
  who owns the order may (the one the request is about); a guest never
  owns a paid order (checkout needs a login), and the system and the
  provider may not cancel at all, as today.
