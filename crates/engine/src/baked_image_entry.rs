//! Live image resources derived from baked mesh maps in [`crate::Document::baked`]

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::sync::{Arc, Weak};

use texturecraft_compose::ImageRes;
use texturecraft_core::{BakedMap, Project};

use crate::Session;
use crate::session::Document;

/// A baked mesh map currently exposed in [`Session::images`] under its resource name
#[derive(Clone, Debug)]
pub(crate) struct BakedImageEntry {
    pub texture_set: usize,
    pub map: BakedMap,
    pub width: u32,
    pub height: u32,
    pub bytes: usize,
    /// Weak pointer to the baked buffer so unchanged maps keep their [`ImageRes`]
    pub source: Weak<Vec<f32>>,
    /// Weak pointer to the decoded [`ImageRes`] so stale baked entries do not evict user imports
    pub image: Weak<ImageRes>,
}

/// Whether `(texture_set, map)` already comes from an imported image resource file
fn is_imported_mesh_map(project: &Project, texture_set: usize, map: BakedMap) -> bool {
    project.resource_sources.values().any(|source| source.mesh_map.is_some_and(|slot| slot.texture_set == texture_set && slot.map == map))
}

/// Disambiguate a baked map name without slicing inside multi-byte UTF-8 characters
fn unique_baked_name(base: String, taken: impl Fn(&str) -> bool) -> String {
    if !taken(&base) {
        return base;
    }

    let mut index = 2;
    loop {
        let candidate = format!("{index}_{base}");
        if !taken(&candidate) {
            return candidate;
        }

        index += 1;
    }
}

/// The resource names assigned to every baked mesh map in `doc` that is not backed by an imported file
pub(crate) fn baked_map_names(doc: &Document) -> Vec<(String, usize, BakedMap)> {
    let mut names = Vec::new();
    let mut used = HashSet::new();

    for (texture_set, set) in doc.project.texture_sets.iter().enumerate() {
        let Some(baked) = doc.baked.get(&texture_set) else { continue };
        if baked.resolution == 0 {
            continue;
        }

        for (&map, data) in &baked.maps {
            if baked.height(map) == 0 || data.is_empty() || is_imported_mesh_map(&doc.project, texture_set, map) {
                continue;
            }

            let base = format!("{}_{}", set.name, map.id());
            let name = unique_baked_name(base, |candidate| {
                doc.resources.contains_key(candidate) || used.contains(candidate) || crate::fill_alpha::library_alpha_of(candidate).is_some()
            });
            used.insert(name.clone());
            names.push((name, texture_set, map));
        }
    }

    names
}

/// Generated baked-map resource names that changed between `previous` and `current` for the same `(texture_set, map)`
pub(crate) fn baked_map_renames(previous: &Document, current: &Document) -> BTreeMap<String, String> {
    let previous_names = baked_map_names(previous);
    if previous_names.is_empty() {
        return BTreeMap::new();
    }

    let current_by_slot: BTreeMap<(usize, BakedMap), String> =
        baked_map_names(current).into_iter().map(|(name, texture_set, map)| ((texture_set, map), name)).collect();

    previous_names
        .into_iter()
        .filter_map(|(old_name, texture_set, map)| {
            let new_name = current_by_slot.get(&(texture_set, map))?;
            (new_name != &old_name).then(|| (old_name, new_name.clone()))
        })
        .collect()
}

/// Retarget every project reference whose baked-map resource name changed between `previous` and `current`
pub(crate) fn retarget_baked_map_references(previous: &Document, current: &mut Document) {
    let renames = baked_map_renames(previous, current);
    if renames.is_empty() {
        return;
    }

    crate::resource_cmds::rename_references_with(&mut current.project, |name| renames.get(name).map(String::as_str));
}

/// Expand a baked 1- or 3-component float map into a decoded [`ImageRes`]
fn baked_map_to_image(width: u32, height: u32, components: usize, data: &[f32]) -> Option<Arc<ImageRes>> {
    let texel_count = usize::try_from(width).ok()?.checked_mul(usize::try_from(height).ok()?)?;
    if texel_count == 0 || data.len() < texel_count.checked_mul(components)? {
        return None;
    }

    let mut rgba = Vec::new();
    rgba.try_reserve_exact(texel_count).ok()?;
    if components == 3 {
        for texel in data[..texel_count * 3].as_chunks::<3>().0 {
            rgba.push([texel[0], texel[1], texel[2], 1.0]);
        }
    } else {
        for &value in &data[..texel_count] {
            rgba.push([value, value, value, 1.0]);
        }
    }

    // Stored data maps display as-is in previews, 2D/3D image views and BaseColor fills, and stay out of HDR environments
    Some(Arc::new(ImageRes::new(width, height, rgba, true)))
}

fn same_baked_buffer(previous: &BakedImageEntry, width: u32, height: u32, data: &Arc<Vec<f32>>) -> bool {
    previous.width == width && previous.height == height && previous.source.upgrade().is_some_and(|existing| Arc::ptr_eq(&existing, data))
}

