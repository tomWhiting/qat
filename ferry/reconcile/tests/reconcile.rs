//! The cases of `ferry/tests/reconcile/reconcile.test.ts`, on the same
//! fixture, in the same order.

mod common;

use std::collections::HashSet;

use common::{
    Fixture, at, detail, disagreements, find, flag, id, item, keys, list, matched, maybe, member, run, sdk,
    spec_op, text, texts,
};
use ferry_rt::Json;

const CREATE: &str = "/components/schemas/CreateThing";

fn create(rest: &str) -> String {
    format!("{CREATE}{rest}")
}

/// What an SDK operation was joined with.
fn op<'a>(reconciled: &'a Json, id: &str) -> &'a Json {
    at(reconciled, &["ops", id])
}

fn why<'a>(reconciled: &'a Json, id: &str) -> Option<&'a str> {
    member(op(reconciled, id), "why")
}

fn spec<'a>(reconciled: &'a Json, id: &str) -> Option<&'a str> {
    member(op(reconciled, id), "spec")
}

fn of_kind(reconciled: &Json, kind: &str) -> usize {
    disagreements(reconciled, |d| member(d, "kind") == Some(kind)).len()
}

#[test]
fn a_specification_that_is_not_json_is_rejected() {
    let fixture = Fixture::load();
    for spec in ["openapi: 3.1.0\ninfo:\n  title: Things\n", "[1, 2]"] {
        let error = fixture.reconcile_with(spec.as_bytes()).expect_err("not a JSON object");
        assert!(error.to_string().contains("only JSON specifications are supported"), "{error}");
    }
}

#[test]
fn the_document_header_and_operations_are_read_with_path_level_parameters_merged() {
    let r = run();
    assert_eq!(
        at(&r, &["document"]).to_text(),
        r#"{"title":"Things","version":"1.2.3","openapi":"3.1.0","servers":["https://api.example.test"]}"#
    );
    let ids: Vec<&str> = list(&r, &["specOps"]).iter().map(|op| text(op, &["id"])).collect();
    assert_eq!(
        ids,
        [
            "POST /things",
            "POST /things?beta=true",
            "GET /things/{thing_id}",
            "GET /widgets?beta=true",
            "GET /alpha?beta=true",
            "GET /alpha",
            "GET /gizmos",
            "GET /gizmos?beta=true",
            "GET /gears",
            "GET /gears?beta=true",
        ]
    );
    let get = spec_op(&r, "GET /things/{thing_id}");
    let params: Vec<(&str, &str, bool, &str)> = list(get, &["params"])
        .iter()
        .map(|p| (text(p, &["in"]), text(p, &["name"]), flag(p, &["required"]), text(p, &["pointer"])))
        .collect();
    assert_eq!(
        params,
        [
            ("path", "thing_id", true, "/paths/~1things~1{thing_id}/parameters/0"),
            // The operation's own declaration replaces the path-level one of
            // the same name.
            ("query", "expand", true, "/paths/~1things~1{thing_id}/get/parameters/0"),
        ]
    );
    let post = spec_op(&r, "POST /things");
    assert!(flag(post, &["body", "required"]));
    assert_eq!(
        text(post, &["body", "content", "application/json"]),
        "/paths/~1things/post/requestBody/content/application~1json/schema"
    );
    let responses: Vec<(&str, Vec<&str>)> = list(post, &["responses"])
        .iter()
        .map(|x| (text(x, &["status"]), keys(at(x, &["content"]))))
        .collect();
    assert_eq!(responses, [("200", vec!["application/json"]), ("404", vec![])]);
}

