use cargohold::{Error, Req, Response, Result};

// Not ported yet: endpoints/endpoints/root.ts:7
//
// (req) => Response.json({ email: req.user?.email ?? null })
pub fn get_user_handler(_: Req) -> Result<Response> {
    Err(Error::not_implemented("endpoints/endpoints/root.ts:7"))
}

// Not ported yet: endpoints/endpoints/root.ts:13
//
// (req) => Response.json({ email: req.user?.email ?? null })
pub fn get_user_without_auth_handler(_: Req) -> Result<Response> {
    Err(Error::not_implemented("endpoints/endpoints/root.ts:13"))
}

// Not ported yet: endpoints/endpoints/root.ts:18
//
// (req) => {
//   return Response.json(req.body)
// }
pub fn post_path_handler(_: Req) -> Result<Response> {
    Err(Error::not_implemented("endpoints/endpoints/root.ts:18"))
}

// Not ported yet: endpoints/endpoints/root.ts:25
//
// () => {
//   return Response.json({ message: 'Hello, world!' })
// }
pub fn get_path_handler(_: Req) -> Result<Response> {
    Err(Error::not_implemented("endpoints/endpoints/root.ts:25"))
}

// Not ported yet: endpoints/endpoints/root.ts:32
//
// (req) => {
//   return Response.json({ message: req.t('general:updatedSuccessfully') })
// }
pub fn get_path_i18n_handler(_: Req) -> Result<Response> {
    Err(Error::not_implemented("endpoints/endpoints/root.ts:32"))
}

// Not ported yet: endpoints/endpoints/root.ts:39
//
// () => {
//   return Response.json({ message: 'Hello, world!' })
// }
pub fn get_root_handler(_: Req) -> Result<Response> {
    Err(Error::not_implemented("endpoints/endpoints/root.ts:39"))
}

// Not ported yet: endpoints/endpoints/root.ts:46
//
// (req) => {
//   return Response.json(req.body)
// }
pub fn post_root_handler(_: Req) -> Result<Response> {
    Err(Error::not_implemented("endpoints/endpoints/root.ts:46"))
}

// Not ported yet: endpoints/endpoints/root.ts:53
//
// () => {
//   return Response.json(
//     { message: 'Custom OPTIONS handler' },
//     {
//       headers: {
//         'Access-Control-Allow-Origin': 'https://custom-domain.com',
//         'Access-Control-Allow-Methods': 'POST, GET, OPTIONS',
//         'Access-Control-Allow-Headers': 'X-Custom-Header',
//       },
//       status: 200,
//     },
//   )
// }
pub fn options_custom_cors_handler(_: Req) -> Result<Response> {
    Err(Error::not_implemented("endpoints/endpoints/root.ts:53"))
}
