# Agent benchmark options for nxa

> Historical naming: preserved benchmark directories and evidence artifacts
> recorded before the rename retain their original `nexus` spelling.

For the Context Management development workflow, metric definitions, artifact
storage, and 92K -> 64K -> 32K comparison matrix, see the
[context management design](../design/12-context-management.md). That design
separates proposed measurement capabilities from the current experimental runner.

Research date: 2026-10-24. This is a recommendation for choosing and preparing
an evaluation, not a claim that nxa has benchmark support or has been scored.
Benchmark versions, hosted services, and CLI syntax change; pin a dataset/task
release and the evaluator revision in any actual run.

## Recommendation

Use a staged evaluation rather than treating one number as an overall agent
score:

1. **Now: deterministic local regression checks.** Use the existing Rust test
   suite and `tools/perf/startup.py` for the behavior and process-startup
   measurements they actually cover. The headless binary is explicitly wired
   to scripted fakes; it is not a live coding-agent benchmark and its successful
   exit must not be counted as an issue solved.
2. **First external task benchmark: SWE-bench Lite, through a disposable,
   isolated Linux runner.** Its software-issue/patch outcome is closest to
   nxa's coding-agent goal, and the official evaluation guide recommends Lite
   as the smaller starting subset. A minimal one-task server adapter is now in
   `tools/benchmarks/run_nxa_swe_task.py`; it emits the required `model_patch`
   JSONL prediction and per-run metadata. It remains an experimental adapter,
   not a stable benchmark product. Run the official Docker evaluator separately.
3. **Broader follow-up: Terminal-Bench 4.0 via Harbor.** This covers diverse
   terminal work rather than only repository issue repair. Harbor's documented
   ACP integration can run registry agents, but this repository does not
   currently expose an ACP agent. Implement or provide a narrowly scoped
   adapter before comparing nxa; do not label a shell script around the
   scripted headless binary as a valid agent integration.

Do not use the experimental container mode as the benchmark security boundary:
the project documents native Linux isolation, network/DNS, metadata, and
egress validation as outstanding. Benchmark task repositories and model output
are untrusted. Use a disposable VM/runner with no credentials, no valuable
workspace mounts, restricted egress, and cleanup between tasks until isolation
has been independently validated.

## Candidate comparison

