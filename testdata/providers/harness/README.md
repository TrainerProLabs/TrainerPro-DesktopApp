# Harness contract fixtures

Synthetic responses for the Harness endpoints TrainerPro consumes: protected-resource
and OIDC discovery metadata, current-view scheduled-workout pages and error bodies.
`{{origin}}` is replaced with the stub server's origin in tests.

These were written by hand from `packages/api-client/openapi.json` at
TrainerPro-Harness commit `666e05e`. Replace them with the fixtures Harness generates
from its real router once that drift-checked set exists; see
[the plan](../../../docs/roadmap-plans/harness-plan-source.md).
