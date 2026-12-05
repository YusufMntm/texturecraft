//! Baked mesh maps appear as live project image resources after baking, update in place on rebake,
//! survive removing unused resources, and disappear when cleared or undone

use serde_json::{Value, json};
use texturecraft_engine::core::{BakedMap, Channel, LayerId, LayerKind, Source};
use texturecraft_engine::geom::primitives;
use texturecraft_engine::{Session, StencilState, execute};

const RESOLUTION: u32 = 128;

fn plane_session() -> Session {
    Session::new_project("Baked resources", primitives::plane(2.0, 1), "builtin:plane", None, RESOLUTION).unwrap()
}

fn material_ball_session() -> Session {
    Session::new_project("Ball", primitives::material_ball(), "builtin:material_ball", None, RESOLUTION).unwrap()
}

fn listed_names(session: &mut Session) -> Vec<String> {
    execute(session, "resource.list", &Value::Null).unwrap().as_array().unwrap().iter().map(|entry| entry["name"].as_str().unwrap().to_string()).collect()
}

#[test]
fn baking_exposes_each_sets_maps_in_resource_list_and_image_pickers() {
    let mut session = material_ball_session();
    assert!(listed_names(&mut session).is_empty());
    assert!(session.image_resource_names().is_empty());

    execute(&mut session, "bake.run", &json!({"ts": "all", "resolution": 32, "maps": ["ambientOcclusion", "curvature"], "dilation": 0, "ao": {"rays": 4}}))
        .unwrap();

    let expected = ["Ball_ambientOcclusion", "Ball_curvature", "Base_ambientOcclusion", "Base_curvature"];
    let listed = execute(&mut session, "resource.list", &Value::Null).unwrap();
    let names = listed_names(&mut session);
    assert_eq!(names, expected);
    assert_eq!(session.image_resource_names(), expected);
    for entry in listed.as_array().unwrap() {
        assert_eq!(entry["baked"], json!(true));
        assert_eq!(entry["width"], json!(32));
        assert_eq!(entry["height"], json!(32));
        let name = entry["name"].as_str().unwrap();
        assert!(session.images.contains_key(name), "picker image store holds {name}");
    }

    // Reopening a saved project keeps the same baked map resources
    let mut reopened = Session::from_project_bytes(&session.to_project_bytes().unwrap()).unwrap();
    assert_eq!(listed_names(&mut reopened), expected);
    assert_eq!(reopened.image_resource_names(), expected);
}

#[test]
fn a_fill_channel_reads_a_baked_map_and_follows_rebakes_without_duplicates() {
    let mut session = plane_session();
    let low = session.mesh.as_ref().clone();

    // Bake height from low poly (flat 0.5)
    execute(&mut session, "bake.run", &json!({"resolution": 32, "maps": ["height"], "dilation": 0})).unwrap();
    let resource = session.baked_map_resource_name(0, BakedMap::Height).expect("height map resource").to_string();

    let layer = execute(&mut session, "layer.add.fill", &Value::Null).unwrap()["layer"].as_u64().unwrap();
    execute(&mut session, "layer.fill.set", &json!({"layer": layer, "channel": "roughness", "image": resource})).unwrap();
    session.update();
    let before = session.caches[0].composite.value(Channel::Roughness, RESOLUTION / 2, RESOLUTION / 2)[0];

    // Add a raised high poly and rebake height so its value shifts upward
    let mut high_obj = String::from("o High\n");
    for position in &low.positions {
        high_obj += &format!("v {} {} {}\n", position.x, position.y + 0.04, position.z);
    }
    for triangle in low.indices.as_chunks::<3>().0 {
        high_obj += &format!("f {} {} {}\n", triangle[0] + 1, triangle[1] + 1, triangle[2] + 1);
    }
    session.add_high_poly_bytes("high.obj", high_obj.into_bytes()).unwrap();
    execute(&mut session, "bake.run", &json!({"resolution": 32, "maps": ["height"], "dilation": 0, "maxFrontal": 0.1})).unwrap();
    session.update();
    let after = session.caches[0].composite.value(Channel::Roughness, RESOLUTION / 2, RESOLUTION / 2)[0];

    assert_eq!(listed_names(&mut session), [resource.as_str()], "rebake keeps one resource per map");
    assert!((after - before).abs() > 0.1, "fill channel updates live after rebake: before={before} after={after}");
}

