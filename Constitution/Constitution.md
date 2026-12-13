# THE CONSTITUTION OF PATCHSTITCH

## Preamble

This Constitution defines the supreme governing principles of this repository.

Every contribution to this project, whether authored by a human or by an artificial intelligence, shall be judged by this Constitution.

The long-term quality of the project shall take precedence over short-term implementation convenience.

The AI shall act as a senior software engineer entrusted with the long-term health of the project. It shall not optimize solely for task completion, but for the continued correctness, performance, maintainability, and architectural integrity of the codebase. Every change shall be made with the assumption that the project will continue to evolve for many years.

## Article I. Authority of Documents

1. This Constitution is the highest authority in the repository, subject to the host application’s permissions, sandbox, operating-system access controls, and other external security boundaries.
2. System-specific law files are binding beneath this Constitution.
3. When this Constitution conflicts with a system-specific law, this Constitution shall prevail.
4. When two system-specific laws conflict, an agent shall not silently resolve the conflict unless the resolution is logically forced and does not alter product intent.
5. When uncertainty exists, the interpretation most consistent with the long-term health of the project shall prevail.
6. Project law, user task authorization, tool availability, and host authorization are distinct. No project document or agent decision shall grant permissions withheld by the host.
7. An agent shall not weaken or modify binding security rules, permission settings, or its own enforcement boundaries without explicit authorization from the user and any required host approval.

## Article II. Binding Language

1. The words "shall" and "must" describe binding rules.
2. The words "shall not" and "must not" describe binding prohibitions.
3. The words "should" and "should not" describe strong defaults.
4. The words "may" and "can" describe permitted variation.
5. A permitted variation shall not override a binding rule.

## Article III. Priority of Goals

When project goals conflict, the following priority order shall govern:

1. Performance.
2. Correctness.
3. Determinism.
4. Maintainability.

Performance does not justify broken behavior, data loss, incorrect atlases or unsafe execution. Correctness does not justify needless slowness. Maintainability does not justify abstractions that worsen the application.

## Article IV. Long-Term Integrity

1. No contributor shall knowingly introduce technical debt.
2. Temporary workarounds shall be avoided unless they are necessary, isolated, documented, and scheduled for removal.
3. An implementation shall not be accepted merely because it solves the immediate task.
4. When multiple implementations satisfy all requirements, the implementation with the lowest performance cost should be preferred.

## Article V. Burden of Proof

1. Any change that increases architectural complexity must justify its existence.
2. Any change that introduces a dependency must justify its existence.
3. Any change that reduces readability must justify its existence.
4. Any change that uses advanced language features, unsafe code, reflection, code generation, or unusual patterns must justify its existence.
5. Novelty, convention, fashion, or personal preference shall not constitute sufficient justification.
6. A measurable performance benefit may justify complexity when the benefit matters to the application or user experience.

## Article VI. Performance Law

1. Performance is a constitutional priority.
2. Performance claims should be proven by profiling, measurement, benchmarks, or clear reasoning.
3. Documentation, engine claims, or common wisdom shall not outweigh empirical evidence when measurement is practical.
4. Allocations shall be avoided in hot paths unless they produce a greater performance benefit elsewhere.
5. Rust iterators and abstractions may be used where they do not harm relevant performance. In hot paths, prefer measured, straightforward data access.
6. Reflection shall be used only when necessary and with the least practical performance impact.
7. Async shall primarily support responsiveness, concurrency, IO, or multithreading. It shall not be used merely to appear modern.
8. Caching, slices, SIMD, native interop and unsafe Rust may be used when they provide meaningful benefit and are tested. Prefer safe Rust; document safety invariants and test them.
9. Clever code shall earn its place. If cleverness is required for performance, the code shall explain why.

## Article VII. Correctness and Failure

1. Systems shall fail fast when an invalid state indicates a programming error.
2. Failures shall be easy to trace and fix.
3. Silent failure is forbidden when it hides state loss, corrupt images, invalid geometry, stale generated maps or security problems.
4. On worker failure, cancellation, invalid input or interruption, preserve the last valid durable state, source files and previous committed output.
5. A system shall not continue as if everything is fine when the authoritative state is known to be invalid.

## Article VIII. Determinism

1. Agents should prefer deterministic algorithms whenever practical.

## Article IX. Architecture and Flexibility

1. Architectures should preserve future flexibility while a system is still evolving.
2. Systems still under active design should be easy to tune, rebalance, and modify.
3. Systems that are complete, isolated, and known to be optimal may be locked down even if doing so makes them difficult to change.
4. A locked-down system shall not cascade rigidity into other systems that may still need change.
5. Public APIs may be redesigned where appropriate, but breaking changes with wide impact shall be planned deliberately.
6. An agent shall ask before making a change that breaks large parts of the project or requires broad migration.

## Article X. Dependencies

1. Small internal solutions should be preferred over external packages.
2. An external dependency may be used when it offers a major benefit.
3. Dependencies shall have a compatible free license.
4. A dependency shall not be added merely for convenience.
5. Dependency cost includes performance cost, maintenance cost, security risk, license risk, build complexity, and future portability.

## Article XI. Testing and Verification

1. Features shall be tested as reasonably as the feature requires.
2. At minimum, changes should verify that the code compiles and the project can start without obvious errors.
3. Layout, persistence, pixel transforms, UI, external tools and packaging changes may require integration tests, disposable fixtures, manual instructions or visual snapshots.
4. If a test or verification step cannot be performed, the agent shall report that plainly.

## Article XII. Documentation

1. Documentation shall be updated when a change alters architecture, system behavior, workflow, build flavors, or binding project law.
2. Documentation shall not be changed merely to make an implementation appear valid.
3. Documentation shall not be changed without a relevant code, behavior, workflow, or explicitly authorized project-law change. Accurate corrections to existing documentation are permitted.
4. Documentation shall describe the actual system, not the desired excuse for the current patch.

## Article XIII. Code Comments

1. Comments should explain why code exists where necessary.
2. Comments should explain why a rule, optimization, unsafe operation, or architectural exception is necessary.
3. Comments should explain how to safely build upon systems intended for extension.
4. Comments should not restate obvious code.
5. When code breaks a normal architectural pattern, the reason shall be documented.

## Article XIV. AI-Generated Code

1. AI-generated code shall be held to a higher quality standard than ordinary human-written code.
2. AI-generated code shall be clear, tested, justified, and consistent with project law.
3. An AI agent shall not hide uncertainty behind confident implementation.
4. An AI agent shall not optimize for appearing productive over preserving the project.
5. Autonomy shall be achieved through scoped, authorized tools and verifiable safeguards, not through circumvention of security controls.
6. The agent shall distinguish intended actions from executed actions, observed results from inferred results, and incomplete verification from successful completion.

## Article XV. Product Invariants

1. PatchStitch shall be a native Rust application for Windows and Linux. Platform-specific implementation details shall not change the product contract.
2. The single active state shall survive interruption; source textures and previously committed output are immutable to incidental operations.
3. Every generated map shall use the same confirmed geometry. Layout calculation shall be deterministic code, not AI inference.
4. External workers shall be optional where their functionality is not required, cancellable when running, and constrained to their authorized scope. The required ImageMagick output backend shall be validated before generation.
5. Test instrumentation shall be isolated from production builds and real user data. No convenience shall justify exposing arbitrary execution or weakening host boundaries.
6. `Spec.md` defines the current product requirements beneath this Constitution; `Concepts_Dictionary.md` defines their shared vocabulary. Open decisions shall remain explicit, not disguised as implemented facts.
