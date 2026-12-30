# DEFINITION_OF_DONE
A task is done only if all are true:
- [ ] Acceptance criteria in IMPLEMENTATION_PLAN met, with tests
- [ ] TESTING_REQUIREMENTS checks ran; output reported
- [ ] No rule in AGENT_RULES broken; no contract changed without approval
- [ ] Errors use defined codes; failure and cancel paths tested
- [ ] No sensitive values in logs
- [ ] Audit event written for every new state change
- [ ] Docs and ADRs updated where behaviour differs
- [ ] Unknowns and limitations listed explicitly

A release additionally needs the MVP acceptance criteria and human sign-off. "Tests pass" alone is never a claim of accounting safety.
