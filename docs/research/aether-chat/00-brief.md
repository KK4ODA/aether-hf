# Aether Chat: the brief

*The author's brief of 2026-12-18, kept as given. The design that answers it is [01-proposal.md](01-proposal.md).*

```text
# Aether Chat — Integrated P2P and Emergency Communications Workspace

## 1. Objective

I would like to evolve the existing P2P chat functionality within the Aether modem into a considerably more capable digital radio communications application, tentatively called **Aether Chat**.

Rather than developing a separate application, I want this functionality to become accessible by undocking the existing P2P chat group of windows within Aether. The docked version should remain compact and useful for basic QSOs, modem testing, and troubleshooting. The undocked version should provide a complete, independently resizable communications workspace.

The application should retain the simplicity of VARA Chat while incorporating the most useful capabilities of Ragtime and VarAC, particularly those relevant to ARES operators.

The goal is not to compete on the sheer number of features. It is to build the most intuitive, reliable, and operationally efficient real-time digital radio communications application possible.

It should be equally useful for:

- Casual keyboard-to-keyboard QSOs.
- ARES and RACES deployments.
- Emergency operations centers.
- Public service events and marathons.
- Distributed damage assessments.
- Communications exercises.
- Communications between shelters, hospitals, and command posts.
- Field operations without internet or cellular connectivity.

## 2. Preliminary research and architecture review

Before implementing anything, thoroughly review the current Aether repository:

https://github.com/KK4ODA/aether-hf

Read the relevant architecture documents, ADRs, modem specifications, GUI implementation, P2P protocol, broadcast capabilities, and development roadmap.

Study the following applications for inspiration:

- **Ragtime:** Investigate its integration with Data2G, connected and broadcast messaging, file transfers, selective retransmission, and interface organization.
- **VarAC:** https://www.varac-hamradio.com/
- **VarAC EmComm:** https://www.varac-hamradio.com/emcomm
- **VARA Chat:** https://varamodem.com/
- **Data2G:** https://github.com/arodland/Data2G/
- **FLAMP:** Study its approach to reliable one-to-many file distribution.
- **D-RATS:** Examine its emergency communications workflows, station discovery, and structured messages.

Do not copy source code or reproduce the appearance of these applications. Identify their strongest design principles, weaknesses, and opportunities for differentiation.

For every proposed feature, classify it as:

- Already implemented in Aether.
- Supported by the existing modem but requiring application-level implementation.
- Requiring an application-level protocol extension.
- Requiring a modem or over-the-air protocol modification.
- Not appropriate for Aether Chat.

Avoid duplicating functionality that already exists.

## 3. Fundamental design principles

The application must be:

- Simple enough for a newly trained ARES operator to use.
- Efficient enough for an experienced net control operator.
- Fully functional without internet connectivity.
- Suitable for both Aether HF and Aether FM.
- Optimized for weak-signal and low-throughput RF links.
- Free from artificial restrictions on transfer speeds or functionality.
- Resilient to unexpected disconnections, application crashes, and power interruptions.
- Compatible with existing Aether clients and external applications.
- Consistent with amateur radio regulations.
- Visually polished without unnecessary decoration.

Treat RF airtime as a scarce resource. Do not implement features that generate unnecessary transmissions merely because conventional internet chat applications offer them.

## 4. Docked and undocked operating modes

### Docked mode

Preserve the existing compact P2P chat functionality.

It should continue to provide:

- Station selection.
- Connect and disconnect controls.
- Basic conversation history.
- Message composition and transmission.
- Connection status.
- A clearly identifiable undock button.

Avoid cluttering the existing modem interface.

### Undocked mode

Undocking should expose the full Aether Chat workspace.

The window should:

- Be independently resizable and maximizable.
- Remember its position, size, and panel configuration.
- Support multiple monitors.
- Follow the current Aether visual theme.
- Remain responsive during modem activity.
- Allow the operator to minimize or close the window without accidentally terminating a connection.
- Return seamlessly to docked mode.

Both views must share the same conversation state, message queue, connection state, and underlying services.

Undocking and redocking must never interrupt an active RF session.

Do not create a second modem instance.

## 5. Proposed interface

I envision a modern, compact communications workspace with three primary areas.

### Left panel — Stations and activity

Provide a station directory populated automatically from available modem information.

For each station, display, where available:

- Callsign.
- Time since last heard.
- Most recent SNR.
- Frequency and band.
- Modem type.
- Availability status.
- Tactical designation.
- Favorite status.
- Unread message indicator.

Allow sorting and filtering by callsign, recency, SNR, favorites, incident participation, and message activity.

Distinguish between stations heard recently and stations currently connected. Do not imply that a recently heard station is necessarily available.

Selecting a station should open its conversation history. Connecting to that station must remain an explicit operator action unless an authorized automation has been enabled.

Include an optional compact activity view for heard beacons, CQ calls, broadcasts, and other relevant channel activity.

### Center panel — Conversation

This should be the primary working area.

Provide:

- Clear differentiation between transmitted and received messages.
- Callsigns and tactical identifiers.
- UTC timestamps, with optional local time.
- Persistent conversation history.
- Unread message markers.
- Message priority.
- Delivery status.
- References to previous messages.
- Search.
- Copy and export capabilities.
- Important message pinning.

Use a compact, professional layout. Avoid oversized chat bubbles that waste valuable screen space.

The message composition area should include:

- Multiline text entry.
- Send button.
- Configurable keyboard shortcuts.
- Quick messages and templates.
- File attachment.
- Message priority selection.
- Estimated message size.
- Estimated RF transmission time when sufficient link information is available.

Permit drafting messages while receiving or while the modem is busy.

### Right panel — Operational tools

Provide a collapsible panel with tabs or similarly compact navigation for:

- Incident management.
- Message templates.
- File transfers.
- Station information.
- Transmission queue.
- Link statistics.

This panel should be optional. A user interested only in ragchewing should be able to hide it completely.

### Bottom status bar

Display essential modem information without requiring the operator to return to the main Aether window:

- Connection state.
- Connected callsign.
- TX/RX/BUSY status.
- Frequency, if available.
- Bandwidth.
- SNR.
- Current effective throughput.
- Queued messages.
- Active transfer progress.
- Elapsed connection time.

Reuse existing modem telemetry wherever possible.

## 6. Feature priorities

### P0 — Reliable real-time P2P communications

These are the foundational features and should be implemented first.

**Persistent conversations**

Maintain an individual conversation history for each callsign, regardless of how many RF sessions are required to exchange messages.

History should survive application restarts and power interruptions.

**Message delivery lifecycle**

Clearly distinguish between:

- Draft.
- Queued locally.
- Waiting for channel or connection.
- Transmitting.
- Transport acknowledged.
- Received by the remote application.
- Acknowledged by the remote operator.
- Failed or expired.

Only display states that can actually be established by the underlying protocol.

Do not confuse modem-level ARQ acknowledgment with application-level delivery or human acknowledgment.

**Reliable outbound queue**

Support multiple pending messages with persistent storage, configurable retry policies, expiration, cancellation, and manual reordering.

If an RF session fails, retain undelivered messages and allow the operator to resume transmission later.

Use unique message identifiers and duplicate detection to avoid delivering the same message multiple times after reconnection.

**Station discovery**

Integrate the existing heard-stations functionality directly into Aether Chat.

Provide manual beacons and optional periodic beacons using existing modem capabilities.

All automatic transmissions must respect channel occupancy, session ownership, and applicable regulatory requirements.

**Quick messages**

Provide customizable operational shortcuts, such as:

- Roger.
- Stand by.
- Please repeat.
- Received and understood.
- Unable to copy.
- Send situation report.
- No additional traffic.
- Returning to net control.
- Switching frequency.
- Station closing.
- All personnel accounted for.

Quick messages should transmit compact text rather than verbose application metadata.

### P1 — ARES operational capabilities

**Incident profiles**

Allow operators to create or select an incident or event.

An incident profile may contain:

- Incident name.
- Exercise or actual-event designation.
- Operator callsign.
- Tactical callsign.
- Assigned role.
- Assigned location.
- Net control station.
- Participating stations.
- Primary and alternate frequencies.
- Operational period.
- Relevant notes.

Examples might include a marathon, earthquake exercise, severe weather activation, shelter operation, or search-and-rescue support.

Keep incident data logically separate from ordinary QSOs.

Tactical callsigns must supplement, not replace, required amateur callsign identification.

**Message precedence**

Support standard emergency communications precedence categories:

- Emergency.
- Priority.
- Welfare.
- Routine.

Clearly communicate precedence visually and textually.

Higher-priority traffic should be able to move ahead of ordinary queued messages without corrupting active transfers or interrupting modem protocol state.

Avoid automatic transmission behavior that could increase congestion during an emergency.

**Structured situation reports**

Provide compact forms for frequently exchanged operational information:

- Station status.
- Damage assessment.
- Road obstruction.
- Infrastructure outage.
- Shelter status.
- Resource request.
- Personnel accountability.
- Weather observation.
- Communications status.
- Welfare report.
- General situation report.
- Station check-in and check-out.

Provide both a structured representation and a human-readable preview before transmission.

Whenever possible, transmit compact structured data and reconstruct the presentation at the receiving station.

Provide a readable fallback for stations that do not support the corresponding structured format.

**Formal message handling**

Investigate lightweight support for:

- ICS-213 General Message.
- ICS-213RR Resource Request.
- ICS-214 Activity Log export.
- ARRL Radiogram.
- Custom organization-specific templates.

Verify official form structures before implementing them.

Do not recreate the entire Winlink forms ecosystem. Focus on forms that are particularly useful during real-time operations.

Support local PDF or printable output where appropriate, but do not transmit PDF documents when equivalent compact structured text would suffice.

**Human acknowledgment requests**

Allow the sender to request acknowledgment of important messages.

The recipient should be able to respond with a single action.

Distinguish clearly between receipt, understanding, and acceptance of an assigned task.

Avoid automatic read receipts for every casual message, since this would consume unnecessary airtime.

**Operational message numbering**

Support configurable incident-specific message numbering.

Maintain a record of:

- Originator.
- Recipient.
- Message number.
- Precedence.
- Creation time.
- Transmission time.
- Acknowledgment time.
- Operator responsible for handling the message.

### P2 — Broadcast and directed communications

Investigate how Aether can support efficient one-to-many information exchange.

This is an important area where Aether Chat could differentiate itself from conventional P2P chat applications.

**Broadcast messages**

Allow an operator to send short messages intended for all listening stations without establishing an individual ARQ session with every recipient, if supported by the modem architecture.

Examples include:

- Net announcements.
- Frequency changes.
- Weather advisories.
- Operational instructions.
- Requests for station check-ins.
- Situation updates.

Clearly distinguish broadcasts from reliable connected messages.

Never imply that a broadcast has reached every intended recipient.

**Directed connectionless messages**

Investigate short messages addressed to a particular station or tactical group without establishing a full ARQ connection.

Assess the tradeoffs between delivery reliability, protocol complexity, channel occupancy, and connection overhead.

**Operational groups**

Allow operators to organize stations into locally configured groups, such as:

- Net control.
- Shelters.
- Medical stations.
- Field teams.
- Aid stations.
- Logistics.
- Command staff.

Groups should primarily be an organizational feature. Any over-the-air group addressing must be separately specified and capability-negotiated.

**Broadcast acknowledgment management**

Investigate mechanisms that allow a net control station to determine which stations received important announcements.

Avoid acknowledgment storms caused by every receiving station responding simultaneously.

Evaluate polled responses, randomized response windows, selective acknowledgment, and operator-controlled check-ins.

Document the tradeoffs before implementing a new protocol.

### P3 — Efficient file and image transfers

**Connected file transfer**

Support sending and receiving common operational file types, including:

- Plain text.
- CSV.
- Small documents.
- Images.
- Maps.
- Incident reports.
- Station logs.

Provide:

- Drag-and-drop.
- File size and estimated transfer time.
- Transfer progress.
- Integrity verification.
- Cancellation.
- Interrupted-transfer recovery where supported.
- Configurable incoming file approval.
- Configurable maximum file sizes.
- Persistent transfer history.

Prevent unsafe file paths, accidental overwriting, automatic execution, and uncontrolled storage consumption.

**RF-optimized image transfer**

Provide a preview and simple image optimization tools before transmission.

Allow the operator to choose among:

- Thumbnail.
- Low resolution.
- Medium resolution.
- High resolution.
- Original file.

Display the resulting file size and estimated airtime.

Image optimization should be particularly useful for transmitting storm damage photographs, road conditions, shelter information, and annotated maps.

Preserve readability when optimizing photographs containing text.

**Reliable broadcast file distribution**

Study the approaches used by Ragtime and FLAMP.

Investigate whether Aether could distribute a file to several stations in blocks, allowing recipients to request only missing blocks.

Consider this particularly for distribution of:

- Incident action plans.
- Station assignments.
- Maps.
- Shelter lists.
- Operational bulletins.

Do not implement this by simply establishing repeated P2P sessions to every station and calling it a broadcast.

### P4 — Net control and field coordination

**Net control mode**

Provide an optional workspace intended for the station coordinating an ARES net.

It should include:

- Station roster.
- Check-in and check-out status.
- Tactical assignments.
- Last-heard time.
- Current station status.
- Pending traffic.
- Outstanding acknowledgment requests.
- Unresolved resource requests.
- Important incident messages.

Net control must be able to review this information without repeatedly switching conversations.

**Station status**

Support configurable status categories such as:

- Available.
- Deployed.
- En route.
- On station.
- Stand by.
- Busy.
- Off duty.
- Assistance requested.

Status changes should be local by default, with explicit or appropriately configured RF publication.

**Task coordination**

Explore a lightweight mechanism for issuing operational assignments and tracking responses.

For example, net control could request that a field station assess a road obstruction. The receiving operator could acknowledge the assignment and later submit a completion report.

Do not turn Aether Chat into a general-purpose incident management platform.

**Activity logging**

Maintain an incident timeline that can be exported after an exercise or deployment.

Provide chronological records of communications, station activity, operator acknowledgments, and relevant operational events.

Allow export to plain text, CSV, and a human-readable activity report.

### P5 — Advanced capabilities for future consideration

Investigate, but do not immediately implement:

- Operator-controlled message relaying.
- Store-and-forward delivery through intermediate stations.
- Compact GPS position exchange.
- Optional offline station and incident maps.
- Configurable frequency schedules.
- Automated link-quality summaries.
- Manual link checks or station pings.
- Local-network access to the chat interface for authorized operators.
- Integration with external emergency communications software through a documented API.

For position sharing, provide explicit user control over whether coordinates are transmitted.

For relaying and store-and-forward messaging, evaluate the relationship with RadioPost before introducing potentially redundant systems.

Do not add these features until the foundational chat system is demonstrably reliable.

## 7. HF and FM optimization

Aether Chat should be transport-independent at the application level while remaining aware of the capabilities and limitations of each modem mode.

On HF, particularly with 500 Hz links:

- Minimize framing overhead.
- Avoid unnecessary acknowledgments.
- Prioritize short text messages.
- Use efficient lossless compression when beneficial.
- Provide realistic transfer time estimates.
- Allow operators to defer large transfers.
- Avoid aggressive automated beaconing.
- Preserve messages through changing propagation conditions.

On wider HF links and FM:

- Take advantage of higher throughput.
- Support more efficient image and document transfers.
- Reduce avoidable application-layer latency.
- Make interactive conversations feel as responsive as the RF channel permits.
- Consider additional capabilities where bandwidth permits them.

Do not create separate HF and FM chat applications.

The user experience should remain consistent across transport types.

Avoid assuming that a nominal modem bitrate represents actual end-to-end application throughput.

## 8. RF-aware communications intelligence

One of the most important advantages Aether Chat could offer is awareness of the underlying radio link.

Use available modem telemetry to help operators understand:

- Whether a station has been heard recently.
- Whether the channel is occupied.
- Whether link quality is deteriorating.
- Whether queued traffic is progressing.
- Whether retransmissions are becoming excessive.
- Whether a file is realistically transferable.
- Whether a connection is stalled or merely operating slowly.

Provide estimated transmission times based on observed effective throughput, protocol overhead, and current link behavior.

When reliable estimates are unavailable, show uncertainty rather than false precision.

Avoid automatically transmitting diagnostic traffic unless explicitly requested or configured.

The application should help an operator make better decisions, not take control of the radio unnecessarily.

## 9. Coexistence with RadioPost and external applications

Aether Chat must coexist cleanly with the rest of the Aether ecosystem.

In particular:

- RadioPost should remain focused on asynchronous messaging and gateway-based communications.
- Aether Chat should focus on real-time communications and tactical information exchange.
- Winlink Express and other external applications must continue to operate normally.
- Existing modem TCP interfaces must remain functional.
- Existing KISS functionality must not be compromised.
- The chat interface must not seize modem ownership during an external application session.
- Automatic beacons and connection attempts must be suspended appropriately.

Implement explicit session ownership and transmission arbitration.

Where practical, share common services for station discovery, modem telemetry, connection management, and radio control.

Do not introduce competing connection managers or independent PTT control paths.

## 10. Application-level protocol and interoperability

Determine whether the current Aether P2P chat protocol can support these features without modification.

If extensions are necessary, propose a lightweight, versioned application-level protocol with:

- Capability negotiation.
- Unique message identifiers.
- Message types.
- Precedence.
- Optional incident identifiers.
- Payload lengths.
- Delivery acknowledgments.
- Duplicate detection.
- File transfer metadata.
- Backward compatibility.
- Extensibility.

Minimize the number of transmitted bytes.

Do not transmit verbose JSON, XML, HTML, or equivalent representations unnecessarily over narrowband RF channels.

Keep the distinction between application-layer messages and modem-layer framing explicit.

Document the protocol sufficiently that third-party developers could build compatible applications.

Where possible, existing Aether versions should retain basic P2P chat functionality when communicating with newer versions.

Do not modify established modem behavior without documenting the need, alternatives, interoperability impact, and migration strategy in an ADR.

## 11. Reliability, safety, and regulatory considerations

Emergency communications software must behave predictably under adverse conditions.

Ensure that:

- Unsent messages survive application restarts.
- Interrupted sessions do not silently lose traffic.
- Duplicate messages are identified correctly.
- Closing or docking a window does not unexpectedly interrupt a session.
- Busy-channel detection is respected.
- Automatic transmissions are rate-limited and configurable.
- There is a readily accessible control to suspend all chat-generated automatic transmissions.
- Incoming files cannot execute automatically.
- Logs can be exported without cloud services.
- No internet service is required for essential functionality.
- Communications remain consistent with applicable amateur radio regulations, including station identification, automatic control restrictions, and permissible transmissions.
- Operators are warned against transmitting confidential or sensitive personal information over publicly receivable amateur radio channels.

Provide a clearly visible exercise mode that marks exercise traffic appropriately.

Do not implement encryption or other mechanisms intended to obscure the meaning of amateur radio transmissions.

## 12. Visual design requirements

I want the interface to feel like a professionally designed communications tool, not a collection of engineering controls assembled in a window.

Follow the visual language of the current Aether application.

Specific requirements:

- Support dark and light themes.
- Use consistent typography and spacing.
- Avoid excessive borders, nested cards, and oversized controls.
- Use color sparingly for meaningful operational states.
- Never rely exclusively on color to communicate message precedence or delivery status.
- Keep the conversation area as large as possible.
- Use collapsible panels and progressive disclosure.
- Provide keyboard navigation and accessible controls.
- Support smaller laptop displays used during field deployments.
- Support high-DPI displays and Windows display scaling.
- Ensure controls remain responsive during RF activity.
- Keep commonly used actions within one or two clicks.

Design two operating experiences:

**Standard mode:** A simple chat application for normal amateur radio communications.

**EmComm mode:** Additional incident, precedence, acknowledgment, forms, roster, and logging capabilities.

EmComm mode should expose additional tools without requiring a completely different interface.

## 13. Testing and validation

Develop automated tests and realistic communications scenarios.

At minimum, test:

1. A basic keyboard-to-keyboard QSO.
2. Undocking and redocking during an active connection.
3. Simultaneous outbound and inbound message activity.
4. Multiple queued messages.
5. Connection loss during message transmission.
6. Recovery after an application restart.
7. Duplicate message reception.
8. Weak-signal HF operation using 500 Hz bandwidth.
9. Higher-throughput HF operation.
10. FM operation.
11. Busy-channel deferral.
12. External application ownership of the modem.
13. Priority traffic arriving during a file transfer.
14. Interrupted file transfers.
15. Broadcast delivery with partial reception.
16. Acknowledgment behavior involving multiple stations.
17. An extended ARES exercise involving several stations.
18. Operation without internet connectivity.
19. High-DPI and small-screen layouts.
20. Long-duration operation without excessive CPU or memory consumption.

Use the existing Aether test infrastructure wherever possible.

Separate simulated protocol tests from real over-the-air validation. Clearly identify functionality that still requires RF testing.

Measure message latency, delivery success, effective throughput, protocol overhead, retransmission behavior, and total channel occupancy.

## 14. Development roadmap

Organize development into incremental releases.

| Release | Focus |
|---|---|
| Phase 1 | Shared chat architecture, undocking, persistent conversations, station directory |
| Phase 2 | Reliable message queue, delivery states, acknowledgments, quick messages |
| Phase 3 | EmComm mode, incident profiles, precedence, structured reports |
| Phase 4 | Reliable file and optimized image transfers |
| Phase 5 | Broadcast and directed connectionless messaging |
| Phase 6 | Net control workspace and reliable broadcast file distribution |
| Phase 7 | Selected advanced capabilities and external integrations |

Adjust this sequence based on what is already implemented in Aether and the actual technical dependencies.

Prefer releasing a smaller set of mature features over introducing many partially functional features simultaneously.

## 15. Initial deliverables

Before making substantial code changes, produce:

1. A comparative assessment of Aether's current chat functionality, Ragtime, VarAC, and VARA Chat.
2. An inventory of existing Aether services that can be reused.
3. A prioritized feature matrix identifying implementation effort, operational benefit, RF overhead, and protocol implications.
4. Mockups of the docked chat, undocked standard mode, undocked EmComm mode, and net control workspace.
5. A proposed application architecture.
6. A proposed persistence and message delivery model.
7. An assessment of required protocol changes and backward compatibility.
8. A strategy for coexistence with RadioPost and external modem clients.
9. A phased implementation plan with measurable acceptance criteria.
10. Your own recommendations for capabilities I have not considered, particularly those that would make Aether Chat unusually useful to ARES operators.

Challenge my proposals where appropriate. If a feature is unnecessarily complex, consumes too much airtime, duplicates RadioPost, or creates interoperability problems, explain why and propose a better alternative.

Save the resulting design and roadmap in the repository using the existing documentation conventions. Identify decisions that require new ADRs.

Do not begin substantial implementation until we have reviewed the design and mockups.

The ultimate objective is to create an application that an ARES operator would genuinely prefer to use in the field because it is simpler, more reliable, and more efficient than the available alternatives—not merely because it has more features.
```
