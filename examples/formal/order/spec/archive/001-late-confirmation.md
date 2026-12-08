# Change: a payment confirmation that comes late

## Why

The checker found this sequence in the first model:

1. Checkout(Member(1)), to AwaitingPayment
2. Cancel(Member(1)), to Cancelled
3. PaymentConfirmed(Provider), rejected: Closed

The provider has taken the money, but the order refuses its news, so that
money is recorded nowhere. The same happens when the order expires first.

## Order

### Add

- status `RefundDue`: money was taken for an order already closed, and is
  being paid back
- status `Refunded`: the money is back
- action `RefundDone`, by the Provider: from `RefundDue` to `Refunded`
- effect `PayBack(amount)`
- error `NoRefundRunning`
- witness "money taken by mistake can come back": money taken by mistake
  can come back in full

### Change

- `PaymentConfirmed` on a `Cancelled` or `Expired` order whose charge is
  still running: was rejected, now goes to `RefundDue` with the effect
  `PayBack`
- `PaymentFailed` on a `Cancelled` or `Expired` order whose charge is still
  running: was rejected, now accepted, and the charge is closed
- rule "money taken has a purpose": `RefundDue` is a purpose too
- rule "the provider's news is never refused": holds for `RefundDone` too

### Remove

- nothing

## Examples

- Checkout, Expire, PaymentConfirmed: status `RefundDue`, effect
  `PayBack(100)`; then RefundDone: status `Refunded`
  (`testALateConfirmationIsPaidBack` in Order.test.hex)