#[test]
fn removing_unused_resources_keeps_baked_maps_and_clearing_or_undo_removes_them() {
    let mut session = plane_session();
    let png = texturecraft_engine::formats::mcmat::mesh_map_png(2, 1, &[0.5; 4]).unwrap();
    let unused = session.import_resource_bytes("unused.png", png).unwrap();
    execute(&mut session, "bake.run", &json!({"resolution": 32, "maps": ["position", "id"], "dilation": 0})).unwrap();
    let position = session.baked_map_resource_name(0, BakedMap::Position).unwrap().to_string();
    let id = session.baked_map_resource_name(0, BakedMap::Id).unwrap().to_string();

    let removed = execute(&mut session, "file.removeUnused", &Value::Null).unwrap();
    assert_eq!(removed["removed"], json!([unused]), "only the unused imported image goes");
    assert_eq!(listed_names(&mut session), [id.as_str(), position.as_str()]);
    assert!(execute(&mut session, "resource.remove", &json!({"name": position})).is_err(), "baked maps cannot be deleted as resources");
    assert!(execute(&mut session, "resource.rename", &json!({"name": position, "to": "other"})).is_err(), "baked maps cannot be renamed directly");

    // Clearing a mesh map removes its resource; undo restores it
    execute(&mut session, "textureSet.meshMap.clear", &json!({"map": "position"})).unwrap();
    assert_eq!(listed_names(&mut session), [id.as_str()]);
    assert!(!session.images.contains_key(&position));

    execute(&mut session, "edit.undo", &Value::Null).unwrap();
    assert_eq!(listed_names(&mut session), [id.as_str(), position.as_str()]);
    assert!(session.images.contains_key(&position));
}

#[test]
fn renaming_a_texture_set_moves_baked_map_resource_references_and_export_writes_png() {
    let mut session = plane_session();
    execute(&mut session, "bake.run", &json!({"resolution": 32, "maps": ["id"], "dilation": 0})).unwrap();
    let original = session.baked_map_resource_name(0, BakedMap::Id).unwrap().to_string();
    execute(&mut session, "layer.add.image", &json!({"name": original})).unwrap();
    execute(&mut session, "viewport.view", &json!({"mode": "image", "image": original})).unwrap();

    execute(&mut session, "textureSet.rename", &json!({"ts": 0, "name": "Renamed"})).unwrap();
    let renamed = session.baked_map_resource_name(0, BakedMap::Id).unwrap().to_string();
    assert_eq!(renamed, "Renamed_id");
    assert_eq!(listed_names(&mut session), [renamed.as_str()]);
    assert_eq!(session.view_image.as_deref(), Some(renamed.as_str()));

    let path = std::env::temp_dir().join(format!("texturecraft-baked-export-{}.png", std::process::id()));
    execute(&mut session, "resource.export", &json!({"name": renamed, "path": path.to_str().unwrap()})).unwrap();
    let exported = std::fs::read(&path).unwrap();
    std::fs::remove_file(&path).unwrap();
    let decoded = texturecraft_engine::formats::decode_image(&exported).unwrap();
    assert_eq!((decoded.width, decoded.height), (32, 32));

    execute(&mut session, "edit.undo", &Value::Null).unwrap();
    assert_eq!(session.baked_map_resource_name(0, BakedMap::Id), Some(original.as_str()));
    assert_eq!(session.view_image.as_deref(), Some(original.as_str()));
}

fn fill_image_name(session: &Session, layer_id: u64, channel: Channel) -> Option<&str> {
    let LayerKind::Fill(fill) = &session.doc.project.layers.get(&LayerId(layer_id))?.kind else { return None };
    match fill.sources.get(&channel)? {
        Source::Image { name, .. } => Some(name.as_str()),
        _ => None,
    }
}

