# Questions for product

Each question came from a trace the checker found. None is decided: where
the model needs an answer for its rules to hold, it has a provisional one,
marked `PROVISIONAL` in the code, and a test that pins it, so that the
answer changes in one place when product decides.

## 1. A member logs in from two browsers, each with a guest cart

Rule broken: "a member has at most one open order" (`App.test.hex`), with
login only handing the session's orders to the member:

1. `Browser("s1", InSession(Login(7)))`
2. `Browser("s2", InSession(Login(7)))`

Member 7 now has two carts: the one filled in browser `s1` and the one
filled in browser `s2`.

**Provisional answer** (`App.inSession`, `testTwoBrowsersOneMember`): the
cart brought by the latest login wins, and the member's older open orders
are cancelled. After the trace above, order 1 is `Cancelled` and order 2 is
member 7's `Cart`.

Other answers: the older cart wins; both are kept and the rule changes
("at most one cart", not "one open order"); the two are merged (not
modelled: an order here has a total, not items).

## 2. The older order is being charged at the second login

Once the provisional answer cancelled only carts, the checker found the
next trace:

1. `Browser("s1", InSession(Login(7)))`
2. `Browser("s1", OnOrder(1, Checkout))`
3. `Browser("s2", InSession(Login(7)))`

Order 1 is being charged (`AwaitingPayment`) when the second login brings
order 2's cart, so member 7 has two open orders. If the provider then
answers `PaymentFailed`, order 1 goes back to being a cart: a second cart
again.

**Provisional answer** (`testAChargeThatFailsAfterTheSecondLogin`): an
order being charged is cancelled at the login too. If the charge then
fails, it stays `Cancelled`; if it goes through, the order goes to
`RefundDue` and the money goes back, so the member was charged and paid
back without asking for either.

Other answers: an order being charged is never cancelled by a login (and
the rule allows one cart beside one order being charged); or the login
waits, or refuses the guest cart, while a charge runs.

## 3. May the system end a session?

Found by the compiler, not by a trace: once `Session.action` was marked
`@noWildcard`, `App.step` could no longer write `System(InSession(_))`
and had to name `Login` and `Logout` for the system and for the provider.

**Provisional answer** (`App.step`): no. Sessions belong to browsers, and
both are rejected with `NotABrowser`.

Other answers: the system logs an idle session out (a timeout), which
needs the clock in the model; or an admin ends a member's sessions.

## 4. May an admin cancel a paid order?

Found by a choice the model had to make, in change 005 ("a paid order may
be cancelled until it ships, money back"). Before it, an admin could
cancel any order that was not paid yet; the request does not say who may
cancel a paid one, and for an admin that now sets off a pay-back.

**Provisional answer** (`Order.allowed`, `testAnAdminCancelsAPaidOrder`):
yes, as before payment: an admin's `Cancel` on `Paid` goes to `RefundDue`
with `PayBack`.

Other answers: only the member who owns the order cancels a paid one (an
admin's is rejected `NotAllowed`); an admin may, but only with a reason
that the model would have to carry.

## Not modelled yet

- **No admin in `App`:** no browser can become an admin, so shipping is
  checked only in `Order`'s own world, and `App`'s rule "every open order
  can still be closed" counts a paid order as closed.
- **No new cart:** the world starts with one cart per browser; a guest or
  member cannot start another, so "what happens to a second cart" is only
  reached through the two logins above.
