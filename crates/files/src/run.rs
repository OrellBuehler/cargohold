use std::{future::poll_fn, sync::Arc, task::Poll};

use cargohold_contracts::{
    BoxFuture, Document, Error, File, FileSource, Result, TransformFileArgs, TransformVariantArgs,
    TransformedFile, TransformedVariant, Value, document,
};

use crate::{
    plan::{HookOwner, Planner, Stage, check_covered, contract_error},
    source::source_of,
    state::{changed_keys, invalid, is_claim_required, is_same, number_problem, path_of, problem},
};

const CONCURRENT_VARIANTS: usize = 4;

pub struct VariantResult {
    pub file: Option<File>,
    pub name: String,
    pub size: Option<(u32, u32)>,
}

pub struct Transformed {
    pub main: Option<File>,
    pub owners: Vec<String>,
    pub variants: Vec<VariantResult>,
}

pub fn with_transforms(doc: &Document, transforms: &Value) -> Arc<Document> {
    let mut doc = doc.clone();
    doc.insert("_transforms".into(), transforms.clone());
    Arc::new(doc)
}

pub struct Runner<'a> {
    pub original: FileSource,
    pub planner: &'a Planner<'a>,
}

impl Runner<'_> {
    pub async fn run(
        &self,
        stages: &[Stage<'_>],
        owners: &[HookOwner<'_>],
        kept_variants: &[String],
        transforms: &mut Value,
    ) -> Result<Transformed> {
        let main = self.transform(stages, transforms, None).await?;
        let mut variants = Vec::new();
        if !owners.is_empty() {
            let source = match &main {
                Some(file) => source_of(file),
                None => self.original.clone(),
            };
            let doc = with_transforms(&self.planner.doc, transforms);
            for owner in owners {
                let names = owner.owner.variant_names.iter();
                let names = names.filter(|name| !kept_variants.contains(name));
                let tasks: Vec<BoxFuture<'_, _>> = names
                    .map(|name| Box::pin(self.variant(owner, name, &doc, &source)) as _)
                    .collect();
                variants.extend(concurrently(CONCURRENT_VARIANTS, tasks).await?);
            }
        }
        let Planner {
            collection, req, ..
        } = self.planner;
        check_covered(req, &collection.slug, stages, transforms)?;
        Ok(Transformed {
            main,
            owners: owners.iter().map(|one| one.owner.slug.clone()).collect(),
            variants,
        })
    }

    async fn transform(
        &self,
        stages: &[Stage<'_>],
        transforms: &mut Value,
        variant: Option<(&str, &File)>,
    ) -> Result<Option<File>> {
        let Planner {
            collection,
            doc: original_doc,
            req,
            ..
        } = self.planner;
        let mut source = match variant {
            Some((_, file)) => source_of(file),
            None => self.original.clone(),
        };
        let mut output = None;
        for (index, stage) in stages.iter().enumerate() {
            let Some(transform) = &stage.transformer.transform_file else {
                continue;
            };
            let slug = &stage.transformer.slug;
            let args = TransformFileArgs {
                req: (*req).clone(),
                collection_slug: collection.slug.clone(),
                doc: with_transforms(original_doc, transforms),
                options: stage.options.clone(),
                original_doc: original_doc.clone(),
                original_source: self.original.clone(),
                source: source.clone(),
                variant_name: variant.map(|(name, _)| name.into()),
            };
            let TransformedFile {
                file,
                is_complete,
                transforms: next,
            } = transform.call(args).await?;
            if let Some(next) = next.filter(|next| !is_same(Some(next), Some(transforms))) {
                if variant.is_some() {
                    return Err(Error::internal(format!(
                        "The \"{slug}\" transformer changed _transforms while it made a variant."
                    )));
                }
                self.check_change(stages, stage, &next, transforms)?;
                *transforms = next;
            }
            if let Some(file) = file {
                source = source_of(&file);
                output = Some(file);
            }
            if is_complete {
                if variant.is_none() {
                    self.check_skipped(slug, &stages[index + 1..], transforms)?;
                }
                break;
            }
        }
        Ok(output)
    }

    fn check_change(
        &self,
        stages: &[Stage<'_>],
        stage: &Stage<'_>,
        next: &Value,
        previous: &Value,
    ) -> Result<()> {
        let slug = &stage.transformer.slug;
        for key in changed_keys(next, previous) {
            let mut others = stages
                .iter()
                .filter(|other| other.transformer.slug != *slug);
            if let Some(other) = others.find(|other| other.claims.contains(&key)) {
                return Err(contract_error(format!(
                    "The \"{slug}\" transformer changed _transforms.{key}, which the \"{}\" transformer \
                     applies.",
                    other.transformer.slug
                )));
            }
        }
        let found = match number_problem(next) {
            Some(found) => Some(found),
            None => problem(self.planner.transformers(), next, None)?,
        };
        match found {
            Some((_, message)) => Err(contract_error(format!(
                "The \"{slug}\" transformer wrote an invalid _transforms value. {message}"
            ))),
            None => Ok(()),
        }
    }

    fn check_skipped(&self, slug: &str, skipped: &[Stage<'_>], transforms: &Value) -> Result<()> {
        let Planner {
            collection, req, ..
        } = self.planner;
        let has_value = |key: &str| transforms.get(key).is_some_and(|value| !value.is_null());
        let mut problems = Vec::new();
        for stage in skipped {
            let vars = document! {
                "completedTransformer": slug,
                "skippedTransformer": stage.transformer.slug,
            };
            let claims = stage.claims.iter();
            for key in claims.filter(|key| is_claim_required(key) && has_value(key)) {
                let message = req.t_with("upload:transformKeySkippedByCompleteStage", &vars);
                problems.push((path_of(Some(key)), message));
            }
        }
        if problems.is_empty() {
            return Ok(());
        }
        Err(invalid(req, &collection.slug, problems))
    }

    async fn variant(
        &self,
        owner: &HookOwner<'_>,
        name: &str,
        doc: &Arc<Document>,
        source: &FileSource,
    ) -> Result<VariantResult> {
        let Planner {
            collection, req, ..
        } = self.planner;
        let mut result = VariantResult {
            file: None,
            name: name.into(),
            size: None,
        };
        let Some(transform) = &owner.transformer.transform_variant else {
            return Ok(result);
        };
        let args = TransformVariantArgs {
            req: (*req).clone(),
            collection_slug: collection.slug.clone(),
            doc: doc.clone(),
            options: owner.options.clone(),
            original_source: self.original.clone(),
            source: source.clone(),
            variant_name: name.into(),
        };
        let Some(TransformedVariant {
            file,
            height,
            width,
        }) = transform.call(args).await?
        else {
            return Ok(result);
        };
        if file.mimetype.is_empty() {
            return Err(contract_error(format!(
                "The \"{}\" transformer's transformVariant returned an invalid result for the \"{name}\" \
                 variant. Return {{ status: 'skip' }}, or {{ status: 'complete', file }} with a File that \
                 has a type.",
                owner.transformer.slug
            )));
        }
        let planner = self.planner;
        let later = planner.variant_stages(&file.mimetype, owner.transformer, name);
        let later = later.await?;
        let mut transforms = doc.get("_transforms").cloned().unwrap_or_default();
        let changed = self.transform(&later, &mut transforms, Some((name, &file)));
        let changed = changed.await?;
        if changed.is_none() {
            result.size = width.zip(height);
        }
        result.file = Some(changed.unwrap_or(file));
        Ok(result)
    }
}

async fn concurrently<T>(limit: usize, tasks: Vec<BoxFuture<'_, Result<T>>>) -> Result<Vec<T>> {
    let mut results: Vec<Option<T>> = tasks.iter().map(|_| None).collect();
    let mut waiting = tasks.into_iter().enumerate();
    let mut running: Vec<_> = waiting.by_ref().take(limit).collect();
    poll_fn(|context| {
        let mut index = 0;
        while let Some((position, task)) = running.get_mut(index) {
            match task.as_mut().poll(context) {
                Poll::Pending => index += 1,
                Poll::Ready(Err(error)) => return Poll::Ready(Err(error)),
                Poll::Ready(Ok(result)) => {
                    results[*position] = Some(result);
                    match waiting.next() {
                        Some(next) => running[index] = next,
                        None => drop(running.swap_remove(index)),
                    }
                }
            }
        }
        match running.is_empty() {
            true => Poll::Ready(Ok(())),
            false => Poll::Pending,
        }
    })
    .await?;
    Ok(results.into_iter().flatten().collect())
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::*;

    #[tokio::test]
    async fn at_most_four_run_at_once() {
        let running = AtomicUsize::new(0);
        let most = AtomicUsize::new(0);
        let task = |number: usize| {
            let (running, most) = (&running, &most);
            Box::pin(async move {
                most.fetch_max(running.fetch_add(1, Ordering::SeqCst) + 1, Ordering::SeqCst);
                for _ in 0..10 - number {
                    tokio::task::yield_now().await;
                }
                running.fetch_sub(1, Ordering::SeqCst);
                Ok(number)
            }) as BoxFuture<'_, _>
        };
        let results = concurrently(4, (0..10).map(task).collect()).await.unwrap();
        assert_eq!(results, Vec::from_iter(0..10_usize));
        assert_eq!(most.load(Ordering::SeqCst), 4);
    }
}