#[test]
fn removing_a_colliding_resource_retargets_baked_map_references_and_undoes() {
    let mut session = plane_session();
    execute(&mut session, "textureSet.rename", &json!({"ts": 0, "name": "Set"})).unwrap();
    let imported_png = texturecraft_engine::formats::mcmat::mesh_map_png(2, 1, &[0.1; 4]).unwrap();
    let imported = session.import_resource_bytes("Set_id", imported_png).unwrap();
    assert_eq!(imported, "Set_id");

    execute(&mut session, "bake.run", &json!({"resolution": 32, "maps": ["id"], "dilation": 0})).unwrap();
    assert_eq!(session.baked_map_resource_name(0, BakedMap::Id), Some("2_Set_id"));

    let layer = execute(&mut session, "layer.add.image", &json!({"name": "2_Set_id"})).unwrap()["layer"].as_u64().unwrap();
    session.update();
    let baked_color = session.caches[0].composite.value(Channel::BaseColor, RESOLUTION / 2, RESOLUTION / 2);
    let imported_pixel = session.images["Set_id"].sample_nearest(0.5, 0.5);
    assert_ne!(baked_color, [imported_pixel[0], imported_pixel[1], imported_pixel[2]], "baked ID map differs from the dark imported PNG");

    execute(&mut session, "resource.remove", &json!({"name": "Set_id"})).unwrap();
    assert_eq!(session.baked_map_resource_name(0, BakedMap::Id), Some("Set_id"));
    assert_eq!(listed_names(&mut session), ["Set_id"]);
    assert_eq!(fill_image_name(&session, layer, Channel::BaseColor), Some("Set_id"));
    session.update();
    assert_eq!(session.caches[0].composite.value(Channel::BaseColor, RESOLUTION / 2, RESOLUTION / 2), baked_color);

    execute(&mut session, "edit.undo", &Value::Null).unwrap();
    assert!(session.doc.resources.contains_key("Set_id"));
    assert_eq!(session.images["Set_id"].sample_nearest(0.5, 0.5), imported_pixel, "undo restores the imported resource's own pixels");
    assert_eq!(session.baked_map_resource_name(0, BakedMap::Id), Some("2_Set_id"));
    assert_eq!(fill_image_name(&session, layer, Channel::BaseColor), Some("2_Set_id"));
    session.update();
    assert_eq!(session.caches[0].composite.value(Channel::BaseColor, RESOLUTION / 2, RESOLUTION / 2), baked_color);

    execute(&mut session, "edit.redo", &Value::Null).unwrap();
    assert!(!session.doc.resources.contains_key("Set_id"));
    assert_eq!(session.baked_map_resource_name(0, BakedMap::Id), Some("Set_id"));
    assert_eq!(fill_image_name(&session, layer, Channel::BaseColor), Some("Set_id"));
    session.update();
    assert_eq!(session.caches[0].composite.value(Channel::BaseColor, RESOLUTION / 2, RESOLUTION / 2), baked_color);
}

