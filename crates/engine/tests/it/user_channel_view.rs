use serde_json::{Value, json};
use texturecraft_engine::core::Channel;
use texturecraft_engine::geom::primitives;
use texturecraft_engine::{Session, ViewMode, execute};

fn plane_session() -> Session {
    let mut s = Session::new_project("t", primitives::plane(2.0, 1), "builtin:plane", None, 128).unwrap();
    s.update();
    s
}

#[test]
fn viewport_channels_and_view_command_accept_present_user_channels() {
    let mut s = plane_session();
    let before: Vec<Channel> = s.doc.project.texture_set(0).unwrap().viewport_channels().collect();
    assert!(!before.contains(&Channel::User0));

    let rejected = execute(&mut s, "viewport.view", &json!({"mode": "user0"}));
    assert!(rejected.is_err(), "User0 is absent from the active texture set");
    assert_eq!(s.view, ViewMode::Material);

    execute(&mut s, "textureSet.channel.add", &json!({"channel": "user0"})).unwrap();
    let after: Vec<Channel> = s.doc.project.texture_set(0).unwrap().viewport_channels().collect();
    assert_eq!(after.last(), Some(&Channel::User0));
    assert_eq!(&after[..before.len()], before.as_slice());

    execute(&mut s, "viewport.view", &json!({"mode": "user0"})).unwrap();
    assert_eq!(s.view, ViewMode::Channel(Channel::User0));

    // Removing the viewed unshaded channel returns to the lit material view
    execute(&mut s, "textureSet.channel.remove", &json!({"channel": "user0"})).unwrap();
    assert_eq!(s.view, ViewMode::Material);
}

#[test]
fn removing_the_viewed_channel_from_the_active_set_returns_to_the_material_view() {
    let mut s = plane_session();
    let second = s.doc.project.texture_sets[0].clone();
    s.doc.project.texture_sets.push(second);
    s.update();
    for ts in [0, 1] {
        execute(&mut s, "textureSet.channel.add", &json!({"ts": ts, "channel": "user0"})).unwrap();
    }
    execute(&mut s, "viewport.view", &json!({"mode": "user0"})).unwrap();

    // The other set still has User0, but the view shows the active set's composite
    execute(&mut s, "textureSet.channel.remove", &json!({"ts": 0, "channel": "user0"})).unwrap();
    assert_eq!(s.ts(), 0);
    assert_eq!(s.view, ViewMode::Material);
}

#[test]
fn user_channel_view_rgba_shows_painted_values_and_updates_on_undo() {
    let mut s = plane_session();
    execute(&mut s, "textureSet.channel.add", &json!({"channel": "user0"})).unwrap();
    execute(&mut s, "viewport.view", &json!({"mode": "user0"})).unwrap();
    s.update();

    let unpainted = s.channel_view_rgba(0, Channel::User0, (128, 128)).unwrap();
    let center = (64 * 128 + 64) * 4;
    assert_eq!(&unpainted[center..center + 4], &[0, 0, 0, 255], "default User0 is black");

    execute(&mut s, "tool.material", &json!({"channel": "user0", "solo": true, "value": 0.8})).unwrap();
    execute(&mut s, "tool.brush", &json!({"size": 40, "hardness": 100, "flow": 100})).unwrap();
    execute(&mut s, "tool.strokeUv", &json!({"points": [[0.5, 0.5]]})).unwrap();
    s.update();

    let painted = s.channel_view_rgba(0, Channel::User0, (128, 128)).unwrap();
    assert!(
        painted[center] > 180 && painted[center] == painted[center + 1] && painted[center + 1] == painted[center + 2],
        "painted gray: {:?}",
        &painted[center..center + 4]
    );
    assert_eq!(painted[center + 3], 255);
    assert_eq!(&painted[0..4], &[0, 0, 0, 255], "unpainted corner stays black");

    // Undo restores the unpainted channel view
    execute(&mut s, "edit.undo", &Value::Null).unwrap();
    s.update();
    let undone = s.channel_view_rgba(0, Channel::User0, (128, 128)).unwrap();
    assert_eq!(&undone[center..center + 4], &[0, 0, 0, 255]);

    // Invalid or oversized extents fail cleanly without allocating
    assert!(s.channel_view_rgba(0, Channel::User0, (0, 128)).is_none());
    assert!(s.channel_view_rgba(0, Channel::User0, (u32::MAX, 1)).is_none());
    assert!(s.channel_view_rgba(99, Channel::User0, (64, 64)).is_none());
}

#[test]
fn unshaded_color_and_signed_channels_encode_as_display_views() {
    let mut s = plane_session();
    execute(&mut s, "textureSet.channels", &json!({"add": ["diffuse", "displacement"]})).unwrap();
    execute(&mut s, "layer.add.fill", &json!({})).unwrap();
    execute(&mut s, "layer.fill.set", &json!({"channel": "diffuse", "color": [0.25, 0.0, 1.0]})).unwrap();
    s.update();

    // Linear 0.25 encodes above mid-gray in sRGB (~137), matching BaseColor display
    let diffuse = s.channel_view_rgba(0, Channel::Diffuse, (64, 64)).unwrap();
    let mid = (32 * 64 + 32) * 4;
    assert!(diffuse[mid] > 120 && diffuse[mid + 1] == 0 && diffuse[mid + 2] == 255, "sRGB diffuse: {:?}", &diffuse[mid..mid + 4]);

    // Signed displacement 0 maps to mid-gray (~128), matching the Height channel view
    let displacement = s.channel_view_rgba(0, Channel::Displacement, (64, 64)).unwrap();
    assert!(displacement[mid].abs_diff(128) <= 1, "zero displacement is mid-gray: {:?}", &displacement[mid..mid + 4]);
}
