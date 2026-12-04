//! What a channel row in Texture Set Settings asks for once it has drawn

use texturecraft_engine::core::ChannelFormat;

/// Action emitted by a single channel row in Texture Set Settings
pub(crate) enum ChannelRowAction {
    Format(ChannelFormat),
    Rename(String),
    ResetName,
    Remove,
}
