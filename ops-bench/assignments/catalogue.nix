# Each kind can override the question, item group, extra context and Lyx profile.
{ work, question, review, text, ... }:
{
  research = (question "questions" "What did you find? Cite the sources and separate observation from inference.") // {
    extra.direction = text // { enum = [ "internal" "external" "mixed" ]; };
  };
  experiment = (work "trials" "What did the comparison with the control show, under what conditions and limits?") // {
    extra.hypothesis = text;
  };
  design = question "design_questions" "What design do you propose here, and what trade-off led you to it?";
  plan = (work "milestones" "How will this be delivered? Specify order, dependencies, handoff and the check for completion.") // {
    meaning = "True when the plan covers this milestone and its completion check. This makes no claim of implementation.";
  };
  implement = work "checks" "What did you run, what did you expect, and what actually happened?";

  review-standards = review "standards" "Where does the target meet or breach this standard? Explain applicability.";
  review-intent = review "intentions" "How does the target satisfy the original intent and the latest corrections?";
  review-adversarial = review "challenges" "What would falsify this claim? Describe the smallest case and what you established.";
  review-perspective = (review "steps" "What does this person encounter here? Separate observed behaviour from role play.") // {
    extra.perspective = text;
  };
  review-labels = review "labels" "What does this label tell the user? Could it go without losing an essential cue or accessible name?";
  review-repetition = review "occurrences" "Where else does this appear? Explain whether the repetition serves a purpose.";
  review-explanation = (review "passages" "What does the reader need at this point? What could be shorter or deferred?") // {
    extra.audience = text;
  };
  review-opinions = review "choices" "Who requested this choice? Identify unsupported assumptions and effects on user control.";
}
