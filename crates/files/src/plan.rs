use std::sync::Arc;

use cargohold_contracts::{
    CanTransformArgs, Document, DocumentExt, Error, Req, Result, SanitizedCollection,
    TransformOperation, TransformPlan, TransformPurpose, UploadTransformer, Value, VariantOwner,
    document,
};

use crate::{
    mime::matches_type,
    state::{Problem, changed_keys, invalid, invalid_field, is_claim_required, path_of},
    stored::is_built_on_request,
    variants::{hook_owners, owners},
};

#[derive(Clone, Debug)]
pub struct Stage<'a> {
    pub claims: Vec<String>,
    pub options: Option<Value>,
    pub transformer: &'a UploadTransformer,
}

#[derive(Clone, Debug)]
pub struct HookOwner<'a> {
    pub options: Option<Value>,
    pub owner: &'a VariantOwner,
    pub transformer: &'a UploadTransformer,
}

#[derive(Clone, Debug)]
pub struct Plan<'a> {
    pub mime_type: String,
    pub owners: Vec<HookOwner<'a>>,
    pub stages: Vec<Stage<'a>>,
}

impl Plan<'_> {
    pub fn claims(&self, key: &str) -> bool {
        claimers(&self.stages, key).next().is_some()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    ApplyAtRequest,
    CopyForRequest,
    Keep,
    Rebuild,
}

pub struct Earlier<'a> {
    pub is_applied_at_request: bool,
    pub kept_variants: Vec<String>,
    pub plan: Plan<'a>,
}

impl<'a> Earlier<'a> {
    pub fn work(&self) -> (&[Stage<'a>], &[HookOwner<'a>]) {
        match self.is_applied_at_request {
            true => (&[], &[]),
            false => (&self.plan.stages, &self.plan.owners),
        }
    }
}

pub struct Rebuild<'a> {
    pub can_apply_at_request: bool,
    pub can_keep_variants: bool,
    pub has_crop_edit: bool,
    pub has_edit: bool,
    pub has_focal_point_edit: bool,
    pub is_copy: bool,
    pub mime_type: &'a str,
    pub previous: Option<&'a Value>,
    pub transforms: &'a Value,
    pub variants: Option<&'a Document>,
}

struct VariantInputs {
    can_be_kept: bool,
    keys: Vec<String>,
    name: String,
}

pub fn contract_error(message: impl Into<String>) -> Error {
    Error::configuration("TransformerContractError", message)
}

