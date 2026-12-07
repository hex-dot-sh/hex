# Change: a guest fills a cart, then logs in

## Why

A guest may have a cart before logging in. After the login, that cart must
belong to the member.

## Actor

### Add

- nothing

### Change

- `Guest` becomes `Guest(sessionId)`

### Remove

- nothing

## Session (new)

### Add

- statuses `Anonymous`, `LoggedIn(member)`
- actions `Login(member)`, `Logout`
- `actor`: the actor is computed from the session, not sent from outside

### Change

- nothing

### Remove

- nothing

## Order

### Add

- owner `BySession(sessionId)` or `ByMember(member)`; it used to be always a
  member
- action `Claim(Guest(session), member)`, by the guest who owns the order:
  the owner changes, the status stays. It happens only at login: the
  requests `App` takes have no `Claim`
- error `LoginRequired`: a guest presses Checkout on the cart of their own
  session
- rule "a guest never checks out"

### Change

- `Cancel`: a guest may cancel the cart of their own session
- rule "a guest changes nothing" becomes "a guest touches only their own
  order"

### Remove

- nothing

## App (new)

### Add

- one `step` for every session and order, from where an action came
  (`Browser(sessionId, request)`, `System(request)`, `Provider(request)`)
- rule "a session that logged in owns no guest order"
- rule "a member has at most one open order": open means `Cart` or
  `AwaitingPayment`
- witness "a guest's cart is paid after login"

### Change

- nothing

### Remove

- nothing

## Questions for product

The checker found two sequences in which a member ends up with two open
orders. They are questions 1 and 2 in [questions.md](../questions.md), with
their traces. What `App` does now is a provisional policy, put in so that
the rules hold, not a decision: the cart brought by the login wins, and
the member's older open orders are cancelled, one being charged included
(its money then goes back through `RefundDue`).