| Benchmark | Fit | nxa integration | Cost / operational notes | Recommendation |
|---|---|---|---|---|
| [SWE-bench Lite](https://www.swebench.com/lite.html) | Real GitHub issue repair, judged by tests; narrower and more directly relevant to coding than general computer-use suites. | Not plug-and-play. Build a task adapter that launches a live nxa agent, captures the final repository diff, and writes one prediction JSONL row per instance. Use the official harness for scoring. | Docker images, disk, CPU/RAM, and model tokens; start with a few pinned instances and one worker. Evaluator infrastructure is separate from agent success. | Best first external task benchmark after adapter and safe runner exist. |
| [Terminal-Bench](https://github.com/harbor-framework/terminal-bench) 4.0 | Diverse terminal tasks with explicit success criteria; useful for shell/tool-use breadth, not exclusively code changes. | Harbor documents a generic ACP integration. nxa has no ACP entry point in this repository, so an ACP-compatible agent adapter is required. Alternatively implement a reviewed Harbor agent integration. | Some tasks use GPUs or multiple containers. The project README recommends testing oracle solutions repeatedly and describes hosted environments for scale. API and hosted compute can cost money. | Strong second benchmark; start with a small task subset and pinned release, not the whole moving `latest` dataset. |
| [Harness-Bench](https://www.harness-bench.ai/) | Paired evaluation of model–harness configurations on broad, realistic workflows; includes 81 software-engineering tasks but is not a coding-only benchmark. | nxa is not one of the published harness configurations. The upstream runner lists seven named harnesses and would need a dedicated nxa integration, image, and trace/artifact mapping. | The paper reports 300 tasks and 20,454 configuration-task evaluations, with 200K input-context and 150-turn limits. Full reproduction is a substantial model/compute effort; begin with a pinned small pilot. | Valuable follow-up for harness effects and complete-delivery behavior, after integration and safe execution are independently validated. |
| Existing `tools/perf/startup.py` | Fresh-process spawn-to-exit timing only. | Directly runnable against a built binary. | No model calls. Not first-interactive startup, end-to-end task quality, or reliable RSS attribution. | Run as a local performance metric, never as an agent-quality score. |

SWE-bench Verified is a human-validated 500-instance subset, but it is larger
than Lite and retains the same patch-generation/integration work. Consider it
only after the small-sample pipeline is stable. The complete SWE-bench suite
and Terminal-Bench's full evolving task set are not sensible first debugging
targets.

## Harness-Bench assessment

**Research snapshot: 2026-10-24.** Harness-Bench is a third-party benchmark and
reusable evaluation pipeline for measuring how native agent harnesses affect
delivery across model backends. Its paper is an arXiv preprint (v2 dated
2026-10-15); the following description reflects the cited paper, project
repository, and website, not an independent replication.

### Suite and scoring

- The published suite contains 300 sandboxed workflow tasks: 274 general and
  26 multimodal, organized into six work categories and 17 subcategories. The
  general suite includes 81 software-engineering tasks (implementation/repair
  and repository maintenance); other categories cover business operations,
  systems engineering, research and analysis, web development, and content
  production.
- Each task defines resources, deliverables, and constraints. Task-specific
  hidden oracles check final artifacts/workspace state in weighted modules;
  safety and risk gates can zero the task score. The project describes
  deterministic module checks rather than a general LLM judge, with bounded
  semantic fallback only where a task explicitly declares one.
- The paper reports seven native harnesses and ten model backends on general
  tasks, and seven model backends on multimodal tasks: 20,454
  configuration-task evaluations. It reports mean score, the share scoring at
  least 0.80 (R0.8), full-credit rate (R1), trajectory/request/token usage, and
  provider-price estimates. Its execution settings use a 200K input-context
  threshold and a 150-turn limit; each configuration-task pair is run once.
- Published findings are third-party claims: harness rankings vary by model and
  delivery metric, and higher expenditure does not always produce better
  delivery. The paper also analyzes partial work that appears internally
  consistent but omits a required artifact or evidence.

### Relevance to nxa

Harness-Bench complements SWE-bench Lite. SWE-bench tests repository issue
repair against project tests; Harness-Bench asks how a whole model–harness
configuration completes varied workflows and produces verifiable final
artifacts. Its full-credit metric and trajectory analysis are relevant to
nxa's observed distinction between a correct patch and a normally completed,
cleanly delivered run. Its broader tasks could also reveal behavior not covered
by code-repair benchmarks.

It is **not** a drop-in score for this repository. The published lineup includes
a harness named OpenCode, but that result does not represent nxa and
must not be attributed to it. nxa would need a first-class upstream-compatible
runner integration that preserves its native prompting, tools, context policy,
recovery behavior, and run limits while exporting the benchmark's required
artifacts and traces. A wrapper that substitutes the scripted `nxa-headless`
fake provider would not be a valid live-agent evaluation.

### Limitations and pilot recommendation

- The public leaderboard and paper summarize upstream configurations; they do
  not establish nxa performance. In particular, their Qwen results are not a
  controlled comparison with nxa's configured quantized local model, task
  selection, tool environment, or budget.
- A full run is large (20,454 reported evaluations), and the published paper
  includes provider-price estimates for hosted models. Do not launch a full
  reproduction without a pinned revision, explicit budget, and a validated
  runner. Start with task-oracle validation and one or a few preselected tasks;
  record valid, failed, and infrastructure-invalid runs separately.
- The upstream site/repository description is not independent evidence of task
  validity or reproducibility. Before use, pin the repository commit, task-set
  lock, harness images, evaluator, model identity, and configuration; verify
  licenses and task/oracle access requirements for the selected materials.
- The benchmark's sandbox does not validate nxa's container prototype as a
  security boundary. Run untrusted tasks in a disposable, independently
  validated Linux VM/runner without credentials or valuable host mounts.

**Recommendation:** add Harness-Bench to the candidate set for a later
harness-level evaluation, not as a replacement for the current SWE-bench Lite
pilot. First stabilize nxa task-runner completion, trace capture, and resource
cleanup. Then assess the upstream integration contract and licenses before
committing to even a small live-model pilot. No Harness-Bench tasks have been
run by nxa as of this snapshot.

## Current project constraints

- `nxa-headless` is a one-shot scripted/fake-wired runner (see
  `crates/nxa-headless/src/main.rs` and `QUICKSTART.md`); it has no live model
  session or approval loop. Do not feed its output to SWE-bench as an agent
  result.
- `nxa-server` can bind sessions to configured live providers and exposes
  run/event/approval routes, but its own crate documentation labels the API
  unstable and test-only. This is a more automatable pilot seam than the TUI,
  not a stable benchmark integration. A small harness would still need to
  submit tasks, consume SSE events, handle/deny approval requests deliberately,
  collect the final diff, and write prediction rows.
- The TUI can also call live providers, but is not a benchmark harness. Its
  development tools can change the current workspace; demo mode is not a safe
  substitute and is not side-effect-free.
- `docs/design/05-performance.md` says live-model latency is an integration
  measurement, not a core benchmark, and that no benchmark may silently call
  paid APIs or launch unapproved plugins.
- No ACP implementation is present. A minimal SWE-bench one-task adapter has
  been added under `tools/benchmarks/`; it still relies on the server's
  explicitly unstable test API.
- Container execution is a prototype with an active workspace mount and
  unvalidated isolation. Do not treat Docker-in-Docker or this mode as proof of
  safe containment.

## Suggested bring-up and error accounting

Before measuring nxa, validate the evaluation system independently:

1. Pin the benchmark dataset release/commit, evaluator version, agent commit,
   model identifier, prompt/configuration, task IDs, and resource limits. Keep
   credentials outside task containers and logs.
2. Run the benchmark's oracle/reference solution on each selected task at least
   five times, as Terminal-Bench recommends. If the oracle is flaky, the task
   or environment is not a valid sample yet; report and quarantine it rather
   than charging the agent with a miss.
3. For SWE-bench, run the official gold patch on a small selected instance
   first. A gold-patch failure means the image, checkout, evaluator, or test
   setup is broken; repair that before generating agent predictions.
4. Keep task outcomes and infrastructure outcomes separate. Count an agent
   failure only when the task environment started and the evaluator completed
   against the pinned task. Record setup/image-pull failures, runner crashes,
   evaluator errors, timeouts caused by infrastructure, and quarantined flaky
   tests as `invalid/infrastructure`, with evidence and a retry policy—not as
   solved or unsolved tasks.
5. Retry only known transient infrastructure errors, with a small predeclared
   retry limit. Do not rerun model failures selectively. Preserve every
   attempt, patch, exit status, evaluator log, and token/time budget; report
   invalid counts and retries alongside the success rate.
6. Use a unique SWE-bench `run_id` for every changed prediction set. The
   evaluator caches by run ID and instance; reusing a run ID can silently reuse
   an earlier result even when the patch changes.
7. Report solved / valid tasks, invalid infrastructure tasks, explicit agent
   failures, timeout counts, retries, token/API cost, wall time, and concurrency
   separately. Do not convert missing outputs, malformed patches, policy
   refusals, or agent timeouts into infrastructure exclusions: those are agent
   outcomes unless there is evidence the evaluator/runner failed.

For an initial pilot, select a small, fixed set of SWE-bench Lite instances,
run each once plus a small repeat subset to estimate stochastic variance, and
publish raw per-instance outcomes. Do not compare to leaderboard numbers unless
the agent interface, model, tools, budgets, task release, and evaluator are
materially comparable.

## Token and cost budget for a pilot

There is no defensible fixed token estimate for an nxa SWE-bench task yet:
nxa has not been connected to the task loop, and usage depends on model,
context/replay strategy, tool calls, retries, and task difficulty. Do not
multiply a chat prompt's token count by 300 and treat it as an agent estimate.
Agent runs repeatedly send context; input tokens can dominate, and published
SWE-bench Verified research reports up to 30x variation between runs of the
same task. That research uses a different agent stack and is evidence of
variance, not an nxa per-task forecast.

For scale only, one public Terminal-Bench 4.0 Harbor run reported 330 trials,
5.68 billion total tokens (about 17.2 million/trial) and another reported
21.56 billion total (about 65.3 million/trial). These are specific full-run
model/configuration results, not SWE-bench Lite averages or a prediction for
nxa. They show why full benchmark runs should not be the first experiment.

Recommended no-surprise ramp:

1. **Zero-billing preflight:** validate the selected task images, gold patch,
   runner, diff capture, and scoring path. This spends compute/disk but must not
   invoke a hosted model.
2. **One real task:** use a locally served model if available, or an explicitly
   authorized hosted model. Record provider-reported input/output/cached/reasoning
   tokens and cost, if exposed. Set a provider-side spend limit or stop after
   one task; do not assume the agent currently enforces a total-token budget.
3. **Three-task smoke:** proceed only if task setup and one-task accounting are
   correct. Keep concurrency at 1; save per-task usage and include failed runs.
4. **Five-to-ten-task pilot:** estimate a median and a high-percentile cost from
   observed runs, then decide whether a larger run is worth it. Repeat only a
   small predeclared subset; repeated trials multiply the model budget.

Budget arithmetic after the first measured task:

```text
estimated total = task count × measured per-task cost × repeat count
                 + evaluator/runner overhead
```

Use provider-reported cost rather than converting total tokens with one blended
rate: input, cached input, output, and reasoning tokens may have different
prices. Before using a provider without an explicit hard spend cap, set an
external budget alert and stop condition. If exact usage is unavailable, report
that limitation instead of inventing a token count.

### Minimal smoke-run record

Keep one row per attempt, including failures:

| Field | Example / meaning |
|---|---|
| Task and dataset revision | Exact instance ID and pinned dataset commit/release |
| nxa/evaluator/model | Commit SHAs and immutable or dated model identifier |
| Outcome | solved / agent-failed / invalid-infrastructure, with evidence |
| Usage | input, cached input, output, reasoning tokens; unknown if not exposed |
| Cost and duration | Provider-reported cost and wall time |
| Retry | Attempt number and predeclared retry reason |
| Artifacts | Patch, evaluator result, and redacted logs; never credentials |

## Local pilot status (2026-10-24)

### Summary-request debugging (2026-10-25)

The `context-summaryfix-rerun-20261025` debug replay completed one summary
(1,366 output tokens), then rejected another after it used its 4,096-token
output allowance. The runtime preserved the original conversation and stopped;
this is not a successful task completion. Increasing the allowance alone did
not establish summary reliability. Summary requests now use isolated summarizer
instructions instead of coding-agent/environment instructions and end with an
explicit request to summarize, rather than the original task description.
Rejection diagnostics include protocol validity, finish reason, text bytes,
and the memory byte ceiling; truncated summaries remain ineligible for adoption.
The subsequent `context-summaryfix-v2-20261025` replay completed and the official
SWE-bench 5.0.2 evaluator resolved `sympy__sympy-20590` (1/1; `test_immutable`
and all 21 PASS_TO_PASS tests passed). That run made 38 task-model calls but
triggered no context reduction, so it validates task completion and scoring, not
the live summary request or compaction behavior. The selected task was already
exposed in prior runs and is not blind evidence. Reviewed artifacts are indexed
in [the evidence README](evidence/README.md).

### Ten-task diagnostics and Flask harness validation (2026-10-26)

A fixed ten-task SWE-bench Lite diagnostic set was added under
`tools/benchmarks/` with a pinned dataset revision
(`b0dde1093fe417d83b7184254edf8199c1f0dff5`) and SWE-bench `5.0.2`. The tasks are
selected for diagnostic breadth, not a representative sample. Preparation keeps
gold rows outside task mounts; batches run sequentially, record unstarted and
interrupted tasks, and never retry automatically. Official scoring is a separate,
explicit step and reports its own outcome rather than reusing agent completion.

Only `pallets__flask-4992` was run end to end. Two attempts are relevant:

- The first attempt stopped after 17 minutes and 18 turns with
  `LimitReached: context summary failed validation`. The provider batch was
  protocol-valid, the finish reason was `Stop`, and `text_bytes=0`: the summary
  contained no usable text. History was preserved, but the runtime had no
  recovery and exited for a cause that was not a turn or time limit.
- The second attempt used bounded 8 KiB paged reads, isolated task/summary
  calibration, and a one-shot empty-summary retry. It completed after 4,140 s
  with 99 model turns, 82 tool calls, 34 validated summary responses, and five
  committed reductions. Cumulative read output was about 31 KB versus about 100 KB
  before paging; provider-reported input peaked at 14,448 tokens before the first
  reduction and reached 34,879 by the final turn, still well below the
  94,208-token window. No empty summary occurred, so the retry path was covered by
  tests but not triggered live.

The submitted patch added `**open_args` to `Config.from_file()` and forwarded it
to `open()`. It applied cleanly, passed all 19 `PASS_TO_PASS` tests, and failed
the hidden `test_config_from_file_toml`, which calls
`from_file(..., text=False)`. `open()` has no `text` parameter, so the required
API must translate `text` into `"r"`/`"rb"` rather than forward it. The agent had
verified `mode="rb"` on its own, but not the expected interface. Official
evaluation therefore recorded `resolved: false`, without an infrastructure
failure. This is a convergence and interface-inference failure, not evidence
that the model failed to locate the defect.

Agent wall time is the task run only and excludes preparation and the separate
official evaluation.

### Earlier pilot observations

One SWE-bench Lite task, `sympy__sympy-20590`, was used to validate the path;
this is not a leaderboard score:

- The configured Ollama endpoint was reachable directly, but requests routed
  through the workstation HTTP proxy failed. Excluding the configured
  Tailscale-range endpoint from proxying fixed access. The model listed by the
  endpoint matched the nxa provider configuration.
- nxa requires its configured `OLLAMA_API_KEY` environment reference to be
  set even though the local Ollama endpoint did not require authentication. A
  process-only placeholder was used; no config or shell profile was changed.
- A minimal live nxa-server/Ollama request completed. A direct one-token
  endpoint sanity request reported 56 input + 1 output token; this is not the
  agent task's token usage.
- The official gold-patch evaluation passed 1/1 in 24 seconds after pulling the
  task's amd64 image explicitly. Docker Desktop is linux/arm64, so this image
  ran under emulation. The first evaluation attempt used an obsolete
  `princeton-nlp/SWE-bench_Lite` dataset ID and failed before evaluation because
  its rows lack current harness fields; switching to
  `SWE-bench/SWE-bench_Lite` corrected that setup error.
- Two additional official gold-patch checks passed: Astropy
  `astropy__astropy-12907` and Django `django__django-11099` (2/2, no
  infrastructure failures). Their amd64 task images ran under emulation and
  took 150 seconds and 36 seconds respectively. The task images are cached
  locally now; the task containers were stopped and removed by the evaluator.
- nxa was then run against the task in its opt-in container tool mode, with
  the task workspace isolated from the main checkout and owner state isolated
  for cleanup. The run ended `limit-reached` after 15 tool calls and produced
  no repository diff. This is an agent failure, not an infrastructure failure.
  The official prediction report therefore records one empty patch and skips
  test execution; it does **not** produce a solved/unsolved score. Per-run total
  token usage was not captured: the server usage events are per provider turn,
  and only the final usage event was retained in the smoke output.
- The current runtime is still explicitly M0-test. Its defaults are 8 model
  turns and a 300-second run duration; the terminal `limit-reached` reason was
  not retained, so this pilot cannot establish which limit ended the run. A
  benchmark-specific, finite higher-turn profile and per-turn usage recording
  are prerequisites for a meaningful retry. Do not raise product defaults or
  classify the empty prediction as infra-invalid to manufacture a score.
- The nxa prototype workload image contains only BusyBox among common task
  tools; it has no `python`, `pytest`, `git`, `cargo`, `node`, or `npm`. It can
  provide bounded workspace file operations and shell basics, but it is not a
  representative SWE task image and cannot run typical project test suites.
  A meaningful agent benchmark needs an agent tool environment with the task's
  runtime/dependencies, not merely a Dockerized evaluator.
- A task-specific adapter image now has a reproducible recipe at
  `tools/benchmarks/swebench-task-image.Dockerfile`. It uses the selected
  official task image as its base and copies in statically linked nxa
  worker/keeper binaries. The image was successfully built for the SymPy task
  and exercised in a live-model attempt on 2026-10-24. Container workload
  startup now preserves the task image's `PATH` and locale so image-provided
  interpreters such as Conda Python remain
  reachable; the adapter also replaces the inherited task-image healthcheck
  with the keeper healthcheck required by nxa. Creating a real nxa
  container session with this image now reaches `running/healthy`. The raw
  SymPy image's base Python did not expose `mpmath`, but its `testbed` Conda
  environment already contains Python 3.9 and `mpmath`; the adapter now puts
  that environment on `PATH` and sets its Conda identity variables. The task's
  evaluation setup still runs `pip install -e .` before scoring.
- Using the derived SymPy image with the same amd64 emulation, a read-only
  container root, a writable task-workspace mount, and no network, the task's
  existing `sympy/core/tests/test_basic.py` suite passed **22/22**. Imports
  resolved to `/workspace/sympy`, and `mpmath` resolved from the image's
  `testbed` environment. This validates the agent-side Python/test environment,
  not an agent-produced fix or SWE-bench score.
- `nxa-server --benchmark-pilot` now opts into finite 500-turn, 4,096-tool,
  24-hour limits and is rejected unless real container tools are selected. This
  matches the reported 500-iteration default in the OpenHands SDK while
  keeping nxa's wall-clock and tool-call ceilings explicit. It does not
  change normal server limits or local execution defaults. The prior 24-turn
  cap applied to the failed attempt below; it has since been raised. The
  one-task adapter at `tools/benchmarks/run_nxa_swe_task.py` reads the server
  SSE stream, sums only `usage` events with `finality == "Final"`, refuses
  approvals, captures tracked and untracked patch files, and writes a prediction
  plus a per-run JSON record. Its wall-clock timeout is 24 hours plus a
  60-second cleanup grace period. The OpenAI-compatible provider now retries
  transient HTTP 408/425/429/5xx responses and pre-connect failures up to six
  times after the initial attempt, waiting 1/2/5/10/30/60 seconds. The active
  run deadline and cancellation stop backoff; failures after provisional output
  are not replayed. Safe provider retry diagnostics (category, retry guidance,
  static message, and numeric HTTP status when available) go to server stderr;
  bodies and credentials are not logged.
- The first measured run using that adapter targeted
  `sympy__sympy-20590` with local Ollama model
  `qwen3.8-27b-iq3m-92k:latest`. The container and task environment started
  successfully, but the agent exhausted the explicit 24-model-turn budget after
  35 tool calls / 416.639 seconds. It emitted 24 final usage events totaling
  313,411 input and 17,719 output tokens, and produced no patch. This is a
  valid agent budget failure, not an infrastructure failure; no official score
  was run because the prediction was empty. The revised 500-turn/24-hour
  budget was subsequently used for the retry attempt documented below. The
  attempt record is under
  `/Volumes/Nayuki/Development/Rust/nexus-benchmark-work/pilot-sympy-qwen-20261024/`.
- One new attempt was made after predeclaring the raised 500-turn/24-hour
  budget. It terminated after 12 final usage events and 21 tool calls at
  339.403 seconds with `Protocol: provider request failed`; usage was 401,143
  input and 10,895 output tokens. It produced no patch and was not sent to the
  evaluator. The checkout remained clean and nxa-owned containers were
  cleaned. The server log contained no more specific failure data; direct
  Ollama model/loaded-model health checks succeeded after the run, which does
  not establish the cause of the failed request. Record this as a provider-side
  failure with cause unresolved, not a turn-budget failure. Artifacts are under
  `/Volumes/Nayuki/Development/Rust/nexus-benchmark-work/pilot-sympy-qwen-500turn-20261024/`.
- The retry-policy run used local `ollama-local/qwen3-27b` with the same task
  and 500-turn/24-hour pilot limits. It ran for 1,066.715 seconds, emitted 82
  final usage events (2,498,462 input / 38,955 output tokens), and made 109
  tool calls. It produced a 1,028-byte patch adding empty slots to SymPy's
  `Printable` base class and a regression test. The agent run then ended with
  `ResourceLimit: retained context budget exhausted`; this is distinct from
  provider failure and the retry diagnostics showed no provider retry events.
  At the time, the limiting bound was the core `MAX_CONVERSATION_ITEMS` ceiling
  of 256, which capped the pilot's configured 8,192 retained items. The official
  SWE-bench evaluator nevertheless marked `sympy__sympy-20590` **resolved**,
  with zero infrastructure failures, ambiguous failures, or evaluator errors.
  The checkout retains the generated patch for inspection; nxa-owned
  containers were cleaned. The evaluator left its task image cached. Artifacts
  and report are under
  `/Volumes/Nayuki/Development/Rust/nexus-benchmark-work/pilot-sympy-qwen-retry-20261024/`;
  server diagnostics are in
  `/private/var/folders/qp/1943jsm56652bhm60grnl74m0000gn/T/opencode/nxa-swebench-qwen-retry-server.log`.

The subsequent runtime repair separates the 8,192-item request representation
ceiling from the normal 256-item policy. Active context evicts oldest complete
exchanges when effective item or aggregate-byte budgets are exceeded, without
splitting calls/results or losing the current task, newest complete exchange,
or pending calls. Opaque continuation prevents unsafe eviction. Numeric logs
report effective budgets and reductions. This is lossy deterministic eviction,
not semantic summarization, and it does not promise knowledge of evicted
investigation results. The aggregate context cap remains 1 MiB; this is not a
provider tokenizer or a guarantee that a model's token window will fit. The
Later live runs completed after this repair, as recorded below, but their saved
diagnostics did not demonstrate an eviction event. They therefore do not yet
validate eviction behavior under live context pressure.

New-task history admission uses the same transactional projection as later
turns. Unknown effects and uncertain evidence cannot be evicted (including
cancelled/timed-out outcomes whose effects remain uncertain). Uncertain results
from a non-completed run are retained only when the corresponding tool was
actually dispatched; pre-dispatch cancellation does not leak the proposed call
into the next run. Terminal-staged uncertain outcomes are materialized as
tool-result items when their call was dispatched; incomplete/unpaired calls are
never carried forward. Omission notices remain pending until a completed
exchange containing the notice is cached. Per-session omission markers are
capped at 128; overflow folds into a runtime-wide, fixed-size fallback notice.
A single model-visible omission notice is charged to the
budget; if it cannot fit safely, the run reaches its limit before calling the
provider. Reduction events report the actual post-deduplication item and byte
counts. Completed runs remain completed even if their final context cannot be
cached. Cache pressure evicts certain exchanges first; if uncertain evidence
cannot fit, a runtime-wide safety latch blocks subsequent model work with
`uncertain history retention budget exhausted`. This latch lasts for that
runtime instance and is not persistent recovery storage.

### Post-repair SymPy reruns and official evaluation (2026-10-24)

These attempts used the existing local Ollama service, not a paid cloud API.
The nxa selection ID `ollama-local/qwen3-27b` maps to the actual wire model
`qwen3.8-27b-iq3m-92k:latest`; these are not two different evaluated models.
Tools ran with `--features container --execution container --benchmark-pilot`,
using the cached SymPy workload image and a dedicated task checkout. Container
isolation remains unvalidated; this result is not security validation.

#### Execution sequence and operational findings

1. The operator initially authorized runner limits of 30 minutes, 150 tool
   calls, 1,500,000 input tokens, and 50,000 output tokens, plus one-shot
   approvals for workspace tools in this task container. The runner gained
   streaming assistant-text logging and optional budget cancellation.
2. Preflight found that the configured Ollama endpoint needed proxy bypass.
   A first session request used the wire model name instead of the nxa model
   ID and returned HTTP 400, before any model run. Selecting `qwen3-27b` fixed
   session creation without changing the actual Ollama model.
3. The budgeted run ended as `cancelled` after 1,213.954 seconds, 65 tool calls,
   and 39 final usage events: 1,549,703 input / 44,819 output tokens. The stop
   reason was `input-token budget reached`. Final-usage-based accounting
   exceeded the input threshold by 49,703 tokens; it is not a strict
   pre-generation token cap. A 476-byte prediction patch was preserved, adding
   `__slots__ = ()` to `Printable`. No official score was run for this attempt.
4. The operator then explicitly requested removal of runner token, time, and
   call limits and a fresh run. The server retained its finite pilot ceilings:
   500 model turns, 4,096 tool calls, and 24 hours. Optional runner limits were
   left unset rather than bypassing runtime validation.
5. The first fresh session request failed with HTTP 503 because the previous
   server shutdown left unresolved container ownership state. Inspection
   matched the ownership record, labels, container IDs, workspace mount, and a
   dead owner PID. Only those identified old resources were reconciled before
   retrying session creation. No model run began during that failed creation.
   Killing the server did not reliably clean up its container resources; this
   is a separate lifecycle issue, not evidence of model failure.
6. The fresh run completed normally in 2,127.538 seconds (35 minutes 28 seconds),
   with 153 tool calls and 128 final usage events: 4,930,308 input / 75,019 output
   tokens. There was no runner budget stop. The final 476-byte patch changed
   only `sympy/core/_print_helpers.py`, adding empty slots to `Printable`.
   `approved_calls` was zero: no approval event was handled, so the opt-in
   approval flag should not be credited with enabling progress in this run.
7. Official scoring was initially omitted from the agent-run workflow. The
   default Python had no `swebench` installation; a subsequent isolated
   `uv run --with swebench==5.0.2` environment supplied the evaluator. Its first
   invocation failed before testing because the local dataset JSON was a
   single object, whereas the loader expects an array. Wrapping the unchanged
   task row in a one-element array fixed the input format.
8. The official evaluator then ran the saved prediction against the task image
   with one worker and a 1,800-second test timeout. It completed in about 25
   seconds and reported **1 resolved / 1 completed**, with zero unresolved,
   infrastructure, ambiguous, or error instances and zero unstopped containers.
   One task image remained cached. This establishes resolution under the
   benchmark's tests, not correctness for every possible SymPy use case.

The fresh run's artifacts are under
`/Volumes/Nayuki/Development/Rust/nexus-benchmark-work/pilot-sympy-qwen-unbounded-20261024/`:

- `model-output.log`: streamed assistant text and final run result.
- `server.log`: startup and runtime diagnostics.
- `sympy__sympy-20590.result.json`: agent termination, usage, and budgets.
- `sympy__sympy-20590.prediction.jsonl`: exact prediction scored by the harness.
- `official-evaluation/dataset.json`: one-element task array for the loader.
- `official-evaluation/report/ollama-local__qwen3-27b.nxa-qwen-sympy-20590-unbounded-20261024.json`:
  official aggregate result.

The earlier budgeted attempt is preserved under the sibling directory
`pilot-sympy-qwen-context-20261024/`. Generated patches must not be discarded
when preparing another attempt. The fresh run's identified workload and gateway
containers were removed after completion; ownership reconciliation and orderly
server shutdown still need a durable operational solution.

Reviewed in-repository evidence is retained in the
[SymPy evidence archive](evidence/nexus-qwen-sympy-20590-unbounded-20261024/report.json):
`report.json` records the resolved result, the passing `test_immutable`
FAIL_TO_PASS test, and 21 passing PASS_TO_PASS tests;
[`patch.diff`](evidence/nexus-qwen-sympy-20590-unbounded-20261024/patch.diff) is the
exact patch applied by the evaluator. Generated files under `/logs/` are ignored,
not deleted. See the [evidence index](evidence/README.md) for reviewed artifacts
from subsequent runs.

#### Why convergence was slow: evidence and limits

The fresh run's assistant log identifies the right class by line 7, states the
root cause and minimal fix by lines 17–31, and claims the first successful
behavior check by lines 33–35. Most subsequent narration concerns validation
and cleanup rather than discovering or changing the final fix:

- Lines 37–67: missing pytest, exploration of SymPy's built-in runner, temporary
  scripts, misunderstood return values, and an incorrect self-written assertion.
- Lines 69–128: repeated MRO/attribute checks, broader regression suites, and
  reverting/restoring the fix to investigate an apparently pre-existing xpass.
- Lines 130–178: repeated checkout/diff confirmation, scratch-file cleanup, and
  multiple purported final checks after the source fix was already stable.

The container's `/workspace/.git` pointed to an unavailable macOS worktree
metadata path. The model consequently resorted to comparing `/workspace` with
the image's separate `/testbed` tree and repeatedly questioned which checkout
was authoritative. This is a concrete environment defect to address.
The task prompt also lacked an explicit validation stopping condition and did
not identify the available test runner.

As an offline environment-only check, a fresh independent clone at the task's
base commit was mounted into the existing nxa SymPy adapter image with network
disabled. Python imported SymPy from `/workspace/sympy`, and the image's own
`bin/test -C --verbose` runner executed a public core test module: 52 passed and
2 expected failures in 18.50 seconds. This verifies that the container has a
working project runner and that imports resolve from the mounted checkout; it
does not verify the agent patch or evaluator result. The benchmark prompt now
states the generic `/workspace` authority and directs agents to follow test
instructions in the current repository rather than assuming pytest or a
particular framework. It does not inject this SymPy-specific command into other
tasks.

The assistant repeatedly alleged scratch-file rewriting or concurrent writes.
Those allegations are **unconfirmed**: saved assistant text is not a complete
tool trace. It does not preserve every command, result, exit status, or per-call
timestamp. Its reported test counts are not independently verified here, and
line positions cannot establish time-to-first-fix. The official resolved result
is stronger evidence than the assistant's test narrative.
No context-reduction event was found in saved diagnostics; repetition cannot
currently be attributed to eviction or missing semantic summaries. A single
successful task also cannot establish a general performance improvement.

#### Incremental optimization recommendations (not implemented)

The best first change is a **container-valid Git checkout**. Prefer a dedicated
checkout whose Git metadata resolves inside the container, rather than exposing
an unrelated host directory to make a worktree pointer resolve. Verify offline
that `git status`, `git diff`, and `git rev-parse HEAD` work from `/workspace`
and that modifications are exactly those captured by the host prediction
export. This addresses an observed defect, has a narrow scope, and can be
validated without another expensive model run.

Next, provide verified environment facts: `/workspace` is the modification root,
Python imports resolve there, and an available project-specific test command
works. Do not reveal gold patches or hidden evaluation tests. Clarifying the
environment must not expand tool permissions or install arbitrary dependencies
at model discretion.

Then make completion criteria explicit in the task instructions: reproduce,
apply the minimal fix, verify the reproduction, run relevant regression tests,
inspect the final diff, and finish. Repeat a passed check only after relevant
code/environment changes or new contradictory evidence; expand testing to
answer a named unresolved risk, not merely for another final confirmation.
This is guidance, not an automatic success declaration or forced early stop.

Before making causal claims about file anomalies or repetition, add a bounded,
redacted structured event trace alongside readable assistant output: call IDs,
tool names/arguments, start/end timestamps, results/exit status, truncation
markers, usage, and context reductions. Establish retention and output-size
limits so observability does not become unbounded or leak secrets.

Compare one change at a time on the same task/model/base commit, with explicit
operator authorization for each live run and no automatic whole-task retries.
Measure time to first valid patch, time from that patch to termination, repeated
checks, tool errors, usage, and official resolution. Preserve exact predictions
and run the official evaluator as a distinct required reporting step; agent
completion alone is not a score. Only consider advisory stagnation detection
after traces distinguish repeated work from legitimate verification. Semantic
summaries and complex runtime stopping heuristics are not the first experiment.

### Deferred task: semantic context summaries

Status: deferred; not implemented. First rerun a long task with deterministic
eviction and look for repeated file reads, repeated failed approaches, or lost
investigation conclusions. If these materially affect progress, implement a
bounded summary of evicted history that preserves established findings,
constraints, attempted approaches, validation results, and remaining work.
Treat summaries as lossy model-generated context, not authoritative evidence:
unknown effects and unfinished calls still require their original safety
records and must never be replayed based only on a summary. Define summary
generation budgets, cancellation and failure behavior, and frontend notices;
charge both generation and retained summaries to the applicable budgets.
Validate with deterministic regressions and an explicitly budgeted local-model
long-task comparison before enabling it by default. This is future work, not a
change to the current eviction behavior or authorization for a live model run.

### Contaminated Astropy challenge attempt (2026-10-24)

A single run of SWE-bench Verified task `astropy__astropy-13398` was stopped
after the agent log showed it had found and begun reconstructing the upstream
solution before completing the task. This is **contaminated and invalid**; it
has no agent score and must not be counted. The separate gold-patch preflight
resolved successfully, but only validated the evaluator environment.

The confirmed leak was the task checkout: it had been cloned from an older local
Astropy workspace whose `origin/main` refs included commits beyond the task's
base revision, including the solution. Public egress was also not independently
verified as blocked, so additional exposure cannot be ruled out. The run was
stopped before a patch was produced or official agent evaluation was run; final
usage is unknown/incomplete. Only the two containers owned by this run were
removed. Logs and the run manifest remain under
`/Volumes/Nayuki/Development/Rust/nexus-benchmark-work/pilot-astropy-13398-unbounded-20261024/`.

Do not reuse this task as a blind sample. Before another challenge run, create a
workspace with a fresh, minimal Git object/ref set anchored at the task base,
audit refs and reachable commits for future fixes, remove upstream remotes, and
restrict task egress before starting the model.

### Exposed Sphinx task attempts (2026-10-24)

The separate SWE-bench Verified task `sphinx-doc__sphinx-9461` was submitted in
two attempts. Attempt 1 ended after provider HTTP 500 errors (17 tool calls,
633.374 seconds); attempt 2 was an explicitly non-blind retry after the issue
statement had already been sent to the same model. Attempt 2 ended with
`ResourceLimit: model output limit reached` (41 tool calls, 819.489 seconds) and
an empty prediction. The official evaluator completed successfully and
classified it as an empty patch: 1 submitted, 0 completed/resolved/unresolved,
0 infrastructure failures, and 0 unstopped containers. The task image remains
as a cache entry. Neither attempt is a task score, and this task must not be
reused as a blind sample. The report and manifest are retained under
`/Volumes/Nayuki/Development/Rust/nexus-benchmark-work/pilot-sphinx-9461-isolated-20261024/`.

Although the pilot's dedicated gateway probe confirmed denied public TCP egress,
the task log also reported no network access and its server emitted a warning
that isolation was unvalidated on native Linux. This does not meet the owner's
requirement for network-capable task Docker environments. Resolve and verify the
intended task-network policy on the actual execution platform before another
agent run; successful image-build networking is not evidence of task-container
network access. The `model output limit reached` result alone does not establish
whether input context or generation output was the limiting factor.

For a one-task run, first make a disposable checkout at the dataset row's
`base_commit`, then build that task's adapter image with its immutable registry
digest:

```sh
docker buildx build --load --platform linux/amd64 \
  --build-arg TASK_IMAGE='swebench/...@sha256:...' \
  -t nxa-swebench-task:pilot \
  -f tools/benchmarks/swebench-task-image.Dockerfile .
```

Start `nxa-server` with `--features container`, explicit `--execution
container`, real tools, immutable gateway/workload image references, and
`--benchmark-pilot`; put the 64-hex bearer token and configured local-provider
credential in environment variables, not command arguments. Then run
`tools/benchmarks/run_nxa_swe_task.py --task-json ROW.json --workspace
CHECKOUT --provider PROVIDER_ID --model MODEL_ID --output-dir RESULTS`. The
server must remain loopback-only. `CHECKOUT` must be a standalone Git clone,
not a `git worktree` or a clone using external object alternates: only the
workspace directory is mounted into the container. For example:

```sh
git clone --no-hardlinks --no-checkout SOURCE_REPO CHECKOUT
git -C CHECKOUT checkout --detach BASE_COMMIT
```

For locally built images, pass the immutable image ID printed by
`docker image inspect IMAGE --format '{{.Id}}'` (the `sha256:...` value) to
`--gateway-image` and `--container-image`. Do not append that image ID to a tag
as `TAG@sha256:...`: locally built images commonly have no `RepoDigests`, so
Docker rejects that reference as missing even though the tagged image exists.

Before starting the server, verify that the process launching it actually has
both the bearer-token variable named by `--auth-token-env` (default
`NXA_BENCH_SMOKE_TOKEN`) and the selected provider credential variable
referenced by `config.json`. On macOS, non-interactive zsh/agent shells do not
necessarily source `.zshrc`; exporting a variable in a separate interactive
terminal does not make it available here. Check presence without printing the
value, for example:

```sh
test -n "${NXA_BENCH_SMOKE_TOKEN:-}" && echo bearer-token-present
test -n "${OLLAMA_API_KEY:-}" && echo provider-credential-present
```

Replace `OLLAMA_API_KEY` with the `credential.env` name for the selected
provider. If either variable is absent, explicitly load it into the server
launch process from the approved secret source; do not put credentials in
command arguments or benchmark artifacts. The runner does not launch the
server or recover credentials from the user's interactive shell.

The runner checks that `.git`, the common Git directory, and object storage are
self-contained before creating a provider session, so a broken host-only
worktree pointer fails fast without spending model tokens. The runner writes
artifacts but does not launch the server, prepare task dependencies, or score
predictions; use the official SWE-bench evaluator after checking that
dependencies required by the task's evaluation script are available to the
agent.

To classify a saved run independently of the agent's exit status, use the
offline summary command (omit `--evaluation-report` if scoring was not run):

```sh
python3 tools/benchmarks/run_nxa_swe_task.py summarize \
  --result RESULTS/INSTANCE.result.json \
  --evaluation-report RESULTS/official-report/REPORT.json
python3 -B -m unittest discover -s tools/benchmarks -p 'test_*.py'
```

This command makes no model/evaluator requests and does not rewrite artifacts.
It reports agent termination, patch size, official evaluation outcome, and
infrastructure classification separately. A resolved patch does not change an
agent's `limit-reached` status into `completed`; a process exit code alone does
not establish that the task was resolved. Report absence is `not-run`, and
evaluator errors and ambiguous infrastructure failures remain distinct.

## Recent Benchmark Observations

Results are grouped by inference environment, with separate tables and counts.
Agent completion is not official resolution. These selected diagnostic runs are
**not a leaderboard score, a general success rate, or a controlled model
comparison**. Agent wall time excludes the separate official evaluator run;
dates are UTC. Links into `../../../nexus-benchmark-work/` refer to preserved local
artifacts outside this repository; they are not available in a standalone clone.

### Local inference: Qwen3.8-27B via Ollama

For the README's single-task difficulty summary, the pinned Verified revision
`78f471bf655a3137b2e8a75af1501690ec009ec3` was checked using only the
`instance_id` and `difficulty` columns. Django 11099, Sphinx 8595, Astropy 14995
and xarray 4094 are `<15 min fix`; SymPy 20590, Astropy 12907 and Matplotlib
23299 are `15 min - 1 hour`; Sphinx 9461 and the five-task hard suite are
`1-4 hours`. Other historical single-task results listed in the README were
not found in that Verified revision and are left unclassified, not assigned
a difficulty from observed runtime. Repeated scored runs are not unique tasks.

The `ollama-local/qwen3-27b` pilot has five scored task runs: **four resolved
and one did not**. Interrupted attempts remain unscored.

**Inference environment:** Qwen3.8-27B, **IQ3_M quantization**, with a configured
**92K context window (94,208 tokens, input plus output)**, served through Ollama
as `qwen3.8-27b-iq3m-92k:latest`. The selection ID above is an alias, not a
different model. These results are not BF16 or 128K-context measurements;
comparisons should account for quantization, context budget, and agent harness.

| Task | Test date (UTC) | Agent wall time | Repair | Official evaluation | Agent termination |
| --- | --- | ---: | --- | --- | --- |
| `sympy__sympy-20590` (summary-fix v2, latest) | 2026-10-25 | 14m 11s | Restore slot-only instances by adding `Printable.__slots__`. | Resolved | Completed |
| `astropy__astropy-12907` (correctness regression rerun) | 2026-10-26 | 14m 36s | Preserve separability matrices in nested compound models. | Resolved | Completed |
| `django__django-11099` | 2026-10-24 | 34m 02s | Reject trailing newlines in username validators. | Resolved | Completed |
| `django__django-11099` (post-rebuild regression rerun) | 2026-10-28 | 25m 17s | Reject trailing newlines in username validators. | Resolved (official SWE-bench 5.0.2, 1/1) | Completed |
| `pallets__flask-4992` (harness validation) | 2026-10-26 | 1h 09m 00s | Pass `open()` keyword arguments through `Config.from_file`. | **Unresolved** | Completed |
| `pylint-dev__pylint-6506` (background attempt 2) | 2026-10-26 | 2h 09m 33s | No patch produced. | Not scored (Ollama server crashed under load; confirmed) | Interrupted |

The 2026-10-28 Django run is a regression rerun of a previously evaluated
task, not a blind sample. It used 42 model requests (including 11 context
summaries), 40 tool calls, and 335,333 input / 49,898 output tokens. The
official evaluator resolved it in 82 seconds with no infrastructure failures.
See the [launch record](../../../nexus-benchmark-work/run-django__django-11099-20261028T020338Z-8c59e82b/launch.json)
and [official evaluation report](../../../nexus-benchmark-work/run-django__django-11099-20261028T020338Z-8c59e82b/official-evaluation/qwen-django-20261028T023105Z-899b2d2e/ollama-local__qwen3-27b.qwen-django-20261028T023105Z-899b2d2e.json).

The Flask run produced a patch that applied cleanly and kept all 19
`PASS_TO_PASS` tests passing. It failed `test_config_from_file_toml` because the
hidden test calls `from_file(..., text=False)`, while the agent implemented
`**open_args` and forwarded `text=False` to `open()`, which rejects it. Its own
`mode="rb"` check passed, so this is an interface mismatch, not an infrastructure
failure: the reported behavior was close but the expected API name was not
inferred. Its 1,969-byte patch had no missing hunks; the agent verified its own
`mode="rb"` example, cleaned up temporary files, and declared completion without
checking the parameter name the hidden test expects.

SymPy was attempted repeatedly. The table reports the latest evaluated run for
each scored task and the latest Pylint interruption, not every attempt; an
earlier SymPy attempt ended with `limit-reached`. The Astropy context-retention
run completed one context reduction and was resolved by the official evaluator;
this single exposed-task
run does not establish that the changes reduced repeated investigation or
caused the successful repair, nor does it validate the semantic-memory vision.
The earlier Astropy prediction included temporary scripts; the context-retention
and correctness-regression predictions did not. The 2026-10-26 Astropy rerun
again resolved officially (FAIL_TO_PASS 2/2, PASS_TO_PASS 13/13); it is a
correctness regression check, not a performance comparison.

The Flask harness-validation run also exercised the recent context and tooling
changes: bounded 8 KiB paged reads (16 KiB maximum) kept file reads near 31 KB
instead of the earlier ~100 KB; task and summarizer requests now use separate
token-calibration windows; and empty summaries get one bounded retry. That run
made 99 model turns and 82 tool calls over 4,140 s, committed five summaries from
34 validated summary responses, and hit no run-ending summary failure. An earlier
18-turn attempt had stopped on a protocol-valid but empty summary after 17
minutes; it also raised the misleading `limit-reached` label that is now reported
as a `Protocol` failure once recovery is exhausted. These changes improve
execution continuity, **not** repair accuracy: the completed Flask run still did
not resolve.

Pylint has two interrupted attempts, neither with a terminal result or prediction.
The first was a foreground invocation interrupted after about an hour, during
its 82nd model request; its exact owned containers were verified and cleaned up.
The persisted session store retains source/tool records but cannot restore the
in-memory active runtime, so that attempt could not be resumed. The second was
background-launched and ran for 2h 09m 33s before the Ollama server crashed under
excessive load. Neither attempt was officially evaluated.

### Hosted inference: DeepSeek V4.1 Flash

These hosted runs used the configured model ID `deepseek-flash` after the local
Ollama endpoint was unavailable. They are not included in the Qwen pilot table
or its counts.

**Inference environment:** DeepSeek's hosted API at `https://api.deepseek.com`,
selected as `deepseek/deepseek-flash`. Quantization and serving hardware were
not recorded. These runs used prepared task images in the offline container
workload. The first Sphinx, Pylint, and Flask runs had no configured
context-window reference; later Pylint follow-ups used harness context-window
references of 94,208 tokens (matching the Qwen profile) and 32,768 tokens. These
are harness references, not claims about DeepSeek's server-side limit. The Sphinx 8595 launch
reused the existing release server (`--no-build`), so it does not validate the
newly added `shell_command` interface; the first Pylint run built the release
server from current source.

| Task | Test date (UTC) | Agent wall time | Repair | Official evaluation | Agent termination |
| --- | --- | ---: | --- | --- | --- |
| `sphinx-doc__sphinx-8595` | 2026-10-26 | 1m 46s | Treat `__all__ = []` as explicitly empty rather than falling back to all members. | Resolved | Completed |
| `sphinx-doc__sphinx-9461` | 2026-10-27 | 1h 49m 12s | Document class properties decorated with `@classmethod` and `@property`. | Resolved | Completed |
| `pylint-dev__pylint-6506` | 2026-10-26 | 2m 21s | Report unrecognized CLI options through argparse usage errors instead of a traceback. | Resolved | Completed |
| `pylint-dev__pylint-6506` (94,208-token context reference) | 2026-10-26 | 2m 31s | Same repair; context-controlled follow-up run. | Resolved | Completed |
| `pylint-dev__pylint-6506` (32,768-token context reference) | 2026-10-26 | 3m 47s | Same repair; context-controlled follow-up run, no compaction observed. | Resolved | Completed |
| `pallets__flask-4992` | 2026-10-26 | 1m 19s | Add `text` mode to `Config.from_file` for binary loaders such as `tomllib.load`. | Resolved | Completed |

The Sphinx 9461 run completed and its unchanged saved patch was **resolved by
the official SWE-bench 5.0.2 evaluator (1/1; no infrastructure failures)**.
During the run, two full-suite pytest commands each hit their `timeout 3000`
limit after **50 minutes**: approximately 02:17–03:07 UTC and 03:07–03:57 UTC.
Both outputs stopped around 37% progress. The first command piped through
`tail`, masking the timeout exit status; the second captured `EXIT=124` and
confirmed the timeout. A subsequent targeted suite completed in 10.84 seconds:
272 passed and one `test_ext_autodoc.py::test_cython` failed. The agent reported
that failure also occurs on the unmodified baseline; that baseline comparison
was not independently verified here. These were intermediate test timeouts,
not an agent-run timeout. The full agent run took 1h 49m 12s, and official
scoring completed separately in about 38 seconds. This previously exposed task
is not a blind evaluation sample. See the [launch record](../../../nexus-benchmark-work/run-sphinx-doc__sphinx-9461-20261027T020949Z-d4776bcc/launch.json)
and [official result](../../../nexus-benchmark-work/run-sphinx-doc__sphinx-9461-20261027T020949Z-d4776bcc/official-evaluation/sphinx-doc__sphinx-9461-prediction-20261027T040234.790700Z-d83b863e5864422b8737ae8c44b8f1d8/evaluation.json).

Sphinx 8595 used 47 model requests and 59 tool calls (940,165 input and 11,286 output
tokens); Pylint used 38 model requests and 42 tool calls (810,483 input and
13,832 output tokens); Flask used 14 model requests and 19 tool calls (107,329
input and 5,992 output tokens). The 94,208-token-context Pylint follow-up used
48 model requests and 43 tool calls (824,105 input and 12,985 output tokens); it
triggered no context compaction. The 32,768-token-context follow-up used 61
model requests and 58 tool calls (1,414,270 input and 18,576 output tokens); it
also triggered no context compaction. Sphinx 9461 used 108 model requests and
114 tool calls (7,195,402 input and 66,390 output tokens), without a configured
context-window reference. These are provider-reported token counts.
Hosted inference was explicitly authorized; the runner had no cumulative token
or spend cap. The credential was loaded from the owner-only `deepseek.env` for
each background process only; the shared provider configuration was not changed.
Evidence:
[run batch](../../../nexus-benchmark-work/lite-diagnostics-v1/suites/lite-diagnostics-v1-20261026T221257Z-7581dfce/batch.json),
[launch record](../../../nexus-benchmark-work/lite-diagnostics-v1/suites/lite-diagnostics-v1-20261026T221257Z-7581dfce/sphinx-doc__sphinx-8595/run-sphinx-doc__sphinx-8595-20261026T221257Z-41b36a30/launch.json),
and [official evaluator result](../../../nexus-benchmark-work/lite-diagnostics-v1/suites/evaluation-prediction-a2e3d22059dc44dbb0a73868956ce902/official/sphinx-doc__sphinx-8595-prediction-20261026T221511.628724Z-11b56200b2ec48449c56d853aaa9cdee/evaluation.json).
Pylint evidence: [run batch](../../../nexus-benchmark-work/lite-diagnostics-v1/suites/lite-diagnostics-v1-20261026T222748Z-f098fba0/batch.json),
[launch record](../../../nexus-benchmark-work/lite-diagnostics-v1/suites/lite-diagnostics-v1-20261026T222748Z-f098fba0/pylint-dev__pylint-6506/run-pylint-dev__pylint-6506-20261026T222755Z-6400a8c7/launch.json),
and [official evaluator result](../../../nexus-benchmark-work/lite-diagnostics-v1/suites/evaluation-prediction-e3f0859627cc436d8e5cce6b6ebd4e6e/official/pylint-dev__pylint-6506-prediction-20261026T223040.009489Z-c6f8b6e5bf0e4f9695dd3c38b2f39522/evaluation.json).
Pylint context-controlled follow-up evidence: [run batch](../../../nexus-benchmark-work/lite-diagnostics-v1/suites/lite-diagnostics-v1-20261026T233955Z-d8632e4d/batch.json),
[launch record](../../../nexus-benchmark-work/lite-diagnostics-v1/suites/lite-diagnostics-v1-20261026T233955Z-d8632e4d/pylint-dev__pylint-6506/run-pylint-dev__pylint-6506-20261026T233956Z-6ec98125/launch.json),
and [official evaluator result](../../../nexus-benchmark-work/lite-diagnostics-v1/suites/evaluation-prediction-574e369bc5684c639d8f080e5b19f1cc/official/pylint-dev__pylint-6506-prediction-20261026T234254.241866Z-4edce9768314456b91f4551fad59807f/evaluation.json).
Pylint 32,768-token-context follow-up evidence: [run batch](../../../nexus-benchmark-work/lite-diagnostics-v1/suites/lite-diagnostics-v1-20261026T234358Z-0879c7f3/batch.json),
[launch record](../../../nexus-benchmark-work/lite-diagnostics-v1/suites/lite-diagnostics-v1-20261026T234358Z-0879c7f3/pylint-dev__pylint-6506/run-pylint-dev__pylint-6506-20261026T234359Z-68a9b74a/launch.json),
and [official evaluator result](../../../nexus-benchmark-work/lite-diagnostics-v1/suites/evaluation-prediction-e7e79a5da02b423fae474952cb1dd1e5/official/pylint-dev__pylint-6506-prediction-20261026T234807.926531Z-741dd5afe4314fbe9196275d6fa7b9a3/evaluation.json).
Flask evidence: [run batch](../../../nexus-benchmark-work/lite-diagnostics-v1/suites/lite-diagnostics-v1-20261026T223311Z-20eb9676/batch.json),
[launch record](../../../nexus-benchmark-work/lite-diagnostics-v1/suites/lite-diagnostics-v1-20261026T223311Z-20eb9676/pallets__flask-4992/run-pallets__flask-4992-20261026T223312Z-adfc89ce/launch.json),
and [official evaluator result](../../../nexus-benchmark-work/lite-diagnostics-v1/suites/evaluation-prediction-d10c7f09e7d2402c819bc9c6815fb01c/official/pallets__flask-4992-prediction-20261026T223451.689810Z-528bce98331c42308f5dd8e74fa79f51/evaluation.json).

### Hosted task records and Verified diagnostic campaigns

These hosted runs used DeepSeek V4.1 Flash through either DeepSeek's API <sup>[1]</sup> or
OpenCode Go <sup>[2]</sup>. They are not included in the Qwen pilot table or its counts.

**Inference environment <sup>[1]</sup>:** DeepSeek's hosted API at `https://api.deepseek.com`,
selected as `deepseek/deepseek-flash`. Quantization and serving hardware were
not recorded. These runs used prepared task images in the offline container
workload. The first Sphinx, Pylint, and Flask runs had no configured
context-window reference; later Pylint follow-ups used harness context-window
references of 94,208 tokens (matching the Qwen profile) and 32,768 tokens. These
are harness references, not claims about DeepSeek's server-side limit. The Sphinx 8595 launch
reused the existing release server (`--no-build`), so it does not validate the
newly added `shell_command` interface; the first Pylint run built the release
server from current source.

| Task | Test date (UTC) | Agent wall time | Repair | Official evaluation | Agent termination |
| --- | --- | ---: | --- | --- | --- |
| `sphinx-doc__sphinx-8595` <sup>[1]</sup> | 2026-10-26 | 1m 46s | Treat `__all__ = []` as explicitly empty rather than falling back to all members. | Resolved | Completed |
| `sphinx-doc__sphinx-9461` <sup>[1]</sup> | 2026-10-27 | 1h 49m 12s | Document class properties decorated with `@classmethod` and `@property`. | Resolved | Completed |
| `pylint-dev__pylint-6506` <sup>[1]</sup> | 2026-10-26 | 2m 21s | Report unrecognized CLI options through argparse usage errors instead of a traceback. | Resolved | Completed |
| `pylint-dev__pylint-6506` (94,208-token context reference) <sup>[1]</sup> | 2026-10-26 | 2m 31s | Same repair; context-controlled follow-up run. | Resolved | Completed |
| `pylint-dev__pylint-6506` (32,768-token context reference) <sup>[1]</sup> | 2026-10-26 | 3m 47s | Same repair; context-controlled follow-up run, no compaction observed. | Resolved | Completed |
| `pallets__flask-4992` <sup>[1]</sup> | 2026-10-26 | 1m 19s | Add `text` mode to `Config.from_file` for binary loaders such as `tomllib.load`. | Resolved | Completed |
| `django__django-12700` <sup>[2]</sup> | 2026-11-04 | 120.136s | Recursively redact sensitive settings inside lists and tuples. | Resolved | Completed |
| `astropy__astropy-14995` <sup>[2]</sup> | 2026-11-04 | 154.833s | Copy the existing mask when the other arithmetic operand has no mask. | Resolved | Completed |
| `psf__requests-1963` <sup>[2]</sup><sup>[3]</sup> | 2026-11-04 | 172.363s | Carry method and body state forward across redirect chains. | **Unresolved** | Completed |
| `pytest-dev__pytest-7373` <sup>[2]</sup> | 2026-11-04 | 469.196s | Evaluate skip and xfail conditions in each module’s context. | Resolved | Completed |
| `pydata__xarray-4094` <sup>[2]</sup> | 2026-11-04 | 395.980s | Drop a conflicting stacked-dimension coordinate when unstacking a dataset. | Resolved | Completed |
| `scikit-learn__scikit-learn-25570` <sup>[2]</sup> | 2026-11-04 | 1114.897s | Handle empty column selections in pandas-output ColumnTransformer. | Resolved | Completed |
| `matplotlib__matplotlib-23299` <sup>[2]</sup><sup>[4]</sup> | 2026-11-04 | 651.621s | Avoid closing figures when switching to the same backend; does not satisfy the official test. | **Unresolved** | Completed |
| `pytest-dev__pytest-5787` <sup>[5]</sup> | 2026-11-07 | 53m 23s | Preserve chained exceptions when serializing test reports. | Resolved | Completed |
| `django__django-11885` <sup>[5]</sup> | 2026-11-07 | 2h 14m 49s | Combine fast-delete queries for related objects. | Resolved | Completed |
| `pylint-dev__pylint-4551` <sup>[5]</sup><sup>[6]</sup> | 2026-11-07 | 1h 20m 10s | Use type annotations when inferring UML attribute types; missing an interface required by the official test. | **Unresolved / ambiguous** | Completed |
| `django__django-16263` <sup>[5]</sup><sup>[7]</sup> | 2026-11-07 | 5h 57m 54s | Prune unused annotations during aggregation; some unnecessary subqueries remain. | **Unresolved** | Completed |
| `django__django-16560` <sup>[5]</sup> | 2026-11-07 | 22m 25s | Support custom validation error codes in model constraints. | Resolved | Completed |

<small>[1] DeepSeek API runs used the inference environment described above.</small><br>
<small>[2] OpenCode Go selection `opencode-go/deepseek-v4-1-flash` (wire model
`deepseek-v4.1-flash`); five resolved and two unresolved under official
SWE-bench 5.0.2. Blind status was not established. The task workload ran in a
network-disconnected container while the host accessed the hosted model;
evaluation used separate containers. Each run had a 24-hour and 4,096-tool-call
limit. Agent tool calls in table order: 21, 25, 30, 43, 45, 65, 73.</small><br>
<small>[3] All seven FAIL_TO_PASS tests passed, but two PASS_TO_PASS tests failed
with HTTPS certificate verification errors. An environment effect is possible
but has not been established by a same-environment baseline; the official
unresolved result stands.</small><br>
<small>[4] The official FAIL_TO_PASS test `test_no_backend_reset_rccontext`
failed with an `agg` versus `module://aardvark` backend assertion. Both unresolved
reports marked `infra_failure` false.</small><br>
<small>[5] Five selected SWE-bench Verified tasks, pinned at revision
`78f471bf655a3137b2e8a75af1501690ec009ec3`, used OpenCode Go with the model in
[2] and official SWE-bench 5.0.2: three resolved and two unresolved. The dataset
labels these tasks `1-4 hours`; selection favored larger reference patches and
is neither representative nor established blind. All five gold-patch preflights
resolved. Workloads were network-disconnected, with hosted inference on the host
and separate scoring containers. Each run allowed 24 hours and 4,096 tool calls;
a temporary 120-second provider first-response timeout was used. The pytest
attempt was restarted after an earlier interrupted attempt. Tool calls in table
order: 60, 76, 87, 171, 91.</small><br>
<small>[6] The official report marked this unresolved and ambiguous
(`no_tests_collected`): the test import of `get_annotation` failed. The agent's
local tests passed, but did not establish the required interface.</small><br>
<small>[7] One of three FAIL_TO_PASS tests passed; two failed because the SQL
still contained an unnecessary subquery. All reported PASS_TO_PASS tests passed;
the report marked `infra_failure` false.</small>

### Concurrent simple-task attempt: OpenCode Go / DeepSeek V4.1 Flash

On 2026-11-08, five SWE-bench Verified tasks annotated `<15 min fix` were
selected to test concurrent model runs rather than task difficulty. The same
OpenCode Go selection and temporary 120-second provider first-response timeout
as [5] were used; official scoring remained sequential. All five gold-patch
preflights resolved. These are diagnostic smoke runs, not a representative or
blind sample, and the short wall times reflect the deliberately simple tasks.

| Task | Agent wall time | Tool calls | Official evaluation |
| --- | ---: | ---: | --- |
| `pytest-dev__pytest-7521` | 10m 00s | 47 | Resolved |
| `sphinx-doc__sphinx-8269` | 9m 31s | 34 | Resolved |
| `pylint-dev__pylint-4970` | 33m 07s | 108 | Resolved |
| `django__django-11179` | 40m 01s | 54 | Resolved |
| `sympy__sympy-12096` | — | — | **Not run** (launcher preflight) |

Four model runs executed concurrently and all four official evaluations
resolved. Their cumulative agent time was about 92m 40s; the concurrent wall
time was about 40 minutes, limited by the longest task. No provider retries were
recorded during these runs. The fifth task, `sympy__sympy-12096`, stopped before
inference because the benchmark launcher had no repository import-preflight
mapping for SymPy; it produced no prediction and has no official model result.
An earlier candidate, `psf__requests-1921`, was excluded before the run because
its own gold patch failed three PASS_TO_PASS tests in this environment.

### Thirty-task six-group concurrency campaign

On 2026-11-08, 30 SWE-bench Verified tasks annotated
`<15 min fix` were run in six sequential groups of five concurrent model
attempts. Official scoring was sequential within each group. The same OpenCode
Go selection and temporary 120-second provider first-response timeout as [5]
were used. All 30 gold-patch preflights resolved. Each attempt allowed 24 hours
and 4,096 tool calls; workloads were network-isolated and scoring used separate
containers. This is a selected diagnostic sample, not a blind or representative
benchmark, and the simple-task selection explains the high resolved count.

Twenty-eight tasks were officially resolved. `django__django-15127` was
unresolved because the hidden test expected `LEVEL_TAGS` on the messages storage
base, and `scikit-learn__scikit-learn-12585` produced no patch after 1h 33m and
198 tool calls. No provider retries were recorded. Cumulative agent time was
about 6h 33m; the six-group campaign took about 4h 13m of wall time.

| Group | Tasks (agent time, tool calls, official result) | Resolved |
| --- | --- | ---: |
| 1 | `django__django-12209` — 1h 05m 01s, 97 calls, resolved.<br>`sphinx-doc__sphinx-9711` — 8m 25s, 42 calls, resolved.<br>`pytest-dev__pytest-5809` — 1m 16s, 14 calls, resolved.<br>`scikit-learn__scikit-learn-14141` — 4m 05s, 19 calls, resolved.<br>`pydata__xarray-4629` — 3m 00s, 21 calls, resolved. | 5/5 |
| 2 | `django__django-12419` — 11m 59s, 51 calls, resolved.<br>`sphinx-doc__sphinx-8721` — 9m 12s, 58 calls, resolved.<br>`pytest-dev__pytest-7205` — 6m 53s, 34 calls, resolved.<br>`scikit-learn__scikit-learn-13328` — 1m 20s, 13 calls, resolved.<br>`pydata__xarray-6461` — 9m 59s, 50 calls, resolved. | 5/5 |
| 3 | `django__django-15127` — 2m 57s, 31 calls, **unresolved**.<br>`sphinx-doc__sphinx-7889` — 19m 31s, 49 calls, resolved.<br>`pytest-dev__pytest-10081` — 3m 33s, 25 calls, resolved.<br>`scikit-learn__scikit-learn-13779` — 4m 40s, 30 calls, resolved.<br>`pylint-dev__pylint-6903` — 6m 52s, 46 calls, resolved. | 4/5 |
| 4 | `django__django-11066` — 57s, 10 calls, resolved.<br>`sphinx-doc__sphinx-9320` — 2m 07s, 26 calls, resolved.<br>`pytest-dev__pytest-6202` — 13m 02s, 51 calls, resolved.<br>`scikit-learn__scikit-learn-13496` — 6m 21s, 37 calls, resolved.<br>`pylint-dev__pylint-7277` — 11m 03s, 51 calls, resolved. | 5/5 |
| 5 | `sphinx-doc__sphinx-7440` — 36m 48s, 93 calls, resolved.<br>`pytest-dev__pytest-7432` — 7m 57s, 37 calls, resolved.<br>`scikit-learn__scikit-learn-12585` — 1h 33m 48s, 198 calls, **empty-patch**.<br>`pallets__flask-5014` — 2m 13s, 28 calls, resolved.<br>`astropy__astropy-7166` — 7m 43s, 56 calls, resolved. | 4/5 |
| 6 | `sphinx-doc__sphinx-7910` — 13m 49s, 46 calls, resolved.<br>`sphinx-doc__sphinx-8459` — 5m 08s, 46 calls, resolved.<br>`sphinx-doc__sphinx-8475` — 27m 01s, 38 calls, resolved.<br>`pytest-dev__pytest-7982` — 3m 07s, 29 calls, resolved.<br>`scikit-learn__scikit-learn-13135` — 3m 11s, 18 calls, resolved. | 5/5 |

### Thirty medium-task dynamic concurrency campaign

On 2026-11-08/09, 30 selected SWE-bench Verified `15 min - 1 hour` tasks
across seven repositories used OpenCode Go `opencode-go/deepseek-v4-1-flash`,
dataset revision `78f471bf655a3137b2e8a75af1501690ec009ec3` and evaluator
5.0.2. All 30 gold-patch preflights resolved. Five model workers dynamically
refilled; scoring was sequential after the attempts. The task workloads were
network-isolated, inference was hosted, and scoring used separate containers.
Each attempt allowed 24 hours and 4,096 tool calls; the 120-second provider
first-response timeout was temporary, not a product default. No automatic
model retries were planned. One task failed preflight before inference.

Results: **20 resolved, six unresolved, two empty-patch, one preflight failure
without a prediction, and one ambiguous evaluation failure**. The raw 20/30
is a selected-sample result, not a general success rate; blind status was not
established. Excluding three operationally affected attempts gives 20/27, but
that retrospective subset is not an unbiased estimate of model capability or
a replacement for the full denominator. Cumulative agent time was 32,491.76 s,
with 1,649 tool calls, 47,387,997 input / 775,324 output tokens and zero
provider retries recorded in the pool logs.

Each row groups five selected tasks; times are agent durations, not evaluation
or end-to-end wall times. A dash indicates the field was not recorded.

| Group | Tasks (agent time, tool calls, agent outcome; official result) | Resolved |
| --- | --- | ---: |
| 1 | `astropy__astropy-7671` — 4350.0s, 86 calls, completed; **empty-patch**<br>`astropy__astropy-14365` — 180.7s, 29 calls, completed; **resolved**<br>`astropy__astropy-13453` — 369.1s, 54 calls, completed; **resolved**<br>`astropy__astropy-14182` — 688.8s, 68 calls, completed; **resolved**<br>`astropy__astropy-13033` — 4571.1s, 256 calls, failed; **empty-patch** | 3/5 |
| 2 | `django__django-10973` — 241.4s, 24 calls, completed; **resolved**<br>`django__django-16877` — 195.5s, 30 calls, completed; **unresolved**<br>`django__django-11333` — 122.7s, 17 calls, completed; **resolved**<br>`django__django-16950` — 867.4s, 79 calls, completed; **unresolved**<br>`django__django-11206` — 102.7s, 19 calls, completed; **resolved** | 3/5 |
| 3 | `django__django-16502` — 5339.2s, 92 calls, completed; **unresolved**<br>`pydata__xarray-3677` — 337.2s, 34 calls, completed; **resolved**<br>`pydata__xarray-4966` — 547.7s, 32 calls, completed; **resolved**<br>`pydata__xarray-3151` — 591.3s, 39 calls, completed; **resolved**<br>`pydata__xarray-7393` — 2455.9s, 50 calls, completed; **resolved** | 4/5 |
| 4 | `pydata__xarray-7233` — 733.6s, 34 calls, completed; **resolved**<br>`scikit-learn__scikit-learn-14053` — 168.9s, 19 calls, completed; **resolved**<br>`scikit-learn__scikit-learn-25747` — 1031.3s, 51 calls, completed; **unresolved**<br>`scikit-learn__scikit-learn-10844` — 228.8s, 29 calls, completed; **resolved**<br>`scikit-learn__scikit-learn-25931` — 343.9s, 28 calls, completed; **resolved** | 4/5 |
| 5 | `scikit-learn__scikit-learn-14629` — 849.9s, 66 calls, completed; **resolved**<br>`sphinx-doc__sphinx-8593` — 300.2s, 37 calls, completed; **resolved**<br>`sphinx-doc__sphinx-8035` — 457.0s, 55 calls, completed; **resolved**<br>`sphinx-doc__sphinx-7985` — 1838.3s, 78 calls, completed; **unresolved**<br>`sphinx-doc__sphinx-10614` — 1736.6s, 73 calls, completed; **unresolved** | 3/5 |
| 6 | `sphinx-doc__sphinx-10673` — 1660.2s, 132 calls, completed; **resolved**<br>`pytest-dev__pytest-7571` — 1066.2s, 44 calls, completed; **resolved**<br>`pytest-dev__pytest-5631` — 300.9s, 30 calls, completed; **resolved**<br>`pylint-dev__pylint-6386` — —, — calls, not started; **no prediction (preflight failed)**<br>`pylint-dev__pylint-4661` — 815.3s, 64 calls, completed; **ambiguous-failure** | 3/5 |

The six unresolved reports had `infra_failure=false`: Django 16877 failed four
FAIL_TO_PASS tests; Django 16950 passed target tests but failed one PASS_TO_PASS
test; Django 16502, scikit-learn 25747 and Sphinx 10614 each failed a target
test; Sphinx 7985 failed two target tests. Pylint 4661's evaluator classified
the outcome as `ambiguous-failure`; a reported test failed, but that is not a
clean official unresolved classification and its cause remains uncertain.

Astropy 13033 encountered `session operation history is full` at the store's
256-record bound, despite the larger run budget. Astropy 7671 reported a broad
search deadline followed by an unavailable/poisoned worker; no patch was
applied. Pylint 6386 timed out in preflight on `docker exec ... git status`,
so inference did not start. Concurrent resource contention is a plausible
contributor to timeouts, not an established cause: no controlled concurrency
comparison or resource measurements establish that five workers caused these
failures. The storage limit is a separate capacity constraint. A lower-pressure
comparison and resource sampling would be needed before recommending a safe
concurrency or attributing a change in success rate to pressure.

The findings warrant reconciling session record capacity with run limits,
examining timeout and worker recovery semantics, and improving the distinction
between preflight, agent, empty-patch and evaluator outcomes. No automatic
retries, worker recovery or changes to limits are implied by these observations.
See the [issue review](../review/MEDIUM_BENCHMARK_REVIEW_2026-11-09.md) for
additional evidence and recommendations. The [campaign summary](../../../nexus-benchmark-work/verified-medium30-v1/pool-20261109/summary.json)
and per-task logs are local artifacts outside the repository; logs may contain
sensitive task interactions and should not be published without review.

### Medium 30 rerun after session/runtime fixes

On 2026-11-09/10, the same fixed 30-task `15 min - 1 hour` selection was rerun
after the session-store journal, source-batch persistence, selected-session
cache, backend-availability propagation and container gateway-lifecycle changes.
The source baseline was `39c6d24`, plus the then-working-tree benchmark-tool and
container changes. All 30 adapter images were rebuilt from that source; the
model, dataset revision `78f471bf655a3137b2e8a75af1501690ec009ec3`, evaluator
5.0.2, five-worker dynamic refill, temporary 120-second provider first-byte
timeout and 24-hour / 4,096-tool-call budgets matched the first medium campaign.
All **30/30 gold-patch preflights resolved** before inference.

Live attempts: **29 agent completed, one agent failed, and all 30 produced
nonempty patches**. The failed attempt was `sphinx-doc__sphinx-10673`: a delayed
worker completed with `BackendState::Unavailable`, and the runtime stopped with
`ToolFailure` rather than dispatching another call. Its 7,817-byte patch was
still captured and was officially resolved.

Official results: **23 resolved, five unresolved, and two ambiguous failures**.
The raw selected-sample result is **23/30 (76.7%)**. There were no empty patches
and no missing predictions. Cumulative agent time was **26,562.283 seconds
(about 7h 22m 42s)**, with **1,491 tool calls** and **46,071,350 input /
759,602 output tokens**. Token totals exclude the failed attempt because its
final usage was incomplete/null. Official evaluation ran in two batches because
the first batch stopped on an ambiguous result; the second batch covered the
five remaining tasks. Both batches and the merged summary are local artifacts.

| Group | Tasks (agent time, tool calls, agent outcome; official result) | Resolved |
| --- | --- | ---: |
| 1 | `astropy__astropy-7671` — 1061.7s, 69 calls, completed; **resolved**<br>`astropy__astropy-14365` — 205.7s, 30 calls, completed; **resolved**<br>`astropy__astropy-13453` — 315.2s, 44 calls, completed; **resolved**<br>`astropy__astropy-14182` — 1047.4s, 90 calls, completed; **resolved**<br>`astropy__astropy-13033` — 328.3s, 28 calls, completed; **unresolved** | 4/5 |
| 2 | `django__django-10973` — 134.9s, 21 calls, completed; **resolved**<br>`django__django-16877` — 187.5s, 30 calls, completed; **unresolved**<br>`django__django-11333` — 350.6s, 46 calls, completed; **resolved**<br>`django__django-16950` — 1373.5s, 58 calls, completed; **resolved**<br>`django__django-11206` — 1483.9s, 26 calls, completed; **resolved** | 4/5 |
| 3 | `django__django-16502` — 4266.0s, 78 calls, completed; **unresolved**<br>`pydata__xarray-3677` — 543.1s, 28 calls, completed; **resolved**<br>`pydata__xarray-4966` — 1522.7s, 68 calls, completed; **resolved**<br>`pydata__xarray-3151` — 432.1s, 32 calls, completed; **resolved**<br>`pydata__xarray-7393` — 606.6s, 57 calls, completed; **resolved** | 4/5 |
| 4 | `pydata__xarray-7233` — 408.0s, 30 calls, completed; **resolved**<br>`scikit-learn__scikit-learn-14053` — 124.1s, 20 calls, completed; **resolved**<br>`scikit-learn__scikit-learn-25747` — 933.1s, 58 calls, completed; **unresolved**<br>`scikit-learn__scikit-learn-10844` — 148.0s, 17 calls, completed; **resolved**<br>`scikit-learn__scikit-learn-25931` — 412.9s, 29 calls, completed; **resolved** | 4/5 |
| 5 | `scikit-learn__scikit-learn-14629` — 773.9s, 64 calls, completed; **resolved**<br>`sphinx-doc__sphinx-8593` — 425.3s, 69 calls, completed; **resolved**<br>`sphinx-doc__sphinx-8035` — 467.1s, 57 calls, completed; **resolved**<br>`sphinx-doc__sphinx-7985` — 934.1s, 66 calls, completed; **unresolved**<br>`sphinx-doc__sphinx-10614` — 2205.2s, 127 calls, completed; **ambiguous-failure** (`no_tests_collected`) | 3/5 |
| 6 | `sphinx-doc__sphinx-10673` — 4490.5s, 92 calls, failed; **resolved**<br>`pytest-dev__pytest-7571` — 86.6s, 21 calls, completed; **resolved**<br>`pytest-dev__pytest-5631` — 176.5s, 23 calls, completed; **resolved**<br>`pylint-dev__pylint-6386` — 599.8s, 66 calls, completed; **resolved**<br>`pylint-dev__pylint-4661` — 517.9s, 47 calls, completed; **ambiguous-failure** (`missing_module`) | 4/5 |

The five unresolved tasks were Astropy 13033, Django 16877 and 16502,
scikit-learn 25747 and Sphinx 7985. The two ambiguous results were Sphinx 10614
(`no_tests_collected`) and Pylint 4661 (`missing_module`); neither is counted as
resolved, and their root causes were not isolated. Evaluation stopped on each
ambiguous result and was continued in a separate batch rather than silently
retrying it.

This rerun is not a controlled comparison with the first medium campaign. The
first run produced **20 resolved, six unresolved, two empty patches, one
preflight failure and one ambiguous result**; the rerun produced no empty patch
and no preflight failure. The same fixed tasks and model make the two runs
useful follow-up evidence, but runtime, harness, date and host conditions
differed. The higher count is not proof that a particular fix caused an
improvement, and 23/30 remains a selected diagnostic sample rather than a blind
or representative success rate.

The rerun also exercised the container gateway lifecycle under Docker Desktop.
Bounded gateway preparation and cleanup waits were raised to 120 and 15 seconds,
and preflight `git status` checks to 300 seconds, after real prepares exceeded
the earlier limits. Hosted-endpoint `prepare` now accepts the same explicit
`--allow-hosted-inference` opt-in as live runs while still forcing
`--prepare-only`. These are operational hardening changes, not model or benchmark
scores.

Merged evidence: [campaign summary](../../../nexus-benchmark-work/verified-medium30-v2/campaign-summary.json).
Per-task logs and session archives remain local and may contain sensitive task
interactions; do not publish them without review.

### Shared evaluation workflow and suite progress

A repeatable ten-task diagnostic suite, fixed to dataset revision
`b0dde1093fe417d83b7184254edf8199c1f0dff5` and SWE-bench evaluator `5.0.2`, lives
in `tools/benchmarks/swe_suite.json`. Preparation, sequential batches, official
scoring, and offline summaries are separate explicit steps that never invoke a
model implicitly. Of the ten suite tasks, Flask has completed local-Qwen and
hosted-DeepSeek scored runs; Sphinx and Pylint have separately recorded
DeepSeek V4.1 Flash scored runs. Pylint also has two earlier local-Qwen
interrupted, unscored attempts; the remaining seven tasks have prepared images
and offline environment checks but no live model result at that time; later
Verified campaigns are recorded above.

**Mandatory benchmark operation rule:** SWE-bench model runs must always be
started and supervised as background jobs. Never run them as foreground,
blocking tool executions. Confirm the background process is alive before
continuing other work, preserve its logs and artifacts, and resume reporting
from the same session when it completes. If interrupted, record the attempt as
incomplete and do not silently retry or claim a score. The historical Pylint
foreground interruption is recorded above.

See the [earlier pilot methodology and run records](#local-pilot-status-2026-10-24)
and the [reliability follow-up backlog](../tasks/09-agent-reliability.md) for
remaining work on convergence, verification, result recording, and cleanup.

## Comparison with other agent loop caps

There is no standardized unit called a "turn" across coding agents: one
framework's iteration may include several model calls, tool actions, or
sub-agent steps. For scale, the OpenHands Software Agent SDK reports
`max_iteration_per_run` defaulting to 500; the Claude Agent SDK exposes a
configurable `maxTurns` option (its official example sets 3) rather than
establishing a cross-product default. nxa therefore uses 500 model turns as a
generous benchmark-only ceiling, not as an equivalence claim. Its independent
24-hour wall-clock, 4,096 tool-call, context-item, and per-tool limits remain
active: "as unlimited as possible" is not literally unlimited, and no total
token ceiling is currently enforced.

References: [OpenHands SDK issue documenting the 500-iteration default](https://github.com/openhands/software-agent-sdk/issues/6104),
[Claude Agent SDK TypeScript reference](https://code.claude.com/docs/en/agent-sdk/typescript).

Artifacts (temporary, outside the repository checkout) are under
`/Volumes/Nayuki/Development/Rust/nexus-benchmark-work/`: the base-commit task
checkout, empty prediction, and official gold/prediction reports. No
benchmark-specific execution defaults were added to nxa; daily execution
remains local by default. The nxa workload/gateway prototypes were removed
after the run, and the benchmark task image remains cached in Docker for
possible later use.

## Primary references

- [SWE-bench evaluation guide](https://github.com/SWE-bench/SWE-bench/blob/main/docs/guides/evaluation.md): prediction format, Docker evaluation, Lite recommendation, cache behavior, and result artifacts.
- [SWE-bench quickstart](https://github.com/SWE-bench/SWE-bench/blob/main/docs/guides/quickstart.md): dataset variants and validating the setup with a gold patch.
- [SWE-bench Verified](https://www.swebench.com/verified.html): human-validated subset description.
- [Terminal-Bench repository](https://github.com/harbor-framework/terminal-bench): task benchmark and Harbor usage; README recommends running oracle solutions repeatedly before evaluating an agent.
- [Terminal-Bench 4.0 announcement](https://www.tbench.ai/news/terminal-bench-4-0): resource calibration, task fixes, saturated-task removal, and remaining sources of evaluation error.
- [Harbor ACP documentation](https://www.harborframework.com/docs/agents/acp): registry and local ACP agent integration, credential forwarding, and run artifacts.
- [Harness-Bench paper, arXiv:2605.27922v2](https://arxiv.org/abs/2605.27922v2): task construction, module-level scoring, model–harness comparisons, limits, and analysis.
- [Harness-Bench project website](https://www.harness-bench.ai/): task taxonomy, methodology summary, and published leaderboard.
- [Harness-Bench source repository](https://github.com/Qihoo360/harness-bench): runner, task catalog, evaluator, and operational documentation; pin a commit before any reproduction.
- [Token-consumption study on SWE-bench Verified](https://arxiv.org/abs/2604.22750): agentic token usage, input-token dominance, model differences, and run-to-run variability; results are from OpenHands, not nxa.
- [Public Terminal-Bench 4.0 Harbor run](https://hub.harborframework.com/jobs/3de0aee9-6de7-4d94-83c4-ac5e789fe757) and [second model run](https://hub.harborframework.com/jobs/a5758f1a-9ef2-4100-9893-34a99c99bd9c): observed tokens and cost for specific 330-trial runs.
- Project context: [`tools/perf/README.md`](../../tools/perf/README.md), [`docs/design/05-performance.md`](../design/05-performance.md), and [`QUICKSTART.md`](../../QUICKSTART.md).
