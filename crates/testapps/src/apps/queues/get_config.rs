use cargohold::{AfterChangeArgs, Collection, Document, Error, Result};

// Not ported yet: queues/getConfig.ts:88
//
// async ({ context, doc, req }) => {
//   await req.payload.jobs.queue({
//     input: {
//       message: 'hello',
//       post: doc.id,
//     },
//     req,
//     workflow: context.useJSONWorkflow ? 'updatePostJSONWorkflow' : 'updatePost',
//     overrideAccess: true,
//   })
// }
pub fn posts_after_change(_: AfterChangeArgs) -> Result<Option<Document>> {
    Err(Error::not_implemented("queues/getConfig.ts:88"))
}

// Not ported yet: queues/getConfig.ts:130
//
// ({ defaultJobsCollection }) => {
//   return {
//     ...defaultJobsCollection,
//     admin: {
//       ...(defaultJobsCollection?.admin || {}),
//       hidden: false,
//     },
//   }
// }
pub fn jobs_collection_overrides(args: Collection) -> Collection {
    args
}