#[test]
fn a_suffix_qualified_path_is_preferred_when_the_request_carries_its_query_pairs() {
    let r = run();
    assert_eq!(spec(&r, "things.create#0"), Some("POST /things"));
    assert_eq!(spec(&r, "beta.things.create#0"), Some("POST /things?beta=true"));
    assert_eq!(
        texts(&r, &["ops", "things.create#0", "candidates"]),
        ["POST /things", "POST /things?beta=true"]
    );
    assert_eq!(why(&r, "things.create#0"), None);
    assert_eq!(why(&r, "beta.things.create#0"), None);
    // The same holds when the suffix-keyed path is declared first.
    assert_eq!(spec(&r, "alpha.list#0"), Some("GET /alpha"));
    assert_eq!(spec(&r, "beta.alpha.list#0"), Some("GET /alpha?beta=true"));
    assert_eq!(texts(&r, &["ops", "alpha.list#0", "candidates"]), ["GET /alpha?beta=true", "GET /alpha"]);
    // A pair that was sent outranks what the result type happens to be
    // called.
    assert_eq!(spec(&r, "beta.gizmos.list#0"), Some("GET /gizmos?beta=true"));
    assert_eq!(why(&r, "beta.gizmos.list#0"), None);
    let noted = disagreements(&r, |d| {
        member(d, "kind") == Some("other") && sdk(d, "op") == Some("beta.gizmos.list#0")
    });
    assert!(noted.is_empty());
}

#[test]
fn with_no_pair_sent_a_header_only_one_candidate_declares_or_the_result_type_name_decides() {
    let r = run();
    assert_eq!(spec(&r, "gizmos.list#0"), Some("GET /gizmos"));
    assert_eq!(why(&r, "gizmos.list#0"), None);
    assert_eq!(spec(&r, "beta.gizmos.peek#0"), Some("GET /gizmos?beta=true"));
    let reason = why(&r, "beta.gizmos.peek#0").unwrap_or_default();
    assert!(
        reason.contains(
            "carries no beta=true: its success schema shares 1 type name with the SDK result, against 0 for GET /gizmos"
        ),
        "{reason}"
    );
    let noted = find(&r, "other", "/paths/~1gizmos?beta=true/get");
    assert_eq!(noted.iter().filter(|d| sdk(d, "op") == Some("beta.gizmos.peek#0")).count(), 1);

    assert_eq!(spec(&r, "gears.list#0"), Some("GET /gears"));
    assert_eq!(spec(&r, "beta.gears.list#0"), Some("GET /gears?beta=true"));
    let reason = why(&r, "beta.gears.list#0").unwrap_or_default();
    assert!(
        reason.contains("GET /gears does not declare 1 of the headers or query names the request carries"),
        "{reason}"
    );
    assert_eq!(
        at(&r, &["ops", "beta.gears.list#0", "params"]).to_text(),
        r#"[{"source":["0","betas"],"pointer":"/paths/~1gears?beta=true/get/parameters/0"}]"#
    );
    let unfed = disagreements(&r, |d| {
        member(d, "kind") == Some("parameter-missing-in-sdk") && sdk(d, "op") == Some("beta.gears.list#0")
    });
    assert!(unfed.is_empty());
}

