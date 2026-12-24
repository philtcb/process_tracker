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
Keep one response tree and one session map, nothing else.
- **Latest response:** replace it with this response. Never keep earlier responses.
- **Session map:** one list of every topic. Add new topics; update changed ones in place; remove a topic only when I ask.
- Never edit `compass/index.html` unless I ask.

Latest response:
```js
{
  "topic": "node-id",           // the map topic this response is about
  "tldr": "one sentence",
  "at": "date and time",
  "done": ["..."],
  "found": [{ "text": "...", "basis": "verified|reported|assumed", "evidence": "..." }],
  "decide": [{ "text": "...", "choice": "only once decided" }],
  "caveats": ["..."],
  "extra": [{ "title": "Any other section", "emoji": "📌", "items": ["..."] }]
}
```

Map topic:
```js
{ "id": "short-id", "label": "Short phrase", "from": "parent-id or null for the root",
  "status": "on goal|blocker|parked|done", "why": "blockers only",
  "check": [1],                 // the done-when checks it serves (1-based); drawn as dotted lines
  "happened": "What led here.", "decided": "What was decided" }
```

Leave out empty fields. `focus.met` is an optional list of true/false per done-when check.

## Live page (Claude with artifact database tools only)
Write to the live page's database instead of the file: `session/focus` (the goal), `session/latest` (the latest response, replaced each time) and `session/map` (`{ "nodes": [...] }`, the whole map). Use one page per project.

## File mode
`compass/session-data.js` holds `window.SESSION = { focus, latest, nodes }` with the same shapes. If Node is available, check the syntax: `node -e "global.window={};require('./compass/session-data.js')"`
