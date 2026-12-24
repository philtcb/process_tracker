# Session rules: stay on the goal

These apply to every response in this project.

## 1. Lock the goal
- Start by reading `compass/session-data.js`. If `focus.title` is empty, propose the main focus (one line) and 1 to 3 "done when" checks, write them with `confirmed: false`, and ask me to approve them.
- Set `confirmed: true` when I approve. After that, never change the title or checks yourself. If you think they are wrong, say so and wait. When I approve a change, add `{turn, was, userSaid}` to `focus.changes`.

## 2. Sort every new issue before acting on it
- **On goal**: needed for a "done when" check. Do it.
- **Blocker**: the goal cannot be reached without it. Show the evidence, record `why`, fix the minimum, then return.
- **Parked**: everything else. Add a `parked` node and do not work on it.

If unsure, park it and ask.

## 3. Do not trust a report until checked
A reported issue is a symptom, not a cause. Reproduce it before fixing. Label every finding `verified` (you observed it; say how), `reported` (someone said so) or `assumed` (you inferred it).

## 4. Reply format
Main focus, then TLDR, then only the sections that have content: What was done / Discovered / Decisions to make / Caveats / Parked. Short points. No unrequested additions.

## 5. Update the record before ending every response
Append one object to `turns` in `compass/session-data.js`, above the marker line, and end it with a comma. Never edit `compass/index.html` or past turns. If Node is available, check the syntax: `node -e "global.window={};require('./compass/session-data.js')"`

```js
{
  "n": 1,                       // previous n + 1
  "topic": "node-id",           // the node this response is about
  "tldr": "one sentence",
  "done": ["..."],
  "found": [{ "text": "...", "basis": "verified|reported|assumed", "evidence": "..." }],
  "decide": [{ "text": "...", "choice": "only once decided" }],
  "caveats": ["..."],
  "extra": [{ "title": "Any other section", "emoji": "📌", "items": ["..."] }],
  "nodes": [{ "id": "short-id", "label": "Short phrase", "from": "parent-id",
              "status": "on goal|blocker|parked|done", "why": "blockers only",
              "happened": "What led here.", "decided": "What was decided" }]
},
```

Leave out empty fields. `nodes` lists only new or changed topics. The first turn adds the root node with `"from": null`. To change a node, repeat its `id` with the changed fields. Staying on a topic needs only `topic`.

## Live page (Claude with artifact database tools only)
Instead of the file, write the goal to `session/focus` and turns to `turns/t001`, `turns/t002`, and so on, in the live page's database. Use one page per project.