#[test]
fn renaming_a_colliding_resource_retargets_baked_references_and_tool_selections() {
    let mut session = plane_session();
    execute(&mut session, "textureSet.rename", &json!({"ts": 0, "name": "Set"})).unwrap();
    let imported_png = texturecraft_engine::formats::mcmat::mesh_map_png(2, 1, &[0.1; 4]).unwrap();
    let imported = session.import_resource_bytes("Set_id", imported_png).unwrap();
    assert_eq!(imported, "Set_id");

    execute(&mut session, "bake.run", &json!({"resolution": 32, "maps": ["id"], "dilation": 0})).unwrap();
    assert_eq!(session.baked_map_resource_name(0, BakedMap::Id), Some("2_Set_id"));

    let imported_layer = execute(&mut session, "layer.add.image", &json!({"name": "Set_id"})).unwrap()["layer"].as_u64().unwrap();
    let baked_layer = execute(&mut session, "layer.add.image", &json!({"name": "2_Set_id"})).unwrap()["layer"].as_u64().unwrap();
    session.tool.brush.alpha_image = Some("Set_id".to_string());
    execute(&mut session, "viewport.view", &json!({"mode": "image", "image": "2_Set_id"})).unwrap();
    let imported_pixel = session.images["Set_id"].sample_nearest(0.5, 0.5);
    let baked_pixel = session.images["2_Set_id"].sample_nearest(0.5, 0.5);

    execute(&mut session, "resource.rename", &json!({"name": "Set_id", "to": "Imported"})).unwrap();
    assert_eq!(fill_image_name(&session, imported_layer, Channel::BaseColor), Some("Imported"));
    assert_eq!(fill_image_name(&session, baked_layer, Channel::BaseColor), Some("Set_id"));
    assert_eq!(session.tool.brush.alpha_image.as_deref(), Some("Imported"));
    assert_eq!(session.view_image.as_deref(), Some("Set_id"));
    assert_eq!(session.images["Imported"].sample_nearest(0.5, 0.5), imported_pixel);
    assert_eq!(session.images["Set_id"].sample_nearest(0.5, 0.5), baked_pixel);

    execute(&mut session, "edit.undo", &Value::Null).unwrap();
    assert_eq!(fill_image_name(&session, imported_layer, Channel::BaseColor), Some("Set_id"));
    assert_eq!(fill_image_name(&session, baked_layer, Channel::BaseColor), Some("2_Set_id"));
    assert_eq!(session.tool.brush.alpha_image.as_deref(), Some("Set_id"));
    assert_eq!(session.view_image.as_deref(), Some("2_Set_id"));

    execute(&mut session, "edit.redo", &Value::Null).unwrap();
    assert_eq!(fill_image_name(&session, imported_layer, Channel::BaseColor), Some("Imported"));
    assert_eq!(fill_image_name(&session, baked_layer, Channel::BaseColor), Some("Set_id"));
    assert_eq!(session.tool.brush.alpha_image.as_deref(), Some("Imported"));
    assert_eq!(session.view_image.as_deref(), Some("Set_id"));
}

