# Headless delay dispatch

For `dump-tree` and `screenshot`, `--delay` simulates the requested milliseconds after startup and before `--exec-lua`. Due timers and visible frame `OnUpdate` scripts run in frames of 1/60 s, as fast as possible; `GetTime()` moves by the frame time and not by the time the machine needed, so the result does not depend on its load. A `Quit()` or `ForceQuit()` request ends the delay early. Without a delay, these commands do not add delay ticks. GUI timing is unchanged.
