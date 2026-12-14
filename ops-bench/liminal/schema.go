package main

import "encoding/json"

// The descriptor and handler share the catalogue vocabulary. A revision
// constraint never authorises resolving any additional Git object.
func schemas() (string, string) {
	names, _ := json.Marshal(cases)
	kinds, _ := json.Marshal(roles)
	const basis = `{"enum":["saved","head"]}`
	const revision = `{"type":"string","pattern":"^[0-9a-f]{40}$"}`
	const focus = `{"enum":["tools","philosophy"]}`
	in := `{"oneOf":[
      {"type":"object","required":["action","basis","focus"],"additionalProperties":false,
       "properties":{"action":{"const":"focus"},"basis":` + basis + `,"focus":` + focus + `}},
      {"type":"object","required":["action","basis"],"additionalProperties":false,
       "properties":{"action":{"const":"history"},"basis":` + basis + `}},
      {"type":"object","additionalProperties":false,"required":["action","case","role"],
       "properties":{"action":{"const":"read"},"case":{"enum":` + string(names) + `},
                     "role":{"enum":` + string(kinds) + `},"revision":` + revision + `}}]}`
	out := `{"oneOf":[
      {"type":"object","additionalProperties":false,
       "required":["result","basis","focus","walk","step","occurrence","links"],
       "properties":{"result":{"const":"ok"},"focus":` + focus + `,"basis":` + basis + `,
                     "walk":{"const":"walk"},"step":{"const":2},
                     "occurrence":{"enum":["save-1","save-3"]},
                     "links":{"type":"array","maxItems":2,"items":{
                       "type":"object","required":["id","focus","occurrence"],"additionalProperties":false,
                       "properties":{"id":{"enum":["obstruction","fixture"]},
                                     "focus":{"enum":["tools","philosophy","evidence"]},
                                     "occurrence":{"const":"save-1"}}}}}},
      {"type":"object","required":["result","basis","attempts","reviews","links"],
       "additionalProperties":false,"properties":{
         "result":{"const":"ok"},"basis":` + basis + `,
         "attempts":{"enum":[2,3]},"reviews":{"enum":[1,2]},
         "links":{"type":"array","minItems":3,"maxItems":5,"items":{"type":"string"}}}},
      {"type":"object","required":["result","reason"],"additionalProperties":false,
       "properties":{"result":{"const":"refused"},
                     "reason":{"enum":["invalid request","response limit",
                                      "history unavailable","revision unavailable","focus unavailable"]}}},
      {"type":"object","required":["result","case","revision","matches","more"],
       "additionalProperties":false,"properties":{
         "result":{"const":"ok"},"case":{"enum":` + string(names) + `},
         "revision":` + revision + `,"more":{"type":"boolean"},
         "matches":{"type":"array","maxItems":64,"items":{
           "type":"object","additionalProperties":false,
           "required":["role","path","first","last","byte","text"],
           "properties":{"role":{"enum":` + string(kinds) + `},
                         "path":{"type":"string"},"first":{"type":"integer","minimum":1},
                         "last":{"type":"integer","minimum":1},"byte":{"type":"integer","minimum":0},
                         "text":{"type":"string"}}}}}}]}`
	return in, out
}
