---
name: ttjcore
description: Execute scoped TTJ 2.0.0 work, resume assigned Jobs, and record results in TTJCore.
---

Use the active profile and assigned Worker ID. Read the existing Ticket or Job
with `ttjcore work brief <ticket-or-job>`. Follow its criteria, paths,
permissions, and exclusions. Start the current Job with
`ttjcore work start <ticket-or-job> --actor <worker>`.
Look up IDs with `ttjcore work projects` and `ttjcore work workers`. Avoid dumping raw `ttjcore call project.list`.

For approved work without a Ticket, use
`ttjcore work quick-start --project <project> --worker <worker> --title "<title>" --criteria "<check>"`.
For multiple Jobs, list them in order. Quick-start starts the first Job.

```sh
ttjcore work quick-start --project <project> --worker <worker> --title "Update parser" --criteria "Parser checks pass" --job "Implement::Handles new input" --job "Verify::Tests pass" --path src/parser.rs --path tests/parser.rs
```

Repeat `--criteria`, `--path`, `--exclusion`, or `--permission` as needed.
Use `--job "Title::check one::check two"` for multiple criteria on one Job.

Verify the criteria before running
`ttjcore work done <job> --actor <worker> --result "<verdict and summary>" --artifact "<uri-or-id>"`.
Repeat `--artifact` to record evidence. Core stores Artifact records on the
Project and references their IDs in `Job.evidence`. Task completion requires
all Tickets to be terminal and the Task criteria to be verified.

Use `ttjcore work block <id> --actor <worker> --category <category> --reason "<reason>"`.
The categories are `ambiguity`, `defect`, `dependency`, and `external`.
Under `noask`, proceed within authorized scope when the criteria are clear.
If ambiguity prevents progress, block with `ambiguity` and include the
decision needed in the reason. Store the restart position in `Job.resume`.
Use `work handoff set` for a temporary memo on the receiving Ticket.

Check `findings` in the brief before recording an unrelated defect or proposal.
Use `ttjcore work finding report --project <project> --actor <worker> --kind <issue-or-proposal> --summary "<summary>" --ticket <ticket> --path <path>`.
When replacing Knowledge, set `prev` to the active version's ID.

Inspect RPCs with `ttjcore methods --names` or `ttjcore methods <prefix>` (e.g. `ticket.`).
See [TTJ 2.0.0 work rules](references/ttj-2.0.0/SKILL.md) for planning, recovery, and handoffs.
See the [CLI and RPC reference](references/protocol.md) for parameters and examples.
