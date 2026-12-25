use cargohold::{Error, Req, Response, Result};

// Not ported yet: endpoints/endpoints/collections.ts:5
//
// () => {
//   return Response.json({ message: 'Hey Joey!' })
// }
pub fn get_say_hello_joe_bloggs_handler(_: Req) -> Result<Response> {
    Err(Error::not_implemented(
        "endpoints/endpoints/collections.ts:5",
    ))
}

// Not ported yet: endpoints/endpoints/collections.ts:12
//
// (req) => {
//   return Response.json({
//     message: `Hello ${req.routeParams.name as string} @ ${req.routeParams.group as string}`,
//   })
// }
pub fn get_say_hello_group_name_handler(_: Req) -> Result<Response> {
    Err(Error::not_implemented(
        "endpoints/endpoints/collections.ts:12",
    ))
}

// Not ported yet: endpoints/endpoints/collections.ts:21
//
// (req) => {
//   return Response.json({ message: `Hello ${req.routeParams.name as string}!` })
// }
pub fn get_say_hello_name_handler(_: Req) -> Result<Response> {
    Err(Error::not_implemented(
        "endpoints/endpoints/collections.ts:21",
    ))
}

// Not ported yet: endpoints/endpoints/collections.ts:28
//
// async (req) => {
//   let data
//
//   try {
//     data = await req.json()
//   } catch (error) {
//     data = {}
//   }
//
//   if (data) {
//     req.data = data
//   }
//
//   return Response.json({
//     name: req.data.name,
//     age: req.data.age,
//   })
// }
pub fn post_whoami_handler(_: Req) -> Result<Response> {
    Err(Error::not_implemented(
        "endpoints/endpoints/collections.ts:28",
    ))
}
