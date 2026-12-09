# Change: the world's order requests are listed by their type

## Why

`App`'s world wrote the seven order requests by hand, `[Checkout, Cancel,
Expire, Ship, PaymentConfirmed, PaymentFailed, RefundDone]`, so a request
added to `orderRequest` later would be missing from the world until
someone remembered the list: every rule would still hold, without ever
trying it. `Formal.values()` lists every constructor of the type instead,
in the order they are declared, which is the order the list had.

No sequence of actions is wrong here and no rule is broken: the world
holds the same actions in the same order, so the facts of the spec page
(rules, witnesses, table, views) do not change.

## App

### Add

- `@deriving(Values)` on `orderRequest`: its values can be listed, in the
  order its constructors are declared

### Change

- World: `App`'s `~actions` take the order requests from
  `Formal.values()` of `orderRequest`, and each of them for orders 1 and
  2 as before. It is the same world: the same 68 actions in the same
  order. No state or action is added or removed, and nothing is smaller

### Remove

- nothing

## Examples

- nothing: the summary lines of `hex test` and the goldens are the same
  as before the change

## Questions for product

None. The model's behaviour does not change, so no choice is left for
product.