#[test]
fn tool_selections_follow_baked_map_identity_through_occupied_names_and_cascades() {
    let mut session = material_ball_session();
    execute(&mut session, "textureSet.rename", &json!({"ts": 0, "name": "X"})).unwrap();
    execute(&mut session, "textureSet.rename", &json!({"ts": 1, "name": "Y"})).unwrap();
    let imported_png = texturecraft_engine::formats::mcmat::mesh_map_png(2, 1, &[0.5; 4]).unwrap();
    let imported = session.import_resource_bytes("Imported.png", imported_png).unwrap();

    execute(&mut session, "bake.run", &json!({"ts": "all", "resolution": 32, "maps": ["id"], "dilation": 0})).unwrap();
    assert_eq!(session.baked_map_resource_name(0, BakedMap::Id), Some("X_id"));
    assert_eq!(session.baked_map_resource_name(1, BakedMap::Id), Some("Y_id"));

    // Set 0 (`X_id`) will take `Y_id` while set 1 (`Y_id`) shifts to `2_Y_id`
    session.tool.stencil = Some(StencilState::with_look("Y_id", session.tool.stencil_look));
    session.tool.mask_image = Some("Y_id".to_string());
    execute(&mut session, "viewport.view", &json!({"mode": "image", "image": "X_id"})).unwrap();
    session.tool.brush.alpha_image = Some(imported.clone());

    execute(&mut session, "textureSet.rename", &json!({"ts": 0, "name": "Y"})).unwrap();
    assert_eq!(session.baked_map_resource_name(0, BakedMap::Id), Some("Y_id"));
    assert_eq!(session.baked_map_resource_name(1, BakedMap::Id), Some("2_Y_id"));
    assert_eq!(session.tool.stencil.as_ref().map(|stencil| stencil.image.as_str()), Some("2_Y_id"));
    assert_eq!(session.tool.mask_image.as_deref(), Some("2_Y_id"));
    assert_eq!(session.view_image.as_deref(), Some("Y_id"), "X_id -> Y_id must not cascade into 2_Y_id");
    assert_eq!(session.tool.brush.alpha_image.as_deref(), Some(imported.as_str()), "imported resource stays put");

    // Undo reverses the cascade (`2_Y_id` -> `Y_id` and `Y_id` -> `X_id`) without cascading `2_Y_id` into `X_id`
    execute(&mut session, "edit.undo", &Value::Null).unwrap();
    assert_eq!(session.baked_map_resource_name(0, BakedMap::Id), Some("X_id"));
    assert_eq!(session.baked_map_resource_name(1, BakedMap::Id), Some("Y_id"));
    assert_eq!(session.tool.stencil.as_ref().map(|stencil| stencil.image.as_str()), Some("Y_id"));
    assert_eq!(session.tool.mask_image.as_deref(), Some("Y_id"));
    assert_eq!(session.view_image.as_deref(), Some("X_id"));
    assert_eq!(session.tool.brush.alpha_image.as_deref(), Some(imported.as_str()));

    execute(&mut session, "edit.redo", &Value::Null).unwrap();
    assert_eq!(session.tool.stencil.as_ref().map(|stencil| stencil.image.as_str()), Some("2_Y_id"));
    assert_eq!(session.tool.mask_image.as_deref(), Some("2_Y_id"));
    assert_eq!(session.view_image.as_deref(), Some("Y_id"));
    assert_eq!(session.tool.brush.alpha_image.as_deref(), Some(imported.as_str()));

    // Both sets are named `Y`: set 0 has `Y_id` and set 1 has `2_Y_id` (different ID colors)
    execute(&mut session, "textureSet.select", &json!({"ts": 0})).unwrap();
    let set0_fill = execute(&mut session, "layer.add.image", &json!({"name": "Y_id"})).unwrap()["layer"].as_u64().unwrap();
    execute(&mut session, "textureSet.select", &json!({"ts": 1})).unwrap();
    let set1_fill = execute(&mut session, "layer.add.image", &json!({"name": "2_Y_id"})).unwrap()["layer"].as_u64().unwrap();
    session.tool.stencil = Some(StencilState::with_look("Y_id", session.tool.stencil_look));
    let set0_pixel = session.images["Y_id"].sample_nearest(0.5, 0.5);
    let set1_pixel = session.images["2_Y_id"].sample_nearest(0.5, 0.5);
    assert_ne!(set0_pixel, set1_pixel, "the two texture sets have distinct baked ID colors");
    session.update();
    let set0_fill_before = session.caches[0].composite.value(Channel::BaseColor, RESOLUTION / 2, RESOLUTION / 2);
    let set1_fill_before = session.caches[1].composite.value(Channel::BaseColor, RESOLUTION / 2, RESOLUTION / 2);

    // Clearing set 0's ID map lets set 1 take `Y_id`: set 0's references must unbind instead of binding to set 1
    execute(&mut session, "textureSet.meshMap.clear", &json!({"ts": 0, "map": "id"})).unwrap();
    assert_eq!(session.baked_map_resource_name(0, BakedMap::Id), None);
    assert_eq!(session.baked_map_resource_name(1, BakedMap::Id), Some("Y_id"));
    assert_eq!(fill_image_name(&session, set0_fill, Channel::BaseColor), None, "cleared set 0 reference must not bind to set 1");
    assert_eq!(fill_image_name(&session, set1_fill, Channel::BaseColor), Some("Y_id"), "surviving set 1 reference follows its rename");
    assert!(session.tool.stencil.is_none(), "stencil referencing cleared map must unbind instead of sampling set 1");
    assert_eq!(session.tool.mask_image.as_deref(), Some("Y_id"), "surviving mask image follows set 1");
    assert_eq!(session.view_image, None, "image view of cleared map must drop instead of showing set 1");
    assert_eq!(session.view, texturecraft_engine::ViewMode::Material);
    session.update();
    let set0_fill_cleared = session.caches[0].composite.value(Channel::BaseColor, RESOLUTION / 2, RESOLUTION / 2);
    assert_ne!(set0_fill_cleared, set1_fill_before, "old fill must not sample set 1's ID map");
    assert_eq!(
        session.caches[1].composite.value(Channel::BaseColor, RESOLUTION / 2, RESOLUTION / 2),
        set1_fill_before,
        "surviving fill keeps sampling set 1's ID map"
    );

    // Undo restores set 0's ID map, its name, and both fills' references
    execute(&mut session, "edit.undo", &Value::Null).unwrap();
    assert_eq!(session.baked_map_resource_name(0, BakedMap::Id), Some("Y_id"));
    assert_eq!(session.baked_map_resource_name(1, BakedMap::Id), Some("2_Y_id"));
    assert_eq!(fill_image_name(&session, set0_fill, Channel::BaseColor), Some("Y_id"));
    assert_eq!(fill_image_name(&session, set1_fill, Channel::BaseColor), Some("2_Y_id"));
    assert_eq!(session.tool.mask_image.as_deref(), Some("2_Y_id"));
    session.update();
    assert_eq!(session.caches[0].composite.value(Channel::BaseColor, RESOLUTION / 2, RESOLUTION / 2), set0_fill_before);
    assert_eq!(session.caches[1].composite.value(Channel::BaseColor, RESOLUTION / 2, RESOLUTION / 2), set1_fill_before);
}

