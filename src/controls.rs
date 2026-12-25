use anyhow::Result;
use glam::{Quat, Vec3};
use log::{info, warn};
use openxr as xr;
type Session = xr::Session<xr::Vulkan>;

use crate::bench::Ray;
pub fn vec(p: xr::Vector3f) -> Vec3 {
    Vec3::new(p.x, p.y, p.z)
}
pub fn rot(q: xr::Quaternionf) -> Quat {
    let q = Quat::from_xyzw(q.x, q.y, q.z, q.w);
    if q.length_squared() > 0. {
        q.normalize()
    } else {
        Quat::IDENTITY
    }
}

struct Side {
    path: xr::Path,
    space: xr::Space,
    tracker: Option<xr::HandTracker>,
    pinched: bool,
}

pub struct Controls {
    sides: [Side; 2],
    aim: xr::Action<xr::Posef>,
    select: xr::Action<bool>,
    set: xr::ActionSet,
    hands: bool,
    enabled: bool,
}

impl Controls {
    pub fn new(s: &Session, hands: bool) -> Result<Self> {
        let x = s.instance();
        let set = x.create_action_set("bench", "Bench", 0)?;
        let users = ["/user/hand/right", "/user/hand/left"];
        let paths = [x.string_to_path(users[0])?, x.string_to_path(users[1])?];
        let aim = set.create_action::<xr::Posef>("aim", "Aim", &paths)?;
        let select = set.create_action::<bool>("select", "Select", &paths)?;
        let ex = x.exts();
        for (profile, trigger, enabled) in [
            ("khr/simple_controller", "select/click", true),
            (
                "bytedance/pico4_controller",
                "trigger/value",
                ex.bd_controller_interaction.is_some(),
            ),
            (
                "bytedance/pico_neo3_controller",
                "trigger/value",
                ex.bd_controller_interaction.is_some(),
            ),
            (
                "bytedance/pico_ultra_controller_bd",
                "trigger/value",
                ex.bd_ultra_controller_interaction.is_some(),
            ),
            (
                "khr/generic_controller",
                "trigger/value",
                ex.khr_generic_controller.is_some(),
            ),
            (
                "ext/hand_interaction_ext",
                "aim_activate_ext/value",
                ex.ext_hand_interaction.is_some(),
            ),
        ] {
            if !enabled {
                continue;
            }
            let mut bindings = Vec::new();
            for u in users {
                bindings.push(xr::Binding::new(
                    &aim,
                    x.string_to_path(&format!("{u}/input/aim/pose"))?,
                ));
                bindings.push(xr::Binding::new(
                    &select,
                    x.string_to_path(&format!("{u}/input/{trigger}"))?,
                ));
            }
            if let Err(e) = x.suggest_interaction_profile_bindings(
                x.string_to_path(&format!("/interaction_profiles/{profile}"))?,
                &bindings,
            ) {
                warn!("Binding {profile}: {e}");
            }
        }
        s.attach_action_sets(&[&set])?;
        let side = |path| -> Result<Side> {
            Ok(Side {
                path,
                space: aim.create_space(s, path, xr::Posef::IDENTITY)?,
                tracker: None,
                pinched: false,
            })
        };
        let sides = [side(paths[0])?, side(paths[1])?];
        Ok(Self {
            sides,
            hands,
            enabled: false,
            aim,
            select,
            set,
        })
    }
    pub fn poll(
        &mut self,
        s: &Session,
        world: &xr::Space,
        time: xr::Time,
        head: Vec3,
        allowed: bool,
    ) -> [Option<Ray>; 2] {
        if self.hands && allowed != self.enabled {
            for (side, hand) in self.sides.iter_mut().zip([xr::Hand::RIGHT, xr::Hand::LEFT]) {
                side.tracker = if allowed {
                    s.create_hand_tracker(hand)
                        .map_err(|e| warn!("Hand {hand:?}: {e}"))
                        .ok()
                } else {
                    None
                };
            }
            self.enabled = allowed;
            info!(
                "Joint trackers active: {:?}",
                self.sides.each_ref().map(|s| s.tracker.is_some())
            );
        }
        if s.sync_actions(&[(&self.set).into()]).is_err() {
            return [None; 2];
        }
        std::array::from_fn(|i| {
            let side = &mut self.sides[i];
            let active = self.aim.is_active(s, side.path).unwrap_or(false);
            let pressed = self
                .select
                .state(s, side.path)
                .is_ok_and(|a| a.is_active && a.current_state);
            let pose = if active {
                side.space.locate(world, time).ok().filter(|p| {
                    p.location_flags.contains(
                        xr::SpaceLocationFlags::ORIENTATION_VALID
                            | xr::SpaceLocationFlags::POSITION_VALID,
                    )
                })
            } else {
                None
            };
            let joints = side
                .tracker
                .as_ref()
                .filter(|_| allowed)
                .and_then(|tracker| world.locate_hand_joints(tracker, time).ok().flatten());
            let tips = joints.and_then(|j| {
                let thumb = j[xr::HandJoint::THUMB_TIP.into_raw() as usize];
                let index = j[xr::HandJoint::INDEX_TIP.into_raw() as usize];
                let ok = xr::SpaceLocationFlags::POSITION_VALID;
                (thumb.location_flags.contains(ok) && index.location_flags.contains(ok))
                    .then(|| (vec(thumb.pose.position), vec(index.pose.position)))
            });
            let mut ray = pose.map(|p| Ray {
                pos: vec(p.pose.position),
                dir: rot(p.pose.orientation) * Vec3::NEG_Z,
                pressed,
                hand: false,
            });
            if let Some((thumb, index)) = tips {
                let pinch = thumb.distance(index) < if side.pinched { 0.038 } else { 0.022 };
                let center = (thumb + index) * 0.5;
                if pinch != side.pinched {
                    info!("Pinch hand={i} active={pinch}");
                }
                side.pinched = pinch;
                let r = ray.get_or_insert(Ray {
                    pos: center,
                    dir: (center - head).normalize_or_zero(),
                    pressed: false,
                    hand: true,
                });
                r.pressed |= pinch;
                r.hand = true;
                if pose.is_some() {
                    crate::bench::reanchor_ray_to_plane(r, center, crate::ui::Z);
                }
            } else {
                side.pinched = false;
            }
            ray
        })
    }
}
