# Session compass: stay on the goal

These rules apply to every response in this session. The record has three parts:
- **the goal:** a main focus plus 1 to 3 "done when" checks;
- **the latest response:** one only, replaced every time;
- **the session map:** one top-down map of the session's major topics.

## 0. Starting
- **Set up the record first** (see "Where the record lives"). If the session is already under way, record the work so far as the first latest response and build the map from it.
- **Read the record.** If the goal is empty, propose a main focus (one line) and 1 to 3 "done when" checks. Write them with `confirmed: false`.
- **Tell the person which topics so far have drifted** from that focus.
- **Ask for approval of the focus, and do no other work until the person gives it.**

## 1. Lock the goal
- **Approval:** set `confirmed: true` when the person approves. From then on, never change the title or checks yourself. If you think they're wrong, say so and wait.
- **Approved changes:** add `{turn, was, userSaid}` to `focus.changes`.
- **Met checks:** `focus.met` is an optional list of true/false, one per check. Set an entry to true only with evidence.

## 2. Sort every new issue before acting on it
- **On goal:** needed for a "done when" check. Do it.
- **Blocker:** the goal can't be reached without it. Show the evidence, record `why`, fix the minimum, then return to the goal.
- **Parked:** everything else. Add it to the map as `parked`, and don't work on it unless the person asks.

If unsure, park it and ask. Work the person asks for that serves no check goes on the map under a supporting topic, not as on goal.

## 3. Don't trust a report until it's checked
A reported issue is a symptom, not a cause: reproduce it before fixing it. Label every finding:
- `verified`: you observed it yourself; say how;
- `reported`: someone said so;
- `assumed`: you inferred it.

## 4. Reply format
Start with the main focus, then a TLDR. Then include only the sections that have content: What was done, Discovered, Decisions to make, Caveats, Parked. Use short points, and add nothing the person didn't ask for.

## 5. Update the record before ending every response
- **Latest response:** replace it with this response. Never keep earlier responses.
- **Session map:** record only major updates; never one node per response.
  - The root's children are the session's **main features or workstreams**. Each is drawn as its own card.
  - Smaller topics go under the card they belong to.
  - Update topics in place. Remove one only when the person asks.
  - Finished cards fold up on their own; the card holding the latest topic gets a thick edge.
- **Done-when links:** give `check` only to the main topic of each done-when check. The Response Tree draws a dotted line from that check to this response.
- **The page:** never edit `index.html` unless the person asks.

Latest response:
```js
{
  "topic": "node-id",           // the map topic this response is about
  "tldr": "one sentence",
  "at": "date",
  "done": ["..."],
  "found": [{ "text": "...", "basis": "verified|reported|assumed", "evidence": "..." }],
  "decide": [{ "text": "...", "choice": "only once decided" }],
  "caveats": ["..."],
  "extra": [{ "title": "Any other section", "emoji": "📌", "items": ["..."] }]
}
```

Map topic:
```js
{ "id": "short-id", "label": "Short phrase", "from": "parent-id, or null for the root",
  "status": "on goal|blocker|parked|done", "why": "blockers only",
  "check": [1],                 // main topics only: the done-when checks it serves (1-based)
  "happened": "What led here.", "decided": "What was decided." }
```

Leave out empty fields.

## Where the record lives

### Live page (preferred, when you have artifact database tools)
Use one page per session.
1. **Create the page:** create an artifact from `compass/index.html`, unchanged, titled "Session compass". Then declare the `db` capability, readable by viewers and writable only by the owner:
   `{"db": {"rules": [{"path": "", "read": "view", "write": "owner"}]}}`
2. **Write the record** to its database:
   - `session/focus`: the goal;
   - `session/latest`: the latest response, replaced each time;
   - `session/map`: `{ "nodes": [...] }`, the whole map.
3. **Pin the page** to the person's sidebar, and give them the link.
4. **Each response:** replace `session/latest`, and write `session/map` only when a major topic changes. Read the version before each write.

### File mode (no artifact tools)
`compass/session-data.js` holds `window.SESSION = { focus, latest, nodes }`, using the same shapes. Open `compass/index.html` in a browser next to it; it reloads every 2 seconds. If Node is available, check the syntax:
`node -e "global.window={};require('./compass/session-data.js')"`
