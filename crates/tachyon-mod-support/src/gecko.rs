//! Numeric GeckoLib 4 animation tracks from local `.animation.json` files.
//! Values stay in the source bone's local space (position in pixels, rotation
//! in degrees, scale as a multiplier). Binding a rig and blending are separate.

use serde::Deserialize;
use serde_json::Value;
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Transform {
    pub position: [f64; 3],
    pub rotation: [f64; 3],
    pub scale: [f64; 3],
}

#[derive(Debug)]
pub struct Clip {
    duration: f64,
    repeating: bool,
    bones: BTreeMap<String, Bone>,
}

#[derive(Debug, Default)]
struct Bone {
    position: Track,
    rotation: Track,
    scale: Track,
}

#[derive(Debug, Default)]
struct Track(Vec<(f64, [f64; 3])>);

impl Clip {
    pub fn bone_names(&self) -> impl Iterator<Item = &str> {
        self.bones.keys().map(String::as_str)
    }

    pub fn duration(&self) -> f64 {
        self.duration
    }

    /// One-shot clips hold the final pose. Invalid elapsed times and unbound
    /// bones return None. The render loop needs no allocations or JSON reads.
    pub fn sample(&self, bone: &str, seconds: f64) -> Option<Transform> {
        if !seconds.is_finite() || seconds < 0.0 {
            return None;
        }
        let bone = self.bones.get(bone)?;
        let t = if self.repeating && self.duration > 0.0 {
            seconds % self.duration
        } else {
            seconds.min(self.duration)
        };
        Some(Transform {
            position: bone.position.at(t, [0.0; 3]),
            rotation: bone.rotation.at(t, [0.0; 3]),
            scale: bone.scale.at(t, [1.0; 3]),
        })
    }
}

impl Track {
    fn at(&self, time: f64, default: [f64; 3]) -> [f64; 3] {
        let end = self.0.partition_point(|(t, _)| *t <= time);
        if end == 0 {
            return self.0.first().map_or(default, |(_, v)| *v);
        }
        let (start, a) = self.0[end - 1];
        let Some(&(finish, b)) = self.0.get(end) else {
            return a;
        };
        let progress = (time - start) / (finish - start);
        std::array::from_fn(|i| a[i] + progress * (b[i] - a[i]))
    }

    fn parse(value: &Value) -> Result<Self, String> {
        if value.is_array() || value.get("vector").is_some() {
            return Ok(Self(vec![(0.0, vector(value)?)]));
        }
        let keys = value
            .as_object()
            .filter(|o| !o.is_empty())
            .ok_or("expected a numeric vector or timed keys, expressions are unsupported")?;
        let mut frames = Vec::with_capacity(keys.len());
        for (key, frame) in keys {
            let time = key
                .parse::<f64>()
                .ok()
                .filter(|t| t.is_finite() && *t >= 0.0)
                .ok_or_else(|| format!("invalid time or unsupported track field {key}"))?;
            frames.push((time, vector(frame).map_err(|e| format!("at {key}s: {e}"))?));
        }
        frames.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
        if frames.windows(2).any(|pair| pair[0].0 == pair[1].0) {
            return Err("duplicate key time".into());
        }
        Ok(Self(frames))
    }
}

fn vector(mut value: &Value) -> Result<[f64; 3], String> {
    if let Some(fields) = value.as_object() {
        for (key, mode) in fields {
            match key.as_str() {
                "vector" => (),
                "easing" | "lerp_mode" if mode == "linear" => (),
                _ => return Err(format!("unsupported keyframe field or interpolation {key}")),
            }
        }
        value = fields.get("vector").ok_or("missing vector")?;
    }
    let coords = value
        .as_array()
        .filter(|a| a.len() == 3)
        .ok_or("expected three axes")?;
    let mut out = [0.0; 3];
    for (axis, n) in out.iter_mut().zip(coords) {
        *axis = n
            .as_f64()
            .filter(|x| x.abs() <= f32::MAX as f64)
            .ok_or("expected finite numeric axes, expressions are unsupported")?;
    }
    Ok(out)
}

