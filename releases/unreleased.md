# Unreleased

- Comp Builder: right-click the boss in the team header to see its skills.
- Daily: a step that fails no longer stops the Daily. The error is logged, the game goes back to the main screen and the Daily goes on with the next step; at the end it lists the steps that failed. The Daily still stops when you press Stop, when the device stays unreachable after the reconnect attempts, or when the game cannot be restarted.
- Collect Affinity: when a tap opens the hero's 3D model view instead of the next hero, ADBHelper closes the view with Back and tries that hero again.
- Starting the Daily right after the emulator booted no longer stops with "Can't find service: package"; ADBHelper waits until Android is ready.