impl Session {
    /// Decoded project image resource names in display order (imported images and baked mesh maps)
    pub fn image_resource_names(&self) -> Vec<String> {
        let names: BTreeSet<&str> =
            self.doc.resources.keys().chain(self.baked_images.keys()).filter(|name| self.images.contains_key(name.as_str())).map(String::as_str).collect();
        names.into_iter().map(str::to_owned).collect()
    }

    /// Whether `name` is a live resource derived from a baked mesh map
    pub fn is_baked_map_resource(&self, name: &str) -> bool {
        self.baked_images.contains_key(name)
    }

    /// The live resource name of texture set `texture_set`'s baked `map`, if exposed as a resource
    pub fn baked_map_resource_name(&self, texture_set: usize, map: BakedMap) -> Option<&str> {
        self.baked_images.iter().find_map(|(name, entry)| (entry.texture_set == texture_set && entry.map == map).then_some(name.as_str()))
    }

    /// Keep [`Session::images`] and [`Session::baked_images`] synchronized with [`Document::baked`].
    /// Returns `(removed_or_replaced, added_names, changed_names)` for cache invalidation.
    pub(crate) fn sync_baked_images(&mut self) -> (bool, Vec<String>, HashSet<String>) {
        let desired = baked_map_names(&self.doc);
        let mut next_entries = BTreeMap::new();
        let mut next_images = Vec::new();
        let mut removed_or_replaced = false;
        let mut added = Vec::new();
        let mut changed = HashSet::new();

        for (name, texture_set, map) in desired {
            let Some(baked) = self.doc.baked.get(&texture_set) else { continue };
            let Some(data) = baked.maps.get(&map) else { continue };
            let height = baked.height(map);

            if let Some(previous) = self.baked_images.get(&name)
                && same_baked_buffer(previous, baked.resolution, height, data)
                && previous.image.upgrade().is_some_and(|existing| self.images.get(&name).is_some_and(|current| Arc::ptr_eq(current, &existing)))
            {
                next_entries.insert(name, previous.clone());
                continue;
            }

            // Reuse the decoded buffer when a texture set rename or collision change moved the same baked map under a new name
            let moved_image = self
                .baked_images
                .values()
                .find_map(|previous| same_baked_buffer(previous, baked.resolution, height, data).then(|| previous.image.upgrade()).flatten());
            let image = match moved_image {
                Some(existing) => Some(existing),
                None => baked_map_to_image(baked.resolution, height, map.components(), data),
            };
            let Some(image) = image else {
                self.log.warn(crate::log::LIBRARY_SOURCE, format!("baked map resource {name}: out of memory"));
                continue;
            };

            if self.baked_images.contains_key(&name) {
                removed_or_replaced = true;
            } else {
                added.push(name.clone());
            }
            changed.insert(name.clone());

            next_entries.insert(
                name.clone(),
                BakedImageEntry {
                    texture_set,
                    map,
                    width: baked.resolution,
                    height,
                    bytes: data.len().saturating_mul(std::mem::size_of::<f32>()),
                    source: Arc::downgrade(data),
                    image: Arc::downgrade(&image),
                },
            );
            next_images.push((name, image));
        }

        // Drop stale baked entries without removing decoded user resources already stored under `old_name`
        for (old_name, old_entry) in &self.baked_images {
            if !next_entries.contains_key(old_name) {
                removed_or_replaced = true;
                changed.insert(old_name.clone());
                let still_baked_image =
                    old_entry.image.upgrade().is_some_and(|baked_image| self.images.get(old_name).is_some_and(|current| Arc::ptr_eq(current, &baked_image)));
                if !self.doc.resources.contains_key(old_name) || still_baked_image {
                    self.images.remove(old_name);
                }
            }
        }

        for (name, image) in next_images {
            self.images.insert(name, image);
        }

        self.baked_images = next_entries;
        (removed_or_replaced, added, changed)
    }

    /// Point tool image selections at renamed baked maps and renamed imported resources in one non-cascading pass
    pub(crate) fn follow_renamed_baked_resources(&mut self, other: &Document) {
        let current_names: Vec<String> = self.tool_images_mut().map(|name| name.clone()).collect();
        if current_names.is_empty() {
            return;
        }

        let baked_renames = baked_map_renames(other, &self.doc);
        let next_names: Vec<Option<String>> = current_names
            .iter()
            .map(|name| {
                // Baked map names and imported resource names are disjoint in `other`
                if let Some(new_name) = baked_renames.get(name.as_str()) {
                    return Some(new_name.clone());
                }

                if !self.doc.resources.contains_key(name.as_str())
                    && let Some(bytes) = other.resources.get(name.as_str())
                {
                    return self.doc.resources.iter().find(|(_, here)| Arc::ptr_eq(here, bytes)).map(|(here, _)| here.clone());
                }

                None
            })
            .collect();

        for (tool_image, next_name) in self.tool_images_mut().zip(next_names) {
            if let Some(next_name) = next_name {
                *tool_image = next_name;
            }
        }
    }
}
