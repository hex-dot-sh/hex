# Todo: an architecture, checked with `Formal`

`order` and `jsonstore` check the rules of an app. This example checks the
architecture around one: a todo app that works offline on two devices, and
mails reminders. What is modelled is each component and each message
between them, and what goes wrong is an action like any other: a message
is lost or late, a write is sent twice, a worker dies.

```
 Phone  [copy + outbox] --writes-->  API --> database
 Laptop [copy + outbox] <-answers--   |        |
                                      +-- jobs table --> queue --> 2 workers --> email provider
```

| Module | Checks | Components in its state |
| --- | --- | --- |
| `Sync` | how a todo reaches every device | two devices, each with a copy and an outbox; writes and answers on their way; the server |
| `Reminder` | how a reminder becomes one email | the database with its table of jobs, the queue, two workers, the provider |

Nothing here is a running app: there is no HTTP, storage or screen.

## The decisions

Each module writes its architecture as data (`type design`). The model
check runs the design chosen, and `testEachShortcutBreaksARule` takes one
decision away at a time and pins the rule that breaks, with the length of
the shortest way there. So every decision has its reason in the tests.

| Decision | The shortcut | What breaks | Steps |
| --- | --- | --- | --- |
| An edit stays in the outbox until the server answers | send once and forget | no edit is lost | 3 |
| The screen draws the outbox over the server's copy | show the last copy | own edits stay on screen | 5 |
| The server takes each edit id once | run every request | one add makes one todo | 5 |
| A write says what changed | send the whole todo | every edit taken counts | 11 |
| A deleted todo leaves a mark | remove the row, insert on write | a deleted todo stays deleted | 11 |
| A device keeps the newest version | keep the copy that came last | a device never goes back in time | 9 |
| The job is saved with the reminder | save, then publish from memory | a reminder is never forgotten | 2 |
| A job leaves the queue when it is done | when a worker takes it | a reminder is never forgotten | 4 |
| The worker reads the todo again | trust the job | only a reminder that counts is mailed | 5 |
| The provider mails each reminder id once | every call is an email | a reminder is mailed at most once | 9 |

`hex test -v` prints each trace.

## What the check taught

**A mail can cross the finish.** With the design chosen, a user can finish
the todo after the worker looked at it and before the provider is called,
and the email still goes out. `testAMailCanCrossTheFinish` pins that trace
(6 steps). Reading the todo again makes the gap smaller; it cannot close
it. So the promise is "a worker does not go on to mail a reminder that no
longer counts when it looks", and not "no email after you finish".

## Worlds and numbers

| Where | World | Size | Rules |
| --- | --- | --- | --- |
| `Sync` | one todo; the phone adds and renames it, the laptop finishes and deletes it, each once | 32,020 states, 576,360 steps, 24 deep | 5 always, 1 per step, 1 can-still-reach, 3 witnesses |
| `Reminder` | one todo; its reminder is set and moved once; two workers | 1,813 states, 29,008 steps, 19 deep | 2 always, 1 per step, 1 can-still-reach, 2 witnesses |

Both runs check every reachable state of their world. They say nothing of
a larger one (a third device, two edits of one kind on a device), of time
and load, or of code that does not do what the model says.

"All devices agree again" says that it can always still happen, not that
it will: a network that never works again keeps the devices apart.

## Decided here, and yours to change

- A delete wins over an edit made elsewhere, also one made before it.
- Of two names, the one the server took last stays. This world has only
  one device that renames, so no check shows it.
- A finished todo cannot be opened again.

## Try it

```
hex test                # the checks
hex test -v             # with the trace of every shortcut
hex verify --play       # step through the architecture by hand
```

Take a decision away in `chosen` (say `editIds: false` in `Sync.hex`) and
run `hex test`: the trace is what your users would have met.
