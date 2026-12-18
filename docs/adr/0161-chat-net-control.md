# ADR-0161: Net control: status, tasks, bulletin acknowledgements and the net table

**Status:** accepted 2026-12-18 (the proposal's step 6); built, tested in the chat service and on
the harness. Not on the air.

## 1. Context

A net control station keeps a list: who is on the net, where each station is, what each was
asked to do, who copied the last bulletin, who answered the roll. On paper this is the net log.
The proposal's mockup puts it in one table beside the conversation.

The record format (ADR-0154) reserved status (kind 10) and task (kind 12) records with their
codes, and the acknowledgement (kind 3) names a message by its counter. Two things were missing:

- An acknowledgement names a message in the sender's series *to the receiver*. A bulletin goes
  to every station, in the sender's broadcast series. Its counter can equal a counter of the
  sender's messages to that station, so an acknowledgement could not say which it meant.
- A task changes hands both ways. The assigned station accepts, finishes or cannot do it; the
  assigner cancels it. A task record that refers to a task must say whose series the task is in.

## 2. Decision

### 2.1 Two flags in the code byte

The top bit of the acknowledgement's kind byte (0x80) says `refers` names a broadcast of the
receiver's. The top bit of the task's state byte (0x80) says `refers` names a task the sender
assigned. The codes keep the low seven bits, so no code changes (`chat-protocol.md` §4.3). A
task record with no `refers` is a new task.

The reference model writes both (`records.ack(..., of_broadcast=True)`,
`records.task(..., by_sender=True)`), and the port reads and writes them byte for byte
(`chat_vectors.json`).

### 2.2 What goes on the air

- A **status** (available, busy, on assignment, away, needs assistance, closing) goes to one
  station or to every station, in a session or a datagram, as the operator chooses.
- A **task** goes to one station. It is assigned with words; the station answers accepted, done
  or unable; the assigner may cancel. A task to every station is refused.
- An **acknowledgement of a bulletin** goes in a datagram to the bulletin's sender, at once,
  and only when the operator asks (ADR-0158's receipts stay automatic; this one is human).

Nothing else is sent. None of these is an automatic transmission.

### 2.3 The net table puts nothing on the air

`chat.net` builds the table from the journal and the stations heard list, each time it is asked:

- **Rows**: the incident's net list in its order (`chat.incident {net}`, up to 32 callsigns),
  then every other station that sent a status, a check-in, a task change or a bulletin
  acknowledgement, or answered a roll call, sorted.
- **Last heard and SNR**: the later of the station's last frame heard and its last message.
- **Status**: the latest status or check-in from the station.
- **Assignment**: the latest task between the two stations, in the state its last change left.
- **Bulletin**: the station's acknowledgement of this station's latest bulletin (its latest
  text, form or file to every station; a status is not a bulletin).
- **Roll**: answered, missing (every slot passed) or waiting, for this station's latest roll
  call.

The table is a view, so it cannot disagree with the journal; the harness checks that it does
not.

## 3. Consequences

- Any station can be net control: the table is a view of its own journal.
- A station that never sent anything and is not on the list has no row.
- Two net control stations each see their own bulletins and tasks.

## 4. What it removes

Nothing. Status and task were reserved kinds; the window's "kinds not shown" rule (§7 rule 10)
no longer covers them.

## 5. Criteria

A harness exercise of four hours with seven stations: net control calls the roll, sends
bulletins, assigns tasks, and every station reports status and acknowledges. Pass: no
collision, the net table at the end matches the one computed from each station's history, and
no daemon grows by more than 50 MB of memory, 10 open files or 2 threads.
