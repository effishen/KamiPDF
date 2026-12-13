// Rebuild page references when a source catalog will be discarded.
use crate::{pdf, tools};
use anyhow::{Context, Result, ensure};
use lopdf::{Document, Object, ObjectId, decode_text_string, dictionary, text_string};
use std::collections::{HashMap, HashSet};

fn items(doc: &Document, page: ObjectId) -> Vec<Object> {
    doc.get_dictionary(page)
        .and_then(|o| o.get_deref(b"Annots", doc))
        .and_then(Object::as_array)
        .cloned()
        .unwrap_or_default()
}

pub struct Bookmark {
    old: ObjectId,
    parent: Option<ObjectId>,
    page: ObjectId,
    title: String,
}
pub fn bookmarks(doc: &Document, pages: &[ObjectId]) -> Vec<Bookmark> {
    tools::bookmarks(doc)
        .into_iter()
        .filter_map(|(old, s, n)| {
            let title = s.trim();
            if title.is_empty() {
                return None;
            }
            let parent = doc
                .get_dictionary(old)
                .ok()?
                .get(b"Parent")
                .and_then(Object::as_reference)
                .ok();
            Some(Bookmark {
                old,
                parent,
                page: *pages.get(n?)?,
                title: title.into(),
            })
        })
        .collect()
}

fn append_mark(
    doc: &mut Document,
    parent: ObjectId,
    page: ObjectId,
    title: &str,
) -> Result<ObjectId> {
    ensure!(!title.trim().is_empty(), "Enter a bookmark name.");
    let mut obj = dictionary! {"Title"=>text_string(title.trim()),"Parent"=>parent,"Dest"=>vec![page.into(),"Fit".into()]};
    let prev = doc
        .get_dictionary(parent)?
        .get(b"Last")
        .and_then(Object::as_reference)
        .ok();
    if let Some(p) = prev {
        obj.set("Prev", p);
    }
    let id = doc.add_object(obj);
    if let Some(p) = prev {
        doc.get_dictionary_mut(p)?.set("Next", id)
    } else {
        doc.get_dictionary_mut(parent)?.set("First", id)
    }
    doc.get_dictionary_mut(parent)?.set("Last", id);
    let mut node = parent;
    for _ in 0..256 {
        let a = doc.get_dictionary_mut(node)?;
        let n = a.get(b"Count").and_then(Object::as_i64).unwrap_or(0);
        if n < 0 {
            a.set("Count", n.saturating_sub(1));
            return Ok(id);
        }
        a.set("Count", n.saturating_add(1));
        let Ok(p) = a.get(b"Parent").and_then(Object::as_reference) else {
            return Ok(id);
        };
        node = p;
    }
    anyhow::bail!("Too many bookmark levels.")
}
pub fn restore(doc: &mut Document, marks: Vec<Bookmark>) -> Result<()> {
    if marks.is_empty() {
        return Ok(());
    }
    let root = if doc.catalog()?.has(b"Outlines") {
        doc.catalog()?.get(b"Outlines")?.as_reference()?
    } else {
        let r = doc.add_object(dictionary! {"Type"=>"Outlines"});
        doc.catalog_mut()?.set("Outlines", r);
        r
    };
    let mut ids = HashMap::new();
    for m in marks {
        let parent = m.parent.and_then(|k| ids.get(&k).copied()).unwrap_or(root);
        ids.insert(m.old, append_mark(doc, parent, m.page, &m.title)?);
    }
    Ok(())
}
pub fn revise(
    doc: &mut Document,
    id: ObjectId,
    page: ObjectId,
    cmd: &str,
    title: &str,
) -> Result<()> {
    let item = doc.get_dictionary(id)?;
    match cmd {
        "Add child" => {
            append_mark(doc, id, page, title)?;
        }
        "Rename" => {
            ensure!(!title.trim().is_empty(), "Enter a bookmark name.");
            doc.get_dictionary_mut(id)?
                .set("Title", text_string(title.trim()));
        }
        "Set to current page" => {
            let obj = doc.get_dictionary_mut(id)?;
            obj.remove(b"A");
            obj.set("Dest", vec![page.into(), "Fit".into()]);
        }
        "Move up" | "Move down" => {
            let parent = item.get(b"Parent")?.as_reference()?;
            let (left, right) = if cmd == "Move up" {
                (
                    item.get(b"Prev")
                        .and_then(Object::as_reference)
                        .context("Already first.")?,
                    id,
                )
            } else {
                (
                    id,
                    item.get(b"Next")
                        .and_then(Object::as_reference)
                        .context("Already last.")?,
                )
            };
            let before = doc
                .get_dictionary(left)?
                .get(b"Prev")
                .and_then(Object::as_reference)
                .ok();
            let after = doc
                .get_dictionary(right)?
                .get(b"Next")
                .and_then(Object::as_reference)
                .ok();
            ensure!(
                left != right
                    && doc.get_dictionary(left)?.get(b"Parent")?.as_reference()? == parent
                    && doc.get_dictionary(right)?.get(b"Parent")?.as_reference()? == parent,
                "Invalid bookmark order."
            );
            doc.get_dictionary_mut(left)?.set("Prev", right);
            doc.get_dictionary_mut(right)?.set("Next", left);
            if let Some(p) = before {
                doc.get_dictionary_mut(p)?.set("Next", right);
                doc.get_dictionary_mut(right)?.set("Prev", p)
            } else {
                doc.get_dictionary_mut(parent)?.set("First", right);
                doc.get_dictionary_mut(right)?.remove(b"Prev");
            }
            if let Some(p) = after {
                doc.get_dictionary_mut(p)?.set("Prev", left);
                doc.get_dictionary_mut(left)?.set("Next", p)
            } else {
                doc.get_dictionary_mut(parent)?.set("Last", left);
                doc.get_dictionary_mut(left)?.remove(b"Next");
            }
        }
        "Remove" => tools::bookmark(doc, page, "", Some(id))?,
        _ => anyhow::bail!("Unknown bookmark action."),
    }
    Ok(())
}

