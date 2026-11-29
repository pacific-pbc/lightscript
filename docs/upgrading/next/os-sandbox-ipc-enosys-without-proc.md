---
kind: behaviour
fix: none
pr: 22395
---

# Under the OS sandbox, a program without `proc` gets ENOSYS from System V IPC and POSIX message queues

1. What changed. A program run with `lsc run --os-sandbox`, or a child
   started with `proc.start(..., confine: grants)`, whose grants leave
   out `proc` now gets ENOSYS from System V IPC (`shmget`, `shmat`,
   `shmctl`, `shmdt`, `semget`, `semop`, `semctl`, `semtimedop`,
   `msgget`, `msgsnd`, `msgrcv`, `msgctl`) and POSIX message queues
   (`mq_open`, `mq_unlink`, `mq_timedsend`, `mq_timedreceive`,
   `mq_notify`, `mq_getsetattr`), as on a kernel built without them.
   These reach other processes of the same user by key, id or name, and
   no Landlock right holds them. With `proc` they work as before.
2. What they see. A native child that uses them, such as a database
   that makes System V shared memory, gets ENOSYS ("Function not
   implemented") from the call where it got an answer before. No
   LightScript program sees it: the runtime makes none of these calls.
3. Who it hits. Native children started under `confine:` without `proc`
   that use System V IPC or POSIX message queues. Our tools start none.
4. What to do. Grant `proc` to a child that needs them.

## Behaviour change

A confined child without `proc` gets ENOSYS from these calls where it
got the kernel's answer. Not loud: ☑️ the calls are made by a native
child, at run time, through the kernel, so no compile error of the
program that starts it can reach them, as for the keyrings;
`confine:`'s contract (the child "can do no more than those grants")
already said other processes were out of reach, and tests/os_sandbox.rs
holds the new behaviour.
