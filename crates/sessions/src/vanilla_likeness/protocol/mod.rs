//! Protocol correctness: join sequence, packet contents and state
//! transitions. Sources: `server/players/PlayerList.placeNewPlayer`,
//! `server/network/ServerGamePacketListenerImpl`, packet codecs under
//! `network/protocol/**`.
mod air_effects;
mod differential;
mod handshake;
mod join;
mod lifecycle_configuration;
mod lifecycle_play_entry;
mod lifecycle_preplay;
mod packet_book_chat;
mod packet_bundle;
mod packet_cursor;
mod packet_gamemode;
mod packet_hurt;
mod packet_map_itemframe;
mod packet_map_tablist;
mod packet_sb_abilities;
mod packet_sb_adv_mode;
mod packet_sb_cookie;
mod packet_sb_direction_wrap;
mod packet_sb_ignore_paths;
mod packet_sb_ignore_paths_ext;
mod packet_sb_nonarena_action_bare_close;
mod packet_sb_ping;
mod packet_sb_player_action_face;
mod packet_sb_signed_command;
mod packet_sign_editor;
mod saved_position;
mod state_transitions;
mod stock_reference;

mod stock_diagnostics;

mod statistics;