// Store page labels by page reference while the order changes.
pub type Labels = HashMap<ObjectId, lopdf::Dictionary>;
pub fn labels(doc: &Document, ids: &[ObjectId]) -> Result<Labels> {
    let mut result = Labels::new();
    let Ok(root) = doc.catalog()?.get(b"PageLabels") else {
        return Ok(result);
    };
    let mut pending = vec![root];
    let mut seen = HashSet::new();
    let mut ranges = std::collections::BTreeMap::new();
    while let Some(entry) = pending.pop() {
        let (id, obj) = doc.dereference(entry)?;
        if let Some(id) = id {
            if !seen.insert(id) {
                continue;
            }
        }
        let node = obj.as_dict()?;
        if let Ok(v) = node.get_deref(b"Kids", doc) {
            pending.extend(v.as_array()?)
        }
        if let Ok(v) = node.get_deref(b"Nums", doc) {
            for pair in v.as_array()?.chunks_exact(2) {
                if let Ok(start) = usize::try_from(pair[0].as_i64()?) {
                    ranges.insert(start, doc.dereference(&pair[1])?.1.as_dict()?);
                }
            }
        }
    }
    for (i, &id) in ids.iter().enumerate() {
        if let Some((&start, dict)) = ranges.range(..=i).next_back() {
            let mut spec = lopdf::Dictionary::new();
            if let Ok(prefix) = dict.get_deref(b"P", doc) {
                spec.set("P", prefix.clone())
            }
            if let Ok(style) = dict.get_deref(b"S", doc) {
                spec.set("S", style.clone());
                let n = dict
                    .get_deref(b"St", doc)
                    .and_then(Object::as_i64)
                    .unwrap_or(1);
                spec.set("St", n.max(1).saturating_add((i - start) as i64));
            }
            result.insert(id, spec);
        }
    }
    Ok(result)
}
pub fn apply_labels(doc: &mut Document, ids: &[ObjectId], mut labels: Labels) -> Result<()> {
    if labels.is_empty() {
        return Ok(());
    }
    let mut nums = vec![];
    for (i, id) in ids.iter().enumerate() {
        let spec = labels
            .remove(id)
            .unwrap_or_else(|| dictionary! {"S"=>"D","St"=>i as i64+1});
        nums.push(Object::Integer(i as i64));
        nums.push(Object::Dictionary(spec));
    }
    doc.catalog_mut()?
        .set("PageLabels", dictionary! {"Nums"=>nums});
    Ok(())
}
fn resolve(doc: &Document, a: &lopdf::Dictionary) -> Option<ObjectId> {
    let dest = a.get_deref(b"Dest", doc).ok().or_else(|| {
        let action = a.get_deref(b"A", doc).ok()?.as_dict().ok()?;
        if action.get(b"S").ok()?.as_name().ok()? != b"GoTo" {
            return None;
        }
        action.get_deref(b"D", doc).ok()
    })?;
    tools::destination(doc, dest)
}
pub fn links(doc: &mut Document, pages: &[ObjectId]) -> Result<()> {
    let keep: HashSet<_> = pages.iter().copied().collect();
    for &page in pages {
        let mut list = vec![];
        let old = items(doc, page);
        if old.is_empty() {
            continue;
        }
        for item in old {
            if let Ok(a) = doc.dereference(&item).and_then(|o| o.1.as_dict()) {
                if a.get(b"Subtype").and_then(Object::as_name).ok() == Some(b"Link") {
                    if let Some(p) = resolve(doc, a) {
                        if !keep.contains(&p) {
                            continue;
                        }
                        let mut obj = a.clone();
                        obj.remove(b"A");
                        obj.set("Dest", vec![p.into(), "Fit".into()]);
                        obj.set("P", page);
                        list.push(doc.add_object(obj).into());
                        continue;
                    }
                }
            }
            list.push(item);
        }
        doc.get_dictionary_mut(page)?.set("Annots", list);
    }
    Ok(())
}
pub fn duplicate(doc: &mut Document, source: ObjectId) -> Result<ObjectId> {
    let page = doc.add_object(doc.get_dictionary(source)?.clone());
    let mut copies = vec![];
    let mut refs = HashMap::new();
    for item in items(doc, source) {
        let (old, a) = doc.dereference(&item)?;
        let mut obj = a.as_dict()?.clone();
        if obj.get(b"Subtype").and_then(Object::as_name).ok() == Some(b"Widget") {
            ensure!(
                !obj.has(b"Parent")
                    && obj.get(b"FT").and_then(Object::as_name).ok() != Some(b"Sig"),
                "This page has linked fields or a signature. Flatten a copy first."
            );
        }
        obj.set("P", page);
        let new = doc.add_object(obj);
        if let Some(old) = old {
            refs.insert(old, new);
        }
        copies.push(new);
    }
    for &id in &copies {
        let obj = doc.get_dictionary_mut(id)?;
        for k in ["IRT", "Popup", "Parent"] {
            if let Ok(target) = obj.get(k.as_bytes()).and_then(Object::as_reference) {
                if let Some(&new) = refs.get(&target) {
                    obj.set(k, new);
                }
            }
        }
    }
    doc.get_dictionary_mut(page)?.set(
        "Annots",
        copies
            .into_iter()
            .map(Object::Reference)
            .collect::<Vec<_>>(),
    );
    Ok(page)
}
pub fn fields(doc: &mut Document, pages: &[ObjectId]) -> Result<()> {
    let mut form = doc
        .catalog()?
        .get_deref(b"AcroForm", doc)
        .and_then(Object::as_dict)
        .cloned()
        .unwrap_or_default();
    if form.has(b"XFA") {
        return Ok(());
    }
    let mut roots = vec![];
    let mut live = HashSet::new();
    let mut parents = HashSet::new();
    for &page in pages {
        for obj in items(doc, page) {
            let Ok(mut id) = obj.as_reference() else {
                continue;
            };
            if doc
                .get_dictionary(id)?
                .get(b"Subtype")
                .and_then(Object::as_name)
                .ok()
                != Some(b"Widget")
            {
                continue;
            }
            for _ in 0..64 {
                if !live.insert(id) {
                    break;
                }
                match doc
                    .get_dictionary(id)?
                    .get(b"Parent")
                    .and_then(Object::as_reference)
                {
                    Ok(parent) => {
                        id = parent;
                        parents.insert(id);
                    }
                    Err(_) => {
                        roots.push(id);
                        break;
                    }
                }
            }
        }
    }
    for id in parents {
        let mut kids = doc
            .get_dictionary(id)?
            .get_deref(b"Kids", doc)?
            .as_array()?
            .clone();
        kids.retain(|v| v.as_reference().is_ok_and(|o| live.contains(&o)));
        doc.get_dictionary_mut(id)?.set("Kids", kids);
    }
    let mut names = HashSet::new();
    for &id in &roots {
        let obj = doc.get_dictionary_mut(id)?;
        let base = obj
            .get(b"T")
            .and_then(decode_text_string)
            .unwrap_or_else(|_| "Field".to_owned());
        if !names.insert(base.clone()) {
            let mut name = format!("{base} ({})", id.0);
            while !names.insert(name.clone()) {
                name.push('_');
            }
            obj.set("T", text_string(&name));
        }
    }
    if roots.is_empty() {
        doc.catalog_mut()?.remove(b"AcroForm");
    } else {
        form.set(
            "Fields",
            roots.into_iter().map(Object::Reference).collect::<Vec<_>>(),
        );
        form.remove(b"CO");
        if !form.has(b"DR") {
            let font = doc.add_object(
                dictionary! {"Type"=>"Font","Subtype"=>"Type1","BaseFont"=>"Helvetica"},
            );
            form.set("DR", dictionary! {"Font"=>dictionary!{"Helv"=>font}});
            form.set("DA", Object::string_literal("/Helv 10 Tf 0 g"));
        }
        doc.catalog_mut()?.set("AcroForm", form);
    }
    Ok(())
}
pub fn retain(doc: &mut Document, keep: &[ObjectId], extracting: bool) -> Result<()> {
    ensure!(!keep.is_empty(), "Keep at least one page.");
    let old = doc.page_iter().collect::<Vec<_>>();
    let selected = keep.iter().copied().collect::<HashSet<_>>();
    let labels = labels(doc, &old)?;
    let marks = bookmarks(doc, &old)
        .into_iter()
        .filter(|m| selected.contains(&m.page))
        .collect::<Vec<_>>();
    links(doc, keep)?;
    for key in [
        "Outlines",
        "OpenAction",
        "PageLabels",
        "StructTreeRoot",
        "Dests",
    ] {
        doc.catalog_mut()?.remove(key.as_bytes());
    }
    if extracting {
        for key in ["Names", "Metadata", "AF", "AcroForm"] {
            doc.catalog_mut()?.remove(key.as_bytes());
        }
    } else if let Ok(mut names) = doc
        .catalog()?
        .get_deref(b"Names", doc)
        .and_then(Object::as_dict)
        .cloned()
    {
        names.remove(b"Dests");
        doc.catalog_mut()?.set("Names", names);
    }
    fields(doc, keep)?;
    restore(doc, marks)?;
    apply_labels(doc, keep, labels)?;
    pdf::tree(doc, keep)
}
