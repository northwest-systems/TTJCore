# TTJCore CLI and JSON-RPC

TTJCore exchanges JSON-RPC messages with `protocol: "TTJ/2.0.0"`. Start a
profile with `ttjcore ensure`. Use `ttjcore call METHOD --params JSON`
for one request or `ttjcore rpc` for a persistent newline-delimited stdio
bridge. Use `ttjcore methods --names` to list RPC names or `ttjcore methods <prefix-or-name>`
for matching method parameters. Run `ttjcore work --help` for high-level commands.
Pass `--json` for structured work CLI output.

```json
{"jsonrpc":"2.0","protocol":"TTJ/2.0.0","id":1,"method":"ticket.brief","params":{"id":"tkt-abcdef-1"}}
```

Writes take an `actor` array and return `result.value` with `result.operation`.
Use the assigned Worker for Ticket and Job execution, and the latest
`revision` for edits. Reuse an `operation` identifier with identical
parameters to replay a write. Record reads return a wrapper with `kind`,
`record`, `revision`, `started`, `deleted`, `active`, `constraints`, and `display`.

## Plan and execute

`ttjcore work quick-start` accepts repeatable `--job "Title::criterion"` and
`--path PATH` options. Paths apply to the Ticket. Job criteria default to the Job title.

| Operation | Parameters |
| --- | --- |
| `worker.create`, `project.create` | `record.name` |
| `task.create` | Project `parent`, `record.title`, `record.criteria` |
| `ticket.create` | `record.task`, `record.worker`, `record.title`, and one or more `record.jobs` with `title` and `criteria` |
| `task.create_one_shot` | Project `parent`, `worker`, `record.title`, `record.criteria`, optional `start` |
| `job.create` | Ticket `parent`, its `revision`, and ordered `jobs` for the single append |
| `status.set` | `id`, `revision`, `status`. Blocked Ticket or Job requires `block`. Ticket cancellation requires `reason`. |
| `run.start` | `job`, Job `revision`, optional closed Run `retry` |
| `run.wait` | Run `id`, `revision`, and `wait` with optional `target`, `condition`, `since`, `timeout`, `resolved`, and `watch` |
| `run.finish` | Run `id`, `revision`, `result` |
| `job.accept_evidence` | Job `id`, `revision`, closed `run` containing `id` and `revision`, `evidence`, and target `status` |
| `handoff.set` / `handoff.clear` | Receiving Ticket `id` and `revision`. Set takes `content`. `ticket.update` also accepts `patch.handoff`. |

A Job can start a Run once its execution guards allow it. Store the resume
position in `Job.resume`. Block categories are `ambiguity`, `defect`,
`dependency`, and `external`. Leaving blocked clears the category.
Completing a Job can save `result` and `evidence` together. An evidence item
is an Artifact ID or a new record with `title`, `kind`, `uri`, and `summary`.

## Project records

- `ttjcore work projects` and `ttjcore work workers` list IDs and names.
  `project.list` with `{"summary":true}` returns Project metadata without child records.
- `knowledge.create` takes Project `parent`, `record.content`, and optional
  `record.prev`. Replacement retires the previous version. Use `knowledge.list`
  with `ticket` or `task` for active Knowledge in that scope.
- `artifact.create` takes Project `parent` with `record.title`, `record.kind`,
  `record.uri`, and `record.summary`. Optional references are `task`, `job`,
  and `prev`. Use `artifact.get` by `id`, `artifact.list` by `parent`,
  and `artifact.update` with `id`, `revision`, and `patch`.
  Use `Task.artifacts` to reference formal deliverables.
- `finding.report` takes `project`, `kind` (`issue` or `proposal`), `summary`,
  and optional `detail`, `paths`, `tickets`, and `fingerprint`. Matching
  reports increment `count` and append new Ticket IDs in order. Use
  `finding.get` by `id`, `finding.list` by `project`, and `finding.triage`
  with `id`, `revision`, and `status`. Triage accepts `reason` and `tickets`.
- `watch.upsert` takes `project`, `kind`, and `target`. Use `id` to update
  a declaration. `watch.list` accepts `project`, `ticket`, `kind`, and
  `active`. `watch.clear` closes a declaration by `id`. `Run.wait.watch`
  uses `kind`, `target`, and optional `url`, `match`, and `key`.
- `icons.list` accepts optional `project`. `icons.upsert` takes `key`,
  `label`, and optional `project` and `asset`. `icons.delete` takes `key`
  and optional `project`. Set `display.summary` and `display.icon` on supported writes.

## Views and history

- `document.export` accepts `project` and optional `tickets`. The exchange
  document has `protocol`, optional `project`, and `workers` and `tickets`
  arrays. Import with `document.import` and a `documents` array.
- `project.board` takes Project `id` and returns active Task, Ticket, and Job
  summaries, `completed` and `canceled` counts, Knowledge summaries, `watches`,
  and a `cursor`.
- `ticket.brief` takes a Ticket or Job `id`, optional `paths`, and Finding
  `status`. It returns the selected Job, latest Run, work context, and up to 20
  relevant Findings. Artifact references are in `task.record.artifacts` and
  `job.record.evidence`.
- `project.snapshot` provides the hierarchy and timeline. Use `events.list`,
  `events.wait`, or `events.subscribe` with the returned `cursor` to follow
  changes. [Progress guide](../../../docs/progress-notifications.md)
- `task.purge` takes `id` and `revision` for a terminal Task. Project
  Knowledge, Artifacts, and Findings survive the purge.

## Context isolation mode (optional)

Core stores an optional per-profile `context_mode` in `preferences.json` (`off`
by default; no TTJ record fields or restart required):

- `off`: default behavior; no session transition suggestions or extra output.
- `ticket`: suggests switching to a new LLM session when a Ticket completes and
  a runnable next Ticket exists.
- `job`: suggests switching on both Ticket completion and same-Ticket Job completion.

Commands and RPCs:

- `ttjcore work context-mode [off|ticket|job] [--json]`: inspect or change the
  active profile's mode without restarting Core.
- `context.get` / `context.set` (`context_mode`): JSON-RPC equivalents sharing
  the same profile preference file.
- `context.transition` (`id`, optional `actor`): read-only transition check
  returning `should_propose`, `boundary`, `dedupe_key`, `selection` (`unique` or
  `ambiguous`), `next` (with `resume_prompt` and `brief_size`), or `candidates`.
- `context.resume` (`id`): generates a compact resume prompt (`Worker`, `Ticket`,
  `Job`, `ttjcore work brief <job-id>`) and `brief_size` (`chars`, `bytes`) for a
  Ticket or Job without embedding Project dumps, full Knowledge, or run history.

Session separation is advisory only: `work done` emits a suggestion only when
enabled and a runnable next target exists, respects user choice to continue in
the current session, and never closes or clears sessions automatically.
