# Can every assignment be checked item by item?

Implement

Worker report · Independent acceptance pending

## Context

**Commissioning rule**

The commissioner defines the items before dispatch. Each answer must carry its own sign-off, explanation and evidence.

**Harness requirement**

Use inline schemas without remote references. Attach assignment metadata at the host.

## Stories

How can the person in this story now accomplish what they set out to do?

### S1 · Met? Yes

> As the commissioner, I can add a criterion and have the harness require a new answer without editing a schema by hand.

The compiler makes each supplied item ID a required response key. A missing answer fails before rendering.

- *Observed* · test\_pair.py · test\_address\_each\_new\_item — Adding C3 rejected the previous answer. An explicit no with an explanation passed. A yes with no evidence failed.

## Criteria

How did you meet this criterion? Point to the result that demonstrates it.

### C01 · Met? Yes

> Supply the research input and output schemas, including an individual answer for each entry in questions.

The brief separates terminal manuals from internal help. One question has a documented answer. The other stays open because neither manual gives the default.

- *Observed* · pairs/research/input.schema.json and pairs/research/output.schema.json — The example validated against both schemas. Q1, Q2 each have an individual attestation in pairs/research/result.json.

### C02 · Met? Yes

> Supply the experiment input and output schemas, including an individual answer for each entry in trials.

The median and worst run have separate comparisons against the control. A failed latency criterion stays visible beside those results.

- *Observed* · pairs/experiment/input.schema.json and pairs/experiment/output.schema.json — The example validated against both schemas. T1, T2 each have an individual attestation in pairs/experiment/result.json.

### C03 · Met? Yes

> Supply the design input and output schemas, including an individual answer for each entry in design\_questions.

The overlay choice and the small-screen fallback are independent design questions. Each answer identifies its trade-off.

- *Observed* · pairs/design/input.schema.json and pairs/design/output.schema.json — The example validated against both schemas. D1, D2 each have an individual attestation in pairs/design/result.json.

### C04 · Met? Yes

> Supply the plan input and output schemas, including an individual answer for each entry in milestones.

Keyboard selection and mouse capture are separate handoffs. The blocked mouse story stays open even though both planning milestones have answers.

- *Observed* · pairs/plan/input.schema.json and pairs/plan/output.schema.json — The example validated against both schemas. M1, M2 each have an individual attestation in pairs/plan/result.json.

### C05 · Met? Yes

> Supply the implement input and output schemas, including an individual answer for each entry in checks.

The help keys have separate criteria. Changing the mapping does not certify the terminal behaviour. A passed execution check requires observed evidence.

- *Observed* · pairs/implement/input.schema.json and pairs/implement/output.schema.json — The example validated against both schemas. T1 each have an individual attestation in pairs/implement/result.json.

### C06 · Met? Yes

> Supply the review-standards input and output schemas, including an individual answer for each entry in standards.

Each standard has its own assessment. The colour violation and the missing width evidence remain attached to different rules.

- *Observed* · pairs/review-standards/input.schema.json and pairs/review-standards/output.schema.json — The example validated against both schemas. V1, V2, V3 each have an individual attestation in pairs/review-standards/result.json.

### C07 · Met? Yes

> Supply the review-intent input and output schemas, including an individual answer for each entry in intentions.

The review follows each plan step back to the request and records unrequested work against the relevant step.

- *Observed* · pairs/review-intent/input.schema.json and pairs/review-intent/output.schema.json — The example validated against both schemas. V1, V2, V3, V4, V5, V6 each have an individual attestation in pairs/review-intent/result.json.

### C08 · Met? Yes

> Supply the review-adversarial input and output schemas, including an individual answer for each entry in challenges.

Each attempted counterexample gets a separate answer. The supplied ASCII runs cannot establish the four untested cases.

- *Observed* · pairs/review-adversarial/input.schema.json and pairs/review-adversarial/output.schema.json — The example validated against both schemas. V1, V2, V3, V4 each have an individual attestation in pairs/review-adversarial/result.json.

### C09 · Met? Yes

> Supply the review-perspective input and output schemas, including an individual answer for each entry in steps.

The first-use journey separates opening, finding the search command and quitting. Evidence identifies simulated interpretations as inferences.

- *Observed* · pairs/review-perspective/input.schema.json and pairs/review-perspective/output.schema.json — The example validated against both schemas. V1, V2, V3 each have an individual attestation in pairs/review-perspective/result.json.

### C10 · Met? Yes

> Supply the review-labels input and output schemas, including an individual answer for each entry in labels.

Five labels get five independent assessments. Evidence for the position cue cannot substitute for an assessment of the mode label.

- *Observed* · pairs/review-labels/input.schema.json and pairs/review-labels/output.schema.json — The example validated against both schemas. V1, V2, V3, V4, V5 each have an individual attestation in pairs/review-labels/result.json.

### C11 · Met? Yes

> Supply the review-repetition input and output schemas, including an individual answer for each entry in occurrences.

The header, keys list and footer are assessed separately so a useful repetition can survive.

- *Observed* · pairs/review-repetition/input.schema.json and pairs/review-repetition/output.schema.json — The example validated against both schemas. V1, V2, V3 each have an individual attestation in pairs/review-repetition/result.json.

### C12 · Met? Yes

> Supply the review-explanation input and output schemas, including an individual answer for each entry in passages.

The review treats the three paragraphs separately and identifies which one interrupts the decision to press F.

- *Observed* · pairs/review-explanation/input.schema.json and pairs/review-explanation/output.schema.json — The example validated against both schemas. V1, V2, V3 each have an individual attestation in pairs/review-explanation/result.json.

### C13 · Met? Yes

> Supply the review-opinions input and output schemas, including an individual answer for each entry in choices.

Wrapping, theme and search behaviour have distinct answers. Each is traced to who controls that choice.

- *Observed* · pairs/review-opinions/input.schema.json and pairs/review-opinions/output.schema.json — The example validated against both schemas. V1, V2, V3 each have an individual attestation in pairs/review-opinions/result.json.