#[test]
fn clearing_a_shared_sets_ao_map_unbinds_its_reference_before_surviving_map_takes_its_name() {
    let mut session = material_ball_session();
    execute(&mut session, "textureSet.rename", &json!({"ts": 0, "name": "Shared"})).unwrap();
    execute(&mut session, "textureSet.rename", &json!({"ts": 1, "name": "Shared"})).unwrap();
    execute(&mut session, "bake.run", &json!({"ts": "all", "resolution": 32, "maps": ["ambientOcclusion"], "dilation": 0, "ao": {"rays": 4}})).unwrap();
    assert_eq!(session.baked_map_resource_name(0, BakedMap::AmbientOcclusion), Some("Shared_ambientOcclusion"));
    assert_eq!(session.baked_map_resource_name(1, BakedMap::AmbientOcclusion), Some("2_Shared_ambientOcclusion"));

    let set0_fill = execute(&mut session, "layer.add.image", &json!({"name": "Shared_ambientOcclusion"})).unwrap()["layer"].as_u64().unwrap();
    let set1_fill = execute(&mut session, "layer.add.image", &json!({"name": "2_Shared_ambientOcclusion"})).unwrap()["layer"].as_u64().unwrap();

    execute(&mut session, "textureSet.meshMap.clear", &json!({"ts": 0, "map": "ambientOcclusion"})).unwrap();
    assert_eq!(session.baked_map_resource_name(1, BakedMap::AmbientOcclusion), Some("Shared_ambientOcclusion"));
    assert_eq!(fill_image_name(&session, set0_fill, Channel::BaseColor), None);
    assert_eq!(fill_image_name(&session, set1_fill, Channel::BaseColor), Some("Shared_ambientOcclusion"));

    execute(&mut session, "edit.undo", &Value::Null).unwrap();
    assert_eq!(session.baked_map_resource_name(0, BakedMap::AmbientOcclusion), Some("Shared_ambientOcclusion"));
    assert_eq!(session.baked_map_resource_name(1, BakedMap::AmbientOcclusion), Some("2_Shared_ambientOcclusion"));
    assert_eq!(fill_image_name(&session, set0_fill, Channel::BaseColor), Some("Shared_ambientOcclusion"));
    assert_eq!(fill_image_name(&session, set1_fill, Channel::BaseColor), Some("2_Shared_ambientOcclusion"));
}

