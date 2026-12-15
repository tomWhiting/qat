# Keep this in the consuming project. Both edits and new kinds are local to it.
{
  extend = { review, base, ... }: {
    review-portability = (review "journeys" "What prevents a colleague from making this change on another machine?") // {
      instructions = "Identify the dependencies and one change the caller can make independently.";
      example = {
        kind = "review-portability";
        title = "Share a review definition";
        description = "Assess who can change and share a question.";
        target = "Changing a question in an existing review";
        context = [{
          source = "Team practice";
          content = "The team keeps its Nix definitions beside the briefs in its project checkout.";
        }];
        journeys = [{ id = "J1"; text = "Can a second developer change a question without rebuilding anything?"; }];
      };
    };
    plan = base.plan // { instructions = "Name the first change the caller can try."; };
  };
}