fn claimers<'a>(stages: &'a [Stage<'_>], key: &str) -> impl Iterator<Item = &'a str> {
    let is_claimed = move |stage: &&Stage<'_>| stage.claims.iter().any(|claim| claim == key);
    let stages = stages.iter().filter(is_claimed);
    stages.map(|stage| stage.transformer.slug.as_str())
}

pub fn uncovered(stages: &[Stage<'_>], transforms: &Value) -> Vec<Problem> {
    let mut problems = Vec::new();
    for key in transforms.as_object().into_iter().flat_map(Document::keys) {
        let claimers: Vec<_> = claimers(stages, key).collect();
        let message = match claimers.as_slice() {
            [] if is_claim_required(key) => "No configured transformer applies this key.".into(),
            [] | [_] => continue,
            claimers => {
                let names: Vec<_> = claimers.iter().map(|name| format!("\"{name}\"")).collect();
                let names = names.join(", ");
                format!("More than one transformer applies this key: {names}.")
            }
        };
        problems.push((path_of(Some(key)), message));
    }
    problems
}

fn crop_problem(transforms: &Value) -> Option<String> {
    let sides = transforms.get("crop")?.as_object()?.iter();
    let wrong: Vec<_> = sides
        .filter(|(_, side)| side.is_null())
        .map(|(side, _)| format!("crop.{side}: Invalid input: expected number, received NaN"))
        .collect();
    (!wrong.is_empty()).then(|| wrong.join(", "))
}

pub fn check_covered(
    req: &Req,
    collection: &str,
    stages: &[Stage<'_>],
    transforms: &Value,
) -> Result<()> {
    let problems = uncovered(stages, transforms);
    if !problems.is_empty() {
        return Err(invalid(req, collection, problems));
    }
    match crop_problem(transforms) {
        Some(message) => Err(invalid_field(req, collection, message)),
        None => Ok(()),
    }
}

pub async fn is_built_at_request(args: &CanTransformArgs) -> Result<bool> {
    let CanTransformArgs { req, mime_type, .. } = args;
    let Some(collection) = req.cms.config.collection(&args.collection_slug) else {
        return Ok(false);
    };
    let planner = Planner {
        collection,
        doc: args.doc.clone(),
        document_id: args.document_id.clone(),
        req,
    };
    let transforms = args.doc.get("_transforms").cloned().unwrap_or_default();
    let found = collection.upload.get();
    let found = found.map(|upload| owners(upload, mime_type));
    for owner in found.into_iter().flatten() {
        if !planner.builds_at_request(owner) {
            continue;
        }
        let required = Some(owner.slug.as_str());
        let can_build = planner.can_build_at_request(mime_type, &transforms, required);
        if can_build.await? {
            return Ok(true);
        }
    }
    Ok(false)
}

async fn ask(transformer: &UploadTransformer, args: &CanTransformArgs) -> Result<TransformPlan> {
    match &transformer.can_transform {
        Some(can_transform) => can_transform.call(args.clone()).await,
        None => Ok(true.into()),
    }
}

fn candidates<'a>(
    transformers: &'a [UploadTransformer],
    operation: TransformOperation,
    mime_type: &str,
) -> impl Iterator<Item = &'a UploadTransformer> {
    transformers.iter().filter(move |transformer| {
        let has_stage = match operation {
            TransformOperation::Request => transformer.handle_request.is_some(),
            TransformOperation::Upload => transformer.transform_file.is_some(),
        };
        let mut patterns = transformer.mime_types.iter();
        has_stage && patterns.any(|pattern| matches_type(mime_type, pattern))
    })
}

#[derive(Clone)]
pub struct Planner<'a> {
    pub collection: &'a SanitizedCollection,
    pub doc: Arc<Document>,
    pub document_id: Option<Value>,
    pub req: &'a Req,
}

