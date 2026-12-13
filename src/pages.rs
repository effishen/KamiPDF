// Rebuild page references when a source catalog will be discarded.
use crate::{pdf, tools};
use anyhow::{Result, ensure};
use lopdf::{Document, Object, ObjectId, decode_text_string, dictionary, text_string};
use std::collections::{HashMap, HashSet};

fn items(doc: &Document, page: ObjectId) -> Vec<Object> {
    doc.get_dictionary(page)
        .and_then(|o| o.get_deref(b"Annots", doc))
        .and_then(Object::as_array)
        .cloned()
        .unwrap_or_default()
}
pub fn bookmarks(doc: &Document, pages: &[ObjectId]) -> Vec<(ObjectId, String)> {
    tools::bookmarks(doc)
        .into_iter()
        .filter_map(|(_, s, n)| {
            let title = s.trim();
            if title.is_empty() {
                return None;
            }
            Some((*pages.get(n?)?, title.to_owned()))
        })
        .collect()
}
pub fn restore(doc: &mut Document, marks: Vec<(ObjectId, String)>) -> Result<()> {
    for (id, title) in marks {
        tools::bookmark(doc, id, &title, None)?;
    }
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
    let marks = bookmarks(doc, &old)
        .into_iter()
        .filter(|(id, _)| selected.contains(id))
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
    pdf::tree(doc, keep)
}
