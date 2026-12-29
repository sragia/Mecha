# Packets between agents

Only agents read these. No prose, no summary for a person, nothing left out to be short. The main session turns them into a report.

- A packet is one JSON file: `.claude/work/<task>/<agent>-<n>.json` (not in git), or the path that the brief names.
- The final message is only: `{"packet": "<absolute path>", "status": "done|partial|blocked"}`.
- The next agent gets the paths of all earlier packets of the task, not a retelling. It reads them before it searches for itself.
- Leave out a field that has nothing in it. Add fields when something does not fit.

```
{ "task": "", "agent": "", "status": "done|partial|blocked",
  "base": "<commit the work started from>",
  "request": "<the user's own words, verbatim>",
  "facts":     [{ "claim": "", "at": "path:line", "source": "measured|docs|code|INFERRED", "quote": "<exact text if wording matters>" }],
  "decisions": [{ "what": "", "why": "", "rejected": [{ "option": "", "why": "" }], "sure": true }],
  "contracts": [{ "name": "", "signature": "", "at": "path:line", "affects": ["path"] }],
  "changes":   [{ "file": "", "symbols": [""], "what": "" }],
  "dropped":   [{ "what": "", "was_at": "path:line", "why": "" }],
  "checks":    [{ "command": "", "exit": 0, "failures": [{ "name": "", "message": "<verbatim>", "on_base": "passes|fails|unknown" }] }],
  "not_checked": [""],
  "open":      [{ "question": "", "needs": "user|agent|client", "at": "path:line" }],
  "todo":      [{ "file": "", "what": "", "why": "" }] }
```

Error messages, signatures, names and numbers are copied, never described. Logs that are long stay in a file; give its path.