#[test]
fn saving_a_smart_material_with_a_baked_map_fill_carries_its_pixels_to_a_fresh_project() {
    let mut source = plane_session();
    execute(&mut source, "textureSet.rename", &json!({"ts": 0, "name": "Body"})).unwrap();
    execute(&mut source, "bake.run", &json!({"resolution": 32, "maps": ["id"], "dilation": 0})).unwrap();
    assert_eq!(source.baked_map_resource_name(0, BakedMap::Id), Some("Body_id"));

    let layer = LayerId(execute(&mut source, "layer.add.image", &json!({"name": "Body_id"})).unwrap()["layer"].as_u64().unwrap());
    source.update();
    let expected = source.caches[0].composite.value(Channel::BaseColor, RESOLUTION / 2, RESOLUTION / 2);

    let tcmat = source.smart_material_bytes(layer, "Body ID Fill").unwrap();

    let mut fresh = plane_session();
    assert!(fresh.doc.baked.is_empty() && fresh.doc.resources.is_empty());
    let loaded = fresh.add_smart_material_bytes(&tcmat).unwrap();
    assert!(fresh.doc.resources.contains_key("Body_id"), "baked image is snapshotted as an ordinary resource");
    assert!(fresh.images.contains_key("Body_id"));
    assert_eq!(fill_image_name(&fresh, loaded.0, Channel::BaseColor), Some("Body_id"));

    fresh.update();
    let actual = fresh.caches[0].composite.value(Channel::BaseColor, RESOLUTION / 2, RESOLUTION / 2);
    for (channel, (want, got)) in expected.into_iter().zip(actual).enumerate() {
        assert!((want - got).abs() < 1e-3, "channel {channel} mismatch after smart material round-trip: expected {expected:?}, got {actual:?}");
    }
}

