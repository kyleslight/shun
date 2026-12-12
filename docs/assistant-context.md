# Personal conversation continuity

The visible conversation can contain multiple topics. Topic notes are durable
working state, not a second conversation transcript. The session remains the
source of truth; notes carry their original message ID and text, and exact older
requirements remain recoverable through history search.

## Boundaries

- `topic_read` retrieves working notes; `topic_update` uses revision checks so a
  stale update cannot silently overwrite a newer correction. Archived topics
  remain retrievable. Personal preferences use the existing memory store.
- A bounded set of topic notes enters the session as an appended custom message
  once per compaction generation. It does not rewrite the system prefix on each
  topic switch. Omitted notes are explicitly marked and can be read on demand.
- Delegation includes the current original user message and attachments. A
  coordinator can select earlier original messages by ID. Its interpretation is
  separate from those originals. Attachment contents are copied into the child’s
  own attachment store.
- Direct task replies have an explicit target chosen by the person. They bypass
  the main model, interrupt the child, and continue its existing session. Ordinary
  messages still go through the main conversation; no keyword classifier guesses
  whether they should cancel a task.
- Deliveries to a child are serialized. Pending older instructions precede the
  latest correction; they cannot replay after it. Older coordinator turns cannot
  override a newer direct reply. Different children remain independent.

## Compaction

The personal working-set target is 65,536 tokens, or the physical window when
smaller. Provider usage includes fixed instructions and active tool definitions;
those tokens are not added to the target. Delegated tasks retain their model's
normal context window. This is a compaction target, not a tokenizer-enforced
request limit: a large current user message or newly disclosed tools may exceed
it, and user instructions must not be silently truncated to manufacture a bound.

Idle maintenance begins at 57,344 total input tokens. It retains approximately 24,576 recent
tokens of complete messages and reserves up to 8,192 tokens for summarization.
The summary preserves established facts, corrections, constraints and unresolved
questions across topics; repetition and execution detail are compressed first. A 60-second cooldown and
8,192-token growth requirement prevent repeated optional summaries. Foreground
work cancels idle maintenance; successful answers do not wait for a post-answer
summary. The 64K target never triggers foreground compaction. Native capacity recovery
uses the physical model window with response headroom reserved. Idle maintenance
waits 60 seconds, and its growth requirement cannot bypass the cooldown.
Fixed prompt/tool overhead above the soft target does not justify repeatedly
summarizing the same conversation.

Memory retrieval returns four complete facts per page. Topic bootstrap notes
carry at most 6,000 state characters plus their reference index. Child deliveries
preserve their complete delivered reports and task references. Personal tool-result
replay retains up to 12,000 text characters per historical result plus retrieval markers.
All results for the current user request remain intact across tool batches; native
compaction handles capacity pressure rather than silently removing current evidence.
Original-result retrieval
returns up to 12,000 characters per page;
`history_read_result` retrieves exact original pages from the session. Tool-call
identities, errors, current user instructions and image evidence remain intact.
The projection does not rewrite stored transcripts. Extra reads can add latency,
so evaluate recall and evidence use alongside request size.

These controls do not guarantee twelve-second cold prefill or foreground admission.
Model startup, images, long current inputs, and competing clients can exceed that
objective. Inference scheduling is outside the Desktop context policy. Do not
report first streamed reasoning as first visible answer, or a cached request as a
cold-prefill result.

## Validation

`pnpm test` covers revision conflicts, four interleaved topics, restart recovery,
source preservation, topic restoration after compaction, ordered correction
handoffs, foreground preemption, and native compaction cancellation without
losing original history.

The opt-in live runner uses the configured model with isolated data directories:

```sh
node --experimental-strip-types scripts/assistant-context-live.mjs
node --experimental-strip-types scripts/assistant-context-live.mjs --long-history
node --experimental-strip-types scripts/assistant-context-live.mjs --concurrency-only
```

It exercises the production session, topic and continuation services, but is not
an end-to-end mobile/desktop transport benchmark. It records first streamed
content, first visible text, completion latency, cache usage, compaction duration,
and correction stop/submission timing separately. Long-history input is a
synthetic tool-log workload. No mail is sent or monitoring enabled. Answers and
requirements must be reviewed as well as timings; a terminal event alone does
not establish a successful answer.

## First visible response

The first response uses the same native summary and retained conversation as
subsequent tool-loop requests. There is no separate character allowance or
fixed-turn cutoff that can discard recent dialogue, summary facts or topic notes.
The session's token-based compaction policy selects the recent message boundary;
older content becomes a durable summary with exact originals retrievable from
history. Tool-result projections bound execution detail separately.

Optional threshold compaction is deferred within the working-set budget and
scheduled during idle time. A request that exceeds the budget may require native
compaction before it can answer; latency must not be manufactured by silently
removing the context the answer needs. Manual and overflow recovery remain
available. Every request preserves the configured model reasoning parameters.
A tool call may be the first response when verification is needed; an opening
must not endorse unverified claims merely to produce early visible text.
Screenshots and quotations are attributed claims until verified. Unfamiliar
named subjects can be resolved through a focused lookup without forcing them
into the preceding topic.

Deployments may explicitly declare `requestPriorityParameter: "priority"` when
their completion endpoint supports foreground/background admission. Personal
requests then precede queued child work. This does not preempt an already running
prefill or guarantee a latency bound. Unsupported deployments receive no flag.

`scripts/assistant-response-live.mjs` runs the real local model using an isolated
copy of Personal history and its saved system/tool definitions. Tool execution
is inert and the probe stops at its first tool event: it measures response onset,
not completed work or mobile transport. `SHUN_RESPONSE_IMAGE` includes an image,
`SHUN_RESPONSE_CONCURRENT=1` overlaps a foreground request and background probes,
and `SHUN_RESPONSE_COLD=1` changes the leading prefix to avoid cached evidence.
Review the visible answer as well as timing. Twelve seconds from receipt to meaningful visible text is a performance objective,
not a deadline that changes reasoning, evidence requirements or answer completeness.
Failures and no-text responses remain failures; measure quality separately from latency.

Personal uses zero inline Skill catalog entries and the live skill_search catalog; installed and enabled Skills remain available without restart. This avoids paying the catalog prefill cost on every short reply. Other task surfaces retain the normal inline catalog.

### Personal work allocation

The Personal session uses its small context for dialogue, coordination, and concise delivery of task results. The model chooses direct answers, bounded lookups, or delegation from the entire requested outcome. Sustained investigation and iterative deliverables belong in task sessions even when they concern the current conversation topic. A lookup that expands into broader work hands off its findings and source references. Tool availability stays unchanged; no message classifier, topic keywords, or fixed call-count router selects delegation.

### Quality and latency boundaries

Lookup depth controls retrieval scope, not model reasoning effort or answer length.
The web delivery extension does not override provider payloads or add a thinking
budget. Necessary conditions and uncertainty take precedence over a fixed sentence
count. Delivery reports are incorporated once without a second character-based
excerpt or a last-ten-results cutoff. Native summaries and exact history remain
responsible for long-term context management.