impl<'a> Planner<'a> {
    pub fn transformers(&self) -> &'a [UploadTransformer] {
        &self.req.cms.config.upload.transformers
    }

    pub fn has_request_stages(&self, mime_type: &str) -> bool {
        let operation = TransformOperation::Request;
        candidates(self.transformers(), operation, mime_type)
            .next()
            .is_some()
    }

    fn args(&self, mime_type: &str, operation: TransformOperation) -> CanTransformArgs {
        CanTransformArgs {
            req: self.req.clone(),
            collection_slug: self.collection.slug.clone(),
            doc: self.doc.clone(),
            document_id: None,
            mime_type: mime_type.into(),
            operation,
            original_doc: self.doc.clone(),
            purpose: None,
            variant_name: None,
        }
    }

    async fn stages(&self, args: &CanTransformArgs, except: &str) -> Result<Vec<Stage<'a>>> {
        let mut stages = Vec::new();
        for transformer in candidates(self.transformers(), args.operation, &args.mime_type) {
            if transformer.slug == except {
                continue;
            }
            let plan = ask(transformer, args).await?;
            if !plan.can_transform {
                continue;
            }
            if plan.handled_transform_keys.iter().any(String::is_empty) {
                return Err(contract_error(format!(
                    "The \"{}\" transformer returned an invalid `handledTransformKeys`: expected an array \
                     of non-empty strings.",
                    transformer.slug
                )));
            }
            stages.push(Stage {
                claims: plan.handled_transform_keys,
                options: plan.options,
                transformer,
            });
        }
        Ok(stages)
    }

    pub async fn upload(&self, mime_type: &str) -> Result<Plan<'a>> {
        let args = self.args(mime_type, TransformOperation::Upload);
        let stages = self.stages(&args, "").await?;
        let transformers = self.transformers();
        let mut planned = Vec::new();
        let upload = self.collection.upload.get();
        let found = upload.map(|upload| hook_owners(upload, mime_type, transformers));
        for (owner, transformer) in found.into_iter().flatten() {
            let is_own = |other: &UploadTransformer| other.slug == transformer.slug;
            let stage = stages.iter().find(|stage| is_own(stage.transformer));
            let options = match stage {
                Some(stage) => stage.options.clone(),
                None => {
                    let mut candidates = candidates(transformers, args.operation, mime_type);
                    if candidates.any(is_own) {
                        continue;
                    }
                    let plan = ask(transformer, &args).await?;
                    if !plan.can_transform {
                        continue;
                    }
                    plan.options
                }
            };
            planned.push(HookOwner {
                options,
                owner,
                transformer,
            });
        }
        Ok(Plan {
            mime_type: mime_type.into(),
            owners: planned,
            stages,
        })
    }

    pub async fn variant_stages(
        &self,
        mime_type: &str,
        owner: &UploadTransformer,
        variant: &str,
    ) -> Result<Vec<Stage<'a>>> {
        let args = CanTransformArgs {
            variant_name: Some(variant.into()),
            ..self.args(mime_type, TransformOperation::Upload)
        };
        self.stages(&args, &owner.slug).await
    }

    pub async fn request_stages(
        &self,
        mime_type: &str,
        purpose: TransformPurpose,
    ) -> Result<Vec<Stage<'a>>> {
        let args = CanTransformArgs {
            document_id: self.document_id.clone(),
            purpose: Some(purpose),
            ..self.args(mime_type, TransformOperation::Request)
        };
        self.stages(&args, "").await
    }

    pub async fn can_build_at_request(
        &self,
        mime_type: &str,
        transforms: &Value,
        required: Option<&str>,
    ) -> Result<bool> {
        let purpose = TransformPurpose::PersistedDefault;
        let stages = self.request_stages(mime_type, purpose).await?;
        Ok(can_build(&stages, transforms, required))
    }

    pub async fn is_applied_at_request(
        &self,
        plan: &Plan<'_>,
        transforms: &Value,
        can_apply_at_request: bool,
    ) -> Result<bool> {
        let problems = uncovered(&plan.stages, transforms);
        if problems.is_empty() {
            return Ok(false);
        }
        let is_claimed = |path: &str| plan.claims(path.trim_start_matches("_transforms."));
        let upload = self.collection.upload.get();
        let owners = upload.map(|upload| owners(upload, &plan.mime_type));
        let owners: Vec<_> = owners.into_iter().flatten().collect();
        let mut can_build =
            can_apply_at_request && !problems.iter().any(|(path, _)| is_claimed(path));
        let mut required: Vec<_> = owners.iter().map(|owner| Some(&*owner.slug)).collect();
        if required.is_empty() {
            required.push(None);
        }
        for required in required {
            can_build = can_build
                && self
                    .can_build_at_request(&plan.mime_type, transforms, required)
                    .await?;
        }
        if can_build {
            return Ok(true);
        }
        let reason = self.request_owner_message(&owners, &plan.mime_type, can_apply_at_request);
        let problems = problems.into_iter().map(|(path, message)| {
            let reason = reason.clone().filter(|_| !is_claimed(&path));
            (path, reason.unwrap_or(message))
        });
        Err(invalid(self.req, &self.collection.slug, problems))
    }

    fn builds_at_request(&self, owner: &VariantOwner) -> bool {
        let mut transformers = self.transformers().iter();
        let own = transformers.find(|transformer| transformer.slug == owner.slug);
        own.is_none_or(|own| own.transform_variant.is_none())
    }

    fn request_owner_message(
        &self,
        owners: &[&VariantOwner],
        mime_type: &str,
        can_apply_at_request: bool,
    ) -> Option<String> {
        let owners = owners.iter().filter(|owner| self.builds_at_request(owner));
        let owners: Vec<_> = owners.collect();
        let names: Vec<_> = owners
            .iter()
            .map(|one| format!("\"{}\"", one.slug))
            .collect();
        let list = match names.as_slice() {
            [] => return None,
            [one] => one.clone(),
            [one, two] => format!("{one} and {two}"),
            [rest @ .., last] => format!("{}, and {last}", rest.join(", ")),
        };
        let vars = document! {
            "collection": self.collection.slug,
            "count": names.len(),
            "mimeType": mime_type,
            "owners": list,
        };
        let key = match can_apply_at_request {
            true => "upload:transformKeyNotAppliedAtRequest",
            false => "upload:transformKeyNeedsStoredOriginal",
        };
        Some(self.req.t_with(key, &vars))
    }

    pub async fn rebuild(&self, args: Rebuild<'_>) -> Result<(Outcome, Option<Earlier<'a>>)> {
        let mut changed = match args.previous {
            Some(previous) => changed_keys(args.transforms, previous),
            None => Vec::new(),
        };
        for (key, is_changed) in [
            ("crop", args.has_crop_edit),
            ("focalPoint", args.has_focal_point_edit),
        ] {
            if is_changed && !changed.iter().any(|changed| changed == key) {
                changed.push(key.into());
            }
        }
        let has_other_change = changed.iter().any(|key| key != "focalPoint");
        if !args.is_copy && !has_other_change && !args.has_edit {
            return Ok((Outcome::Keep, None));
        }
        if args.mime_type.is_empty() {
            return Ok((Outcome::Rebuild, None));
        }
        let plan = self.upload(args.mime_type).await?;
        let mut inputs = None;
        let is_required =
            args.is_copy || args.has_crop_edit || changed.iter().any(|key| is_claim_required(key));
        if !is_required {
            let is_used = |key: &String| !is_claim_required(key) && changed.contains(key);
            let stages = plan.stages.iter().flat_map(|stage| &stage.claims);
            let hooks = plan
                .owners
                .iter()
                .map(|one| &one.owner.variant_transform_keys);
            let is_directly_used = stages
                .chain(hooks.flat_map(|keys| keys.values().flatten()))
                .any(is_used);
            let is_rebuilt = is_directly_used
                || !changed.is_empty() && {
                    let inputs = inputs.insert(self.variant_inputs(&plan, args.variants).await?);
                    inputs.iter().flat_map(|input| &input.keys).any(is_used)
                };
            if !is_rebuilt {
                let earlier = Earlier {
                    is_applied_at_request: false,
                    kept_variants: Vec::new(),
                    plan,
                };
                return Ok((Outcome::Keep, Some(earlier)));
            }
        }
        let is_applied_at_request = self
            .is_applied_at_request(&plan, args.transforms, args.can_apply_at_request)
            .await?;
        let mut kept_variants = Vec::new();
        if !is_applied_at_request && args.can_keep_variants && !args.is_copy {
            let inputs = match inputs {
                Some(inputs) => inputs,
                None => self.variant_inputs(&plan, args.variants).await?,
            };
            let is_kept = |input: &VariantInputs| {
                input.can_be_kept && !input.keys.iter().any(|key| changed.contains(key))
            };
            let inputs = inputs.into_iter().filter(is_kept);
            kept_variants.extend(inputs.map(|input| input.name));
        }
        let outcome = match (is_applied_at_request, args.is_copy) {
            (false, _) => Outcome::Rebuild,
            (true, true) => Outcome::CopyForRequest,
            (true, false) => Outcome::ApplyAtRequest,
        };
        let earlier = Earlier {
            is_applied_at_request,
            kept_variants,
            plan,
        };
        Ok((outcome, Some(earlier)))
    }

    async fn variant_inputs(
        &self,
        plan: &Plan<'_>,
        stored: Option<&Document>,
    ) -> Result<Vec<VariantInputs>> {
        let mut inputs = Vec::new();
        for HookOwner {
            owner, transformer, ..
        } in &plan.owners
        {
            for name in &owner.variant_names {
                let entry = stored.and_then(|stored| stored.get(name)?.as_object());
                let entry = entry.filter(|entry| entry.text("filename").is_some());
                let Some((entry, mime_type)) =
                    entry.and_then(|entry| Some((entry, entry.text("mimeType")?)))
                else {
                    continue;
                };
                if is_built_on_request(entry) {
                    continue;
                }
                let own = owner.variant_transform_keys.get(name);
                let later = self.variant_stages(mime_type, transformer, name).await?;
                let later = later.into_iter().flat_map(|stage| stage.claims);
                inputs.push(VariantInputs {
                    can_be_kept: own.is_some(),
                    keys: own.into_iter().flatten().cloned().chain(later).collect(),
                    name: name.clone(),
                });
            }
        }
        Ok(inputs)
    }
}

pub fn can_build(stages: &[Stage<'_>], transforms: &Value, required: Option<&str>) -> bool {
    let has_stage = |slug: &str| stages.iter().any(|stage| stage.transformer.slug == slug);
    !stages.is_empty() && required.is_none_or(has_stage) && uncovered(stages, transforms).is_empty()
}
