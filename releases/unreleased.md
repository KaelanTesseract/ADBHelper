# Unreleased

- Comp Builder: right-click the boss in the team header to see its skills.
- Daily: a step that fails no longer stops the Daily. The error is logged, the game goes back to the main screen and the Daily goes on with the next step; at the end it lists the steps that failed. The Daily still stops when you press Stop, when the device stays unreachable after the reconnect attempts, or when the game cannot be restarted.
- Collect Affinity: when a tap opens the hero's 3D model view instead of the next hero, ADBHelper closes the view with Back and tries that hero again. If the next hero still does not open, ADBHelper goes back to the hero list and continues with the heroes it has not visited yet.
- Starting the Daily right after the emulator booted no longer stops with "Can't find service: package"; ADBHelper waits until Android is ready. Stop also ends this wait right away.
- Battle Pass rewards: a pass with nothing left to claim (for example Fabled Road) is recognized again instead of stopping with "The reward screen could not be verified".
- Emporium: the weekly "Confirm to use Diamonds?" prompt is confirmed for the planned purchase. If it shows a different amount, nothing is bought and the offer is skipped.