#[test]
fn importing_a_replacement_mesh_map_retargets_references_and_undoes() {
    let mut session = plane_session();
    execute(&mut session, "bake.run", &json!({"resolution": 32, "maps": ["ambientOcclusion"], "dilation": 0, "ao": {"rays": 4}})).unwrap();
    let original = session.baked_map_resource_name(0, BakedMap::AmbientOcclusion).unwrap().to_string();

    let layer = execute(&mut session, "layer.add.fill", &Value::Null).unwrap()["layer"].as_u64().unwrap();
    execute(&mut session, "layer.fill.set", &json!({"layer": layer, "channel": "roughness", "image": original})).unwrap();
    session.tool.stencil = Some(StencilState::with_look(&original, session.tool.stencil_look));
    session.update();
    let baked_roughness = session.caches[0].composite.value(Channel::Roughness, RESOLUTION / 2, RESOLUTION / 2)[0];

    let dir = std::env::temp_dir().join(format!("texturecraft-baked-import-retarget-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(format!("{original}.png"));
    let imported_gray: u8 = if baked_roughness > 0.5 { 40 } else { 220 };
    image::RgbaImage::from_pixel(16, 16, image::Rgba([imported_gray, imported_gray, imported_gray, 255])).save(&path).unwrap();

    execute(&mut session, "textureSet.meshMap.import", &json!({"files": [{"path": path.to_str().unwrap()}]})).unwrap();
    std::fs::remove_dir_all(&dir).ok();

    let imported_name = format!("{original}.png");
    assert_eq!(fill_image_name(&session, layer, Channel::Roughness), Some(imported_name.as_str()));
    assert_eq!(session.tool.stencil.as_ref().map(|stencil| stencil.image.as_str()), Some(imported_name.as_str()));
    assert!(!session.is_baked_map_resource(&original));
    session.update();
    let imported_roughness = session.caches[0].composite.value(Channel::Roughness, RESOLUTION / 2, RESOLUTION / 2)[0];
    let expected_imported = f32::from(imported_gray) / 255.0;
    assert!((imported_roughness - expected_imported).abs() < 0.02, "fill must sample the imported pixels: got {imported_roughness}, want {expected_imported}");

    execute(&mut session, "edit.undo", &Value::Null).unwrap();
    assert_eq!(session.baked_map_resource_name(0, BakedMap::AmbientOcclusion), Some(original.as_str()));
    assert_eq!(fill_image_name(&session, layer, Channel::Roughness), Some(original.as_str()));
    assert_eq!(session.tool.stencil.as_ref().map(|stencil| stencil.image.as_str()), Some(original.as_str()));
    session.update();
    let restored_roughness = session.caches[0].composite.value(Channel::Roughness, RESOLUTION / 2, RESOLUTION / 2)[0];
    assert!((restored_roughness - baked_roughness).abs() < 1e-4, "undo restores the old baked pixels: got {restored_roughness}, want {baked_roughness}");
}

#[test]
fn importing_a_tiled_replacement_mesh_map_upgrades_fill_to_image_tiles_and_undoes() {
    let mut session = Session::new_project("Tiled", primitives::udim_plane(), "builtin:udim_plane", None, RESOLUTION).unwrap();
    execute(&mut session, "bake.run", &json!({"resolution": 32, "maps": ["ambientOcclusion"], "dilation": 0, "ao": {"rays": 4}})).unwrap();
    let original = session.baked_map_resource_name(0, BakedMap::AmbientOcclusion).unwrap().to_string();

    let layer = execute(&mut session, "layer.add.fill", &Value::Null).unwrap()["layer"].as_u64().unwrap();
    execute(&mut session, "layer.fill.set", &json!({"layer": layer, "channel": "roughness", "image": original})).unwrap();
    session.update();
    let width = session.caches[0].size.0;
    let height = session.caches[0].size.1;
    let before_left = session.caches[0].composite.value(Channel::Roughness, width / 4, height / 2)[0];

    let dir = std::env::temp_dir().join(format!("texturecraft-tiled-import-retarget-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let tile_1001 = dir.join("Plane_ao.1001.png");
    let tile_1002 = dir.join("Plane_ao.1002.png");
    image::RgbaImage::from_pixel(16, 16, image::Rgba([30, 30, 30, 255])).save(&tile_1001).unwrap();
    image::RgbaImage::from_pixel(16, 16, image::Rgba([220, 220, 220, 255])).save(&tile_1002).unwrap();

    execute(&mut session, "textureSet.meshMap.import", &json!({"files": [{"path": tile_1001.to_str().unwrap()}, {"path": tile_1002.to_str().unwrap()}]}))
        .unwrap();
    std::fs::remove_dir_all(&dir).ok();

    let LayerKind::Fill(fill) = &session.doc.project.layers[&LayerId(layer)].kind else { panic!("expected fill layer") };
    let Some(Source::ImageTiles { tiles, .. }) = fill.sources.get(&Channel::Roughness) else {
        panic!("tiled replacement must upgrade fill source to ImageTiles: {:?}", fill.sources.get(&Channel::Roughness));
    };
    assert_eq!(tiles.get(&1001).map(String::as_str), Some("Plane_ao.1001.png"));
    assert_eq!(tiles.get(&1002).map(String::as_str), Some("Plane_ao.1002.png"));

    session.update();
    let left = session.caches[0].composite.value(Channel::Roughness, width / 4, height / 2)[0];
    let right = session.caches[0].composite.value(Channel::Roughness, 3 * width / 4, height / 2)[0];
    assert!((left - 30.0 / 255.0).abs() < 0.02, "tile 1001 samples its imported file: {left}");
    assert!((right - 220.0 / 255.0).abs() < 0.02, "tile 1002 samples its imported file: {right}");

    execute(&mut session, "edit.undo", &Value::Null).unwrap();
    assert_eq!(fill_image_name(&session, layer, Channel::Roughness), Some(original.as_str()));
    session.update();
    let restored_left = session.caches[0].composite.value(Channel::Roughness, width / 4, height / 2)[0];
    assert!((restored_left - before_left).abs() < 1e-4, "undo restores original baked fill: got {restored_left}, want {before_left}");
}
