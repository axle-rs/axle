# axle-ui

Axle's terminal output: colours, error and warning messages, the labelled output of a run, including tasks replayed from the cache and persistent tasks becoming ready, and the terminal UI that `axle run` shows by default. `LogFile` writes the same labelled output and the summary to the file `--log-file` names, without colours; under the terminal UI it writes each task's output as the view showed it when the task ends.

`ask` holds the questions Axle asks in a terminal: choosing one of a list, picking several, typing an answer and confirming, each cancelled with Escape or Ctrl+C.
