use cargohold::{Block, BlockRef, Config, Error, Field, FieldKind, Result};

pub fn plugin(mut config: Config) -> Result<Config> {
    let fields = config
        .collections
        .iter_mut()
        .flat_map(|collection| &mut collection.fields)
        .chain(
            config
                .globals
                .iter_mut()
                .flat_map(|global| &mut global.fields),
        );
    for field in fields.filter(|field| !is_left_out_by_payload(field)) {
        share_blocks(field, &mut config.blocks)?;
    }
    Ok(config)
}

fn is_left_out_by_payload(field: &Field) -> bool {
    match field.kind {
        FieldKind::Tabs(_) => true,
        FieldKind::Group(_) => field.localized,
        _ => false,
    }
}

fn share_blocks(field: &mut Field, shared: &mut Vec<Block>) -> Result<()> {
    for field in field.fields_mut().into_iter().flatten().rev() {
        share_blocks(field, shared)?;
    }
    let FieldKind::Blocks(kind) = &mut field.kind else {
        return Ok(());
    };
    for block in kind.blocks.iter_mut().rev() {
        match block {
            BlockRef::Block(block) => {
                for field in block.fields.iter_mut().rev() {
                    share_blocks(field, shared)?;
                }
            }
            BlockRef::Slug(slug) => {
                let Some(index) = shared.iter().position(|block| block.slug == *slug) else {
                    continue;
                };
                let mut fields = std::mem::take(&mut shared[index].fields);
                for field in fields.iter_mut().rev() {
                    share_blocks(field, shared)?;
                }
                shared[index].fields = fields;
            }
        }
    }
    for block in &mut kind.blocks {
        let slug = match block {
            BlockRef::Block(block) => block.slug.clone(),
            BlockRef::Slug(_) => continue,
        };
        if let BlockRef::Block(block) = std::mem::replace(block, BlockRef::Slug(slug)) {
            share_block(*block, shared)?;
        }
    }
    Ok(())
}

fn share_block(block: Block, shared: &mut Vec<Block>) -> Result<()> {
    let Some(existing) = shared.iter().find(|existing| existing.slug == block.slug) else {
        shared.push(block);
        return Ok(());
    };
    if serde_json::to_value(existing)? == serde_json::to_value(&block)? {
        Ok(())
    } else {
        Err(Error::internal(
            "Block with the same slug but different fields found",
        ))
    }
}
