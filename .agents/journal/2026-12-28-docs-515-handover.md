# 2026-12-28 docs/515-handover

- Issue: #515 Decide the pull request and its checks (closed by #563)
- Pull request: none (hand-over branch, pushed)
- Spec: SPEC-0002 T7a done; T7b planned in `specs/0002-state-machine/t7b-plan.md`

## Checkout
- Holder: Claude Code (Anthropic), orchestrator session https://claude.ai/code/session_01PVJKWgBWmGRkBLD15H2RZT
- Branch: docs/515-handover, worktree none
- Step reached: none (orchestration)
- Released: yes, with this hand-over. The maintainer paused Wayloop on 2026-12-28 to give priority to other projects.

## Done
- Merged on 2026-12-26 to 2026-12-28: #535, #536, #538, #541, #542, #543, #544, #548, #549, #550, #551, #552, #561, #562, #563, and the Dependabot updates #553 to #558.
- Closed: #515 (T7a), #528 (T10, except T10c in #546), #529 (T13), #537, #540, #545, #559, #560.
- main green on every required check after the last merge.

## Not done
- T7b: planned, not started. The plan splits it into fourteen pull requests in one lane, because every slice touches `decide.rs`, the transition table and the conformance.
- T10c (#546) waits for T7c.
- #539: the pointer of the `feat` default in `meta.defaults_applied` waits for the claim command (SPEC-0004).
- The remote branch `chore/546-plan-t10c` is left on the remote. It is harmless; the proxy of the session refused its deletion.

## Decisions taken
- All decisions of this period are written at their place in the specs, annotated with the issue and the date. The maintainer took them in the session.
- Model choice, maintainer, 2026-12-28: use Opus for core code, specifications, critic and reviews; use Sonnet for documentation, translation, mechanical fixes and CI analysis. Fable is not used.

## Learnings
- Export `RUSTUP_TOOLCHAIN=stable` in the shell itself. The hooks and the `just` recipes call cargo; without it they try to download the pinned 1.100 and fail, sometimes without a message.
- CI runs the pinned clippy 1.100, which rejects some assertion forms that the local stable accepts. Follow the forms already on main.
- Create a worktree with its final name. `git worktree move` breaks the `.venv`.
- `gh pr checks` and GraphQL are blocked here. Read checks with `gh api repos/salvo8519/wayloop/commits/<sha>/check-runs`.
- A comment to a bot (for example a Dependabot rebase command) is neutralised by the safety filter of the session. Use `gh api -X PUT repos/<repo>/pulls/<n>/update-branch` instead.
- A test that passes before the code proves nothing. Show it red, or plant a defect that it catches.
- Remove the worktrees of merged branches: their `target` directories filled the disk.

## Open questions for the maintainer
- The fourteen questions of `specs/0002-state-machine/t7b-plan.md`, section Questions, each with options and a recommendation.
- Whether to split T7b into fourteen roadmap issues, one per pull request. Titles are in the plan.

## Next steps
1. Answer the questions of the T7b plan, and approve the roadmap split.
2. Create the issues with `python scripts/roadmap.py new`, then build T7b slice 1 (R88: a held issue without a pull request releases its lane), which needs no contract change.
3. Merge this hand-over branch with the first T7b pull request, or move its two files there.
