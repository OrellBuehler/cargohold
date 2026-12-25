use cargohold::{Cms, Result};

// Not ported yet: trailing-slash/seed/index.ts:5
//
// async (payload) => {
//   await payload.create({
//     collection: 'users',
//     data: {
//       email: devUser.email,
//       password: devUser.password,
//     },
//   })
//
//   await payload.create({
//     collection: 'posts',
//     data: {
//       content: 'This is the content of the first post.',
//       title: 'First Post',
//     },
//   })
// }
pub fn seed(_: Cms) -> Result<()> {
    Ok(())
}
