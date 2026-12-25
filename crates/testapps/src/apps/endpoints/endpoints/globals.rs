use cargohold::{Error, Req, Response, Result};

// Not ported yet: endpoints/endpoints/globals.ts:7
//
// (req) => {
//   return Response.json(req.body)
// }
pub fn post_global_handler(_: Req) -> Result<Response> {
    Err(Error::not_implemented("endpoints/endpoints/globals.ts:7"))
}
