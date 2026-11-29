# Adaptive Execution — Kernel Foundation

**Status:** Implemented foundation  
**Branch:** `adaptive-local-first-execution`

## Purpose

Syntra Kernel must decide whether an objective needs model inference at all before selecting a model provider.

The first implementation is intentionally small and deterministic. It lives in
`src/agi_core/execution.rs` and does not depend on OpenAI, Anthropic, Gemini,
Ollama, llama.cpp, or any other provider.

The strategy ladder is:

1. deterministic computation
2. cached result
3. existing local memory
4. lightweight local model
5. larger local model
6. local hybrid execution
7. remote model/service, only when explicitly permitted

This establishes the invariant:

> Every cognitive objective should use the least powerful sufficient mechanism,
> subject to correctness, governance, resource, privacy, and reliability constraints.

## Fanless-device policy

Execution policy treats fanless operation as a first-class constraint. A candidate
can be rejected when its estimated CPU pressure exceeds the configured fanless
threshold, even when that candidate is otherwise sufficient.

The initial resource model is deliberately coarse. It is a policy boundary, not a
hardware telemetry implementation. Future hardware/resource measurement can feed
real observations into the same interface without changing the strategy ladder.

## Network and paid-service independence

The default policy is local-only, disallows remote execution, and disallows paid
services. Remote execution therefore cannot become an accidental dependency.

Commercial providers remain compatible with the architecture because the planner
does not know provider names. A future provider abstraction can consume the
selected `RemoteModel` or local-model plan after policy approval.

## What this does not implement yet

This slice does **not**:

- execute models;
- implement provider adapters;
- implement persistent semantic memory;
- measure real CPU, RAM, thermal, latency, energy, or monetary cost;
- learn strategy rankings from historical execution;
- expose new SyntraLang syntax.

Those belong to later runtime/infrastructure slices. The current API is deliberately
small enough to be reused by those systems without forcing a provider or execution
backend into SyntraLang.

## Verification

The module includes unit tests covering:

- deterministic-over-model selection;
- cache-over-model selection;
- fanless CPU rejection;
- remote rejection by default;
- explicit remote enablement;
- distinction between insufficiency and policy conflict;
- paid-service rejection by default.
