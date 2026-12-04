# Questions for product

Each question came from a trace the checker found or from a choice the
model had to make. None is decided: the model does something, and a test
says what, so that the answer changes in one place when product decides.

## 1. A downgrade while the user has more collections than the free plan allows

The free plan allows one collection, the paid plan two. With the rule "a
user has no more collections than their plan allows", the checker finds,
after 5 steps (`testQuestionADowngradeOverTheLimit` in `App.test.hex`):

1. `Browser("b1", Login(1))`
2. `Browser("b1", Upgrade)`
3. `Browser("b1", NewCollection("a"))`
4. `Browser("b1", NewCollection("b"))`
5. `Browser("b1", Downgrade)`

User 1 is on the free plan with two collections.

**What the model does now:** it takes the downgrade and keeps both
collections; the user can still log into both, and cannot create a third.
So the rule checked in `App` is the weaker "a collection is created only
within the plan", and the test above pins the trace.

Other answers: refuse the downgrade until the user is within the limit;
take it and make the collections over the limit read-only, or keep only
the oldest; delete them after a grace period (which would need the clock
in `Billing`).

## 2. Does the quota count the entries kept, or the entries logged?

A collection holds two entries here (`quota` in `Trail.hex`). The model
counts the entries a collection keeps, so a sweep makes room
(`testQuestionASweepMakesRoom` in `Trail.test.hex`):

1. `Create(1, "app")`
2. `Log(1, {owner: 1, name: "app"}, 0, Str("hello"))`
3. `Log(1, {owner: 1, name: "app"}, 0, Str("hello"))`: the collection is
   full, and another `Log` is refused with `QuotaFull`
4. `Tick`
5. `Tick`
6. `Sweep`: both entries are older than the retention, and go
7. `Log(1, {owner: 1, name: "app"}, 2, Str("hello"))`: taken

If the quota is what the user pays for, it may rather be entries logged per
month, which needs a period in the state and a `Tick` that resets it.

## Not modelled yet

- The plan sets the number of collections only; the quota and the
  retention are the same for both plans.
- Reading a summary is a query (`Trail.read`), not a step: the rule "a user
  reads only their own summaries" checks it in every state of `Trail`'s
  world, but `App` does not check reads made with an API key, which `App`
  does not offer.
