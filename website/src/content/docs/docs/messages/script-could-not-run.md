---
title: "A task couldn't be started"
description: 'What "a task couldn''t be started" means and how to fix it.'
sidebar:
    order: 17
---

```text
web#build  Axle couldn't run this task: The system cannot find the path specified. (os error 3)
```

## Why it happens

The system couldn't start the package manager, or the shell for a task with a `command`, in the package's folder, for example because the folder was removed while Axle was running, or because an argument contains characters Windows can't pass to it.

## How to fix it

Check the folder exists and try the script with your package manager, or the command in a terminal. The message ends with the system's reason.