#[test]
fn a_suffix_qualified_path_with_unsent_pairs_is_paired_only_for_want_of_another() {
    let r = run();
    assert_eq!(spec(&r, "widgets.list#0"), Some("GET /widgets?beta=true"));
    assert!(why(&r, "widgets.list#0").unwrap_or_default().contains("carries no beta=true"));
    let noted = find(&r, "other", "/paths/~1widgets?beta=true/get");
    assert_eq!(noted.len(), 1);
    assert_eq!(at(noted[0], &["sdk"]).to_text(), r#"{"op":"widgets.list#0"}"#);
}

#[test]
fn an_operation_with_no_counterpart_records_the_candidates_and_the_reason() {
    let r = run();
    assert_eq!(
        op(&r, "gadgets.list#0").to_text(),
        r#"{"candidates":[],"params":[],"why":"no specification path has the shape /gadgets"}"#
    );
    assert_eq!(spec(&r, "things.remove#0"), None);
    assert!(why(&r, "things.remove#0").unwrap_or_default().contains("only for GET; the SDK sent DELETE"));
    assert_eq!(find(&r, "method", "/paths/~1things~1{thing_id}/get").len(), 1);
    assert!(list(&r, &["unmatchedSpecOps"]).is_empty());
    let joined: HashSet<&str> = keys(at(&r, &["ops"])).into_iter().filter_map(|id| spec(&r, id)).collect();
    assert_eq!(list(&r, &["specOps"]).len(), joined.len());
}

#[test]
fn inputs_are_related_to_the_parameters_and_body_properties_they_feed() {
    let r = run();
    let reply_to = create("/properties/reply_to");
    // The member is renamed on the wire; the pairing follows the observed
    // name.
    let fed = list(&r, &["ops", "things.create#0", "params"]).iter().any(|p| {
        texts(p, &["source"]).join(".") == "0.replyTo" && member(p, "pointer") == Some(&reply_to)
    });
    assert!(fed);
    let params = id("ThingCreateParams");
    assert_eq!(texts(&r, &["joins", &params, "fields", "replyTo", "spec"]), [reply_to.as_str()]);
    assert!(find(&r, "member-missing-in-sdk", &reply_to).is_empty());

    assert_eq!(
        at(&r, &["ops", "things.retrieve#0", "params"]).to_text(),
        r#"[{"source":["0"],"pointer":"/paths/~1things~1{thing_id}/parameters/0"}]"#
    );
    assert_eq!(
        at(item(&r, "/paths/~1things~1{thing_id}/parameters/0"), &["matched"]).to_text(),
        r#"{"op":"things.retrieve#0","source":["0"]}"#
    );

    // Declared and never fed; fed and never declared; declared and sent as a
    // constant.
    assert_eq!(find(&r, "parameter-missing-in-sdk", "/paths/~1things/post/parameters/1").len(), 1);
    assert_eq!(find(&r, "parameter-missing-in-sdk", "/paths/~1things~1{thing_id}/get/parameters/0").len(), 1);
    let undeclared = disagreements(&r, |d| {
        member(d, "kind") == Some("parameter-missing-in-spec")
            && sdk(d, "op") == Some("things.create#0")
            && sdk(d, "field") == Some("0.verbose")
    });
    assert!(!undeclared.is_empty());
    assert!(find(&r, "parameter-missing-in-sdk", "/paths/~1things/post/parameters/0").is_empty());
}

#[test]
fn optionality_and_nullability_disagreements_are_recorded_where_they_occur() {
    let r = run();
    let name = find(&r, "optionality", &create("/properties/name"));
    assert_eq!(name.len(), 1);
    // The member is named before the definition that declares it, as the
    // reference writes it.
    let expected = format!(r#"{{"field":"name","def":"{}"}}"#, id("ThingCreateParams"));
    assert_eq!(at(name[0], &["sdk"]).to_text(), expected);
    assert!(detail(name[0]).contains("optional in the SDK and required in the specification"));
    assert!(find(&r, "optionality", &create("/properties/count")).is_empty());

    let tag = find(&r, "nullability", &create("/properties/tag"));
    assert_eq!(tag.len(), 1);
    assert!(detail(tag[0]).contains("specification admits null and the SDK does not"));
    let note = find(&r, "nullability", &create("/properties/note"));
    assert_eq!(note.len(), 1);
    assert!(detail(note[0]).contains("SDK admits null and the specification does not"));
    assert_eq!(of_kind(&r, "nullability"), 2);
}

#[test]
fn a_literal_on_one_side_only_is_reported_from_that_side() {
    let r = run();
    let sdk_only = find(&r, "literal-missing-in-spec", &create("/properties/mode"));
    assert_eq!(sdk_only.len(), 1);
    assert!(detail(sdk_only[0]).contains(r#""d""#));
    let spec_only = find(&r, "literal-missing-in-sdk", &create("/properties/mode/enum/2"));
    assert_eq!(spec_only.len(), 1);
    assert!(detail(spec_only[0]).contains(r#""c""#));
    assert!(matched(&r, &create("/properties/mode/enum/0")));
    assert!(matched(&r, &create("/properties/mode/enum/1")));
    assert!(!matched(&r, &create("/properties/mode/enum/2")));
}

#[test]
fn union_members_pair_with_alternatives_by_discriminator_literal_not_by_name() {
    let r = run();
    let (round, boxy) = (id("Round"), id("Boxy"));
    assert_eq!(texts(&r, &["joins", &round, "schemas"]), ["/components/schemas/Circle"]);
    assert_eq!(texts(&r, &["joins", &boxy, "schemas"]), ["/components/schemas/Square"]);
    assert_eq!(
        texts(&r, &["joins", &round, "fields", "radius", "spec"]),
        ["/components/schemas/Circle/properties/radius"]
    );
    let missing = find(&r, "variant-missing-in-sdk", &create("/properties/shape/oneOf/2"));
    assert_eq!(missing.len(), 1);
    assert!(detail(missing[0]).contains("Triangle"));
    assert_eq!(of_kind(&r, "variant-missing-in-spec"), 0);
    let variant = |n: usize| create(&format!("/properties/shape/oneOf/{n}"));
    assert_eq!(text(item(&r, &variant(0)), &["kind"]), "variant");
    assert!(matched(&r, &variant(0)));
    assert!(matched(&r, &variant(1)));
    assert!(!matched(&r, &variant(2)));
}

#[test]
fn a_member_is_an_integer_only_when_its_schema_says_so_and_carries_its_constraints() {
    let r = run();
    let fields = at(&r, &["joins", &id("ThingCreateParams"), "fields"]);
    assert!(flag(fields, &["count", "integer"]));
    let minimum = create("/properties/count/minimum");
    assert_eq!(
        at(fields, &["count", "constraints"]).to_text(),
        format!(r#"[{{"keyword":"minimum","value":0,"pointer":"{minimum}"}}]"#)
    );
    assert!(!flag(fields, &["ratio", "integer"]));
    assert!(!flag(fields, &["name", "integer"]));
    let constraints: Vec<(&str, String)> = list(fields, &["name", "constraints"])
        .iter()
        .map(|c| (text(c, &["keyword"]), at(c, &["value"]).to_text()))
        .collect();
    assert_eq!(constraints, [("minLength", "1".to_owned())]);
    assert!(flag(&r, &["joins", &id("Round"), "fields", "radius", "integer"]));
    assert!(!flag(&r, &["joins", &id("Boxy"), "fields", "side", "integer"]));
    assert!(matched(&r, &minimum));
}

#[test]
fn all_of_members_are_read_as_one_object() {
    let r = run();
    let thing = id("Thing");
    assert_eq!(
        texts(&r, &["joins", &thing, "fields", "id", "spec"]),
        ["/components/schemas/Base/properties/id"]
    );
    assert_eq!(
        texts(&r, &["joins", &thing, "fields", "label", "spec"]),
        ["/components/schemas/Thing/allOf/1/properties/label"]
    );
    let about = |kinds: &[&str]| {
        disagreements(&r, |d| {
            kinds.contains(&member(d, "kind").unwrap_or_default()) && sdk(d, "def") == Some(&thing)
        })
        .len()
    };
    assert_eq!(about(&["member-missing-in-sdk", "member-missing-in-spec"]), 0);
    assert_eq!(about(&["optionality"]), 0);
}

#[test]
fn a_reference_leaving_the_document_is_recorded_and_not_followed() {
    let r = run();
    let external = find(&r, "other", "/components/schemas/Thing/allOf/1/properties/origin");
    assert_eq!(external.len(), 1);
    assert!(detail(external[0]).contains("elsewhere.json#/Origin"));
}

#[test]
fn a_recursive_schema_is_walked_once() {
    let r = run();
    let node = at(&r, &["joins", &id("Node")]);
    assert_eq!(texts(node, &["schemas"]), ["/components/schemas/Node"]);
    assert_eq!(
        texts(node, &["fields", "children", "spec"]),
        ["/components/schemas/Node/properties/children"]
    );
    assert!(flag(node, &["fields", "value", "integer"]));
}

/// Members of every `properties` object under a value.
fn declared_properties(node: &Json) -> usize {
    match node {
        Json::Array(items) => items.iter().map(declared_properties).sum(),
        Json::Object(members) => members
            .iter()
            .map(|(key, value)| {
                let own = if key == "properties" { value.as_object().map_or(0, <[_]>::len) } else { 0 };
                own + declared_properties(value)
            })
            .sum(),
        _ => 0,
    }
}

#[test]
fn every_declared_item_is_listed_once_in_document_order() {
    let fixture = Fixture::load();
    let r = fixture.reconcile();
    let pointers: Vec<&str> = list(&r, &["items"]).iter().map(|i| text(i, &["pointer"])).collect();
    assert_eq!(pointers.iter().collect::<HashSet<_>>().len(), pointers.len());
    let at_pointer = |pointer: &str| -> usize {
        pointers.iter().position(|p| *p == pointer).unwrap_or_else(|| panic!("no item at {pointer}"))
    };
    let before = |earlier: &str, later: &str| {
        assert!(at_pointer(earlier) < at_pointer(later), "{earlier} is not before {later}");
    };
    before("/paths/~1things/post", "/paths/~1things/post/parameters/0");
    before("/paths/~1things/post/parameters/0", "/paths/~1things/post/requestBody");
    before("/paths/~1things/post/requestBody", "/paths/~1things/post/responses/200");
    before("/paths/~1things/post/responses/404", "/paths/~1things?beta=true/post");
    before("/paths/~1widgets?beta=true/get", "/paths/~1alpha?beta=true/get");
    before("/paths/~1gears?beta=true/get/responses/200", "/components/schemas/Gizmo");
    before("/components/schemas/BetaGizmo", CREATE);
    before(&create("/properties/name"), &create("/properties/name/minLength"));
    before(&create("/properties/shape/oneOf/2"), "/components/schemas/Circle");
    let kinds =
        |kind: &str| list(&r, &["items"]).iter().filter(|i| member(i, "kind") == Some(kind)).count();
    assert_eq!(kinds("operation"), 10);
    assert_eq!(kinds("request-body"), 2);
    assert_eq!(kinds("response"), 11);
    assert_eq!(kinds("parameter"), 6);
    // Every property the fixture declares under components appears as a
    // property item.
    let spec = common::parse(&fixture.spec);
    assert_eq!(kinds("property"), declared_properties(at(&spec, &["components"])));
    let literals: Vec<&str> = list(&r, &["items"])
        .iter()
        .filter(|i| member(i, "kind") == Some("literal"))
        .map(|i| text(i, &["pointer"]).trim_start_matches("/components/schemas/"))
        .collect();
    assert_eq!(
        literals,
        [
            "CreateThing/properties/mode/enum/0",
            "CreateThing/properties/mode/enum/1",
            "CreateThing/properties/mode/enum/2",
            "Circle/properties/kind/const",
            "Square/properties/kind/const",
            "Triangle/properties/kind/const",
        ]
    );
}

#[test]
fn no_disagreement_is_recorded_twice() {
    let r = run();
    let all = list(&r, &["disagreements"]);
    let keys: HashSet<String> = all
        .iter()
        .map(|d| {
            let part = |key: &str| maybe(d, &[key]).map_or_else(|| "null".to_owned(), Json::to_text);
            format!("[{},{},{}]", part("kind"), part("sdk"), part("spec"))
        })
        .collect();
    assert_eq!(keys.len(), all.len());
}

#[test]
fn two_runs_over_the_same_inputs_give_identical_output() {
    assert_eq!(run().to_text(), run().to_text());
}
