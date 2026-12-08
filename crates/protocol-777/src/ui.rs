//! Protocol 777 UI, scoreboard, bossbar, title, effect, and ability encoders.
use crate::{login::Encoder, presence::write_mutf8_nbt};

fn text_packet(packet_id: i32, text: &str) -> Vec<u8> {
    let mut out = Encoder::new(packet_id);
    if write_mutf8_nbt(&mut out, text).is_err() {
        out = Encoder::new(packet_id);
        let _ = write_mutf8_nbt(&mut out, "");
    }
    out.finish()
}

pub fn update_mob_effect(
    entity_id: i32,
    effect_id: i32,
    amplifier: i32,
    duration_ticks: i32,
    flags: u8,
) -> Vec<u8> {
    let mut out = Encoder::new(0x87);
    out.varint(entity_id);
    out.varint(effect_id);
    out.varint(amplifier);
    out.varint(duration_ticks);
    out.byte(flags);
    out.finish()
}

pub fn remove_mob_effect(entity_id: i32, effect_id: i32) -> Vec<u8> {
    let mut out = Encoder::new(0x4f);
    out.varint(entity_id);
    out.varint(effect_id);
    out.finish()
}

pub fn set_objective(name: &str, method: u8, display: &str, render_type: i32) -> Vec<u8> {
    let mut out = Encoder::new(0x6c);
    out.string(name);
    out.byte(method);
    if method == 0 || method == 2 {
        let _ = write_mutf8_nbt(&mut out, display);
        out.varint(render_type);
        out.boolean(false);
    }
    out.finish()
}

pub fn set_display_objective(slot: i32, name: &str) -> Vec<u8> {
    let mut out = Encoder::new(0x64);
    out.varint(slot);
    out.string(name);
    out.finish()
}

pub fn set_score(owner: &str, objective: &str, score: i32, display: Option<&str>) -> Vec<u8> {
    let mut out = Encoder::new(0x70);
    out.string(owner);
    out.string(objective);
    out.varint(score);
    match display {
        Some(text) => {
            out.boolean(true);
            let _ = write_mutf8_nbt(&mut out, text);
        }
        None => out.boolean(false),
    }
    out.boolean(false);
    out.finish()
}

pub fn reset_score(owner: &str, objective: Option<&str>) -> Vec<u8> {
    let mut out = Encoder::new(0x50);
    out.string(owner);
    match objective {
        Some(name) => {
            out.boolean(true);
            out.string(name);
        }
        None => out.boolean(false),
    }
    out.finish()
}

pub fn set_title_text(text: &str) -> Vec<u8> {
    text_packet(0x74, text)
}

pub fn set_subtitle_text(text: &str) -> Vec<u8> {
    text_packet(0x72, text)
}

pub fn set_titles_animation(fade_in: i32, stay: i32, fade_out: i32) -> Vec<u8> {
    let mut out = Encoder::new(0x75);
    out.raw(&fade_in.to_be_bytes());
    out.raw(&stay.to_be_bytes());
    out.raw(&fade_out.to_be_bytes());
    out.finish()
}

pub fn clear_titles(reset_times: bool) -> Vec<u8> {
    let mut out = Encoder::new(0x0e);
    out.boolean(reset_times);
    out.finish()
}

pub fn set_action_bar_text(text: &str) -> Vec<u8> {
    text_packet(0x59, text)
}

pub fn boss_event_add(
    uuid: &[u8; 16],
    name: &str,
    progress: f32,
    color: i32,
    overlay: i32,
    flags: u8,
) -> Vec<u8> {
    let mut out = Encoder::new(0x09);
    out.raw(uuid);
    out.varint(0);
    let _ = write_mutf8_nbt(&mut out, name);
    out.raw(&progress.clamp(0.0, 1.0).to_be_bytes());
    out.varint(color);
    out.varint(overlay);
    out.byte(flags);
    out.finish()
}

pub fn boss_event_remove(uuid: &[u8; 16]) -> Vec<u8> {
    let mut out = Encoder::new(0x09);
    out.raw(uuid);
    out.varint(1);
    out.finish()
}

pub fn boss_event_progress(uuid: &[u8; 16], progress: f32) -> Vec<u8> {
    let mut out = Encoder::new(0x09);
    out.raw(uuid);
    out.varint(2);
    out.raw(&progress.clamp(0.0, 1.0).to_be_bytes());
    out.finish()
}

pub fn boss_event_name(uuid: &[u8; 16], name: &str) -> Vec<u8> {
    let mut out = Encoder::new(0x09);
    out.raw(uuid);
    out.varint(3);
    let _ = write_mutf8_nbt(&mut out, name);
    out.finish()
}

pub fn game_event(event: u8, param: f32) -> Vec<u8> {
    let mut out = Encoder::new(0x27);
    out.byte(event);
    out.raw(&param.to_be_bytes());
    out.finish()
}

pub fn player_abilities(flags: u8, fly_speed: f32, walk_speed: f32) -> Vec<u8> {
    let mut out = Encoder::new(0x41);
    out.byte(flags);
    out.raw(&fly_speed.to_be_bytes());
    out.raw(&walk_speed.to_be_bytes());
    out.finish()
}

pub fn rotate_head(entity_id: i32, yaw_deg: f32) -> Vec<u8> {
    let mut out = Encoder::new(0x55);
    out.varint(entity_id);
    let angle = (f64::from(yaw_deg) * (256.0 / 360.0)).floor() as i32;
    out.byte(angle as u8);
    out.finish()
}