#[derive(Deserialize)]
struct File {
    format_version: String,
    geckolib_format_version: Option<u8>,
    animations: BTreeMap<String, RawClip>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawClip {
    #[serde(default, rename = "loop")]
    repeating: bool,
    animation_length: Option<f64>,
    #[serde(default)]
    bones: BTreeMap<String, BTreeMap<String, Value>>,
}

/// Parse one 1.8.0 animation document. No-op clips are legitimate in this
/// pack. Unsupported expressions, events or interpolation reject the file
/// instead of quietly substituting a different pose.
pub fn parse_animations(bytes: &[u8]) -> Result<BTreeMap<String, Clip>, String> {
    if bytes.len() > 4 * 1024 * 1024 {
        return Err("animation document exceeds 4 MiB".into());
    }
    let file: File = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
    if file.format_version != "1.8.0" || !matches!(file.geckolib_format_version, None | Some(2)) {
        return Err("unsupported animation format version".into());
    }
    let mut clips = BTreeMap::new();
    for (name, raw) in file.animations {
        let mut last_key = 0.0_f64;
        let mut bones = BTreeMap::new();
        for (id, fields) in raw.bones {
            let mut bone = Bone::default();
            for (channel, value) in fields {
                let target = match channel.as_str() {
                    "rotation" => &mut bone.rotation,
                    "position" => &mut bone.position,
                    "scale" => &mut bone.scale,
                    _ => return Err(format!("{name}/{id}: unsupported channel {channel}")),
                };
                *target =
                    Track::parse(&value).map_err(|e| format!("{name}/{id}/{channel}: {e}"))?;
                if let Some(&(time, _)) = target.0.last() {
                    last_key = last_key.max(time);
                }
            }
            bones.insert(id, bone);
        }
        let duration = raw.animation_length.unwrap_or(last_key);
        if !duration.is_finite() || duration < last_key {
            return Err(format!("{name}: invalid length or key past animation end"));
        }
        clips.insert(
            name,
            Clip {
                duration,
                repeating: raw.repeating,
                bones,
            },
        );
    }
    Ok(clips)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wraps_at_clip_length_and_interpolates_numeric_times_without_shortening_spins() {
        let clips = parse_animations(
            br#"{
            "format_version":"1.8.0", "geckolib_format_version":2,
            "animations":{"spin":{"loop":true,"animation_length":12,"bones":{
                "axle":{"rotation":{"10.0":{"vector":[0,720,0]},"2":[0,0,0]},
                        "position":{"vector":[1,0,2]}}
            }}}
        }"#,
        )
        .unwrap();
        let clip = &clips["spin"];
        let pose = clip.sample("axle", 18.0).unwrap();
        assert_eq!(pose.rotation, [0., 360., 0.]);
        assert_eq!(pose.position, [1., 0., 2.]);
        assert_eq!(pose.scale, [1.; 3]);
        assert_eq!(clip.sample("axle", 11.0).unwrap().rotation[1], 720.);
        assert_eq!(clip.sample("axle", 12.0).unwrap().rotation[1], 0.);
        assert_eq!(clip.sample("axle", f64::NAN), None);
        assert_eq!(clip.sample("missing", 0.0), None);
    }

    #[test]
    fn handles_static_off_and_non_looping_clips_without_explicit_lengths() {
        let clips = parse_animations(
            br#"{
            "format_version":"1.8.0", "animations":{
                "off":{"loop":true},
                "static":{"loop":true,"bones":{"arm":{"scale":[1,2,1]}}},
                "reach":{"bones":{"arm":{"position":{"0":[0,0,0],"0.5":[0,4,0]}}}}
            }
        }"#,
        )
        .unwrap();
        assert_eq!(clips["off"].bone_names().count(), 0);
        assert_eq!(
            clips["static"].sample("arm", 1.5).unwrap().scale,
            [1., 2., 1.]
        );
        assert_eq!(clips["reach"].duration(), 0.5);
        assert_eq!(
            clips["reach"].sample("arm", 9.).unwrap().position,
            [0., 4., 0.]
        );
    }

    #[test]
    fn rejects_unsupported_or_ambiguous_animation_data_with_bone_context() {
        for track in [
            r#"{"0":{"easing":"easeOutQuad","vector":[0,0,0]}}"#,
            r#"{"0":["query.anim_time",0,0]}"#,
            r#"{"NaN":[0,0,0]}"#,
            r#"{"0":[1,1,1],"0.0":[2,2,2]}"#,
            r#"{"0":[0,1]}"#,
        ] {
            let data = format!(
                r#"{{"format_version":"1.8.0","animations":{{"bad":{{"bones":{{"arm":{{"rotation":{track}}}}}}}}}}}"#
            );
            let error = parse_animations(data.as_bytes()).unwrap_err();
            assert!(error.contains("bad/arm/rotation"), "{error}");
        }
    }
}
