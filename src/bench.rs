use crate::ui::Button;
use glam::{Quat, Vec2, Vec3};

pub const SHAPES: [&str; 4] = ["Sphere", "Gem", "Torus", "Cube"];
pub const MATS: [&str; 5] = ["Chrome", "Glass", "Holo", "Wire", "Matte"];
pub const CULL: [&str; 3] = ["Back", "None", "Front"];
pub const DIST: [f32; 4] = [0.65, 1.25, 2.20, 4.80];
pub const DIAM: [f32; 4] = [0.18, 0.30, 0.52, 1.05];
pub const LOAD: [u32; 4] = [1, 5, 10, 20];
const PRESETS: [[f32; 3]; 5] = [
    [0.94, 0.08, 1.],
    [0.16, 0.05, 0.36],
    [0., 0.2, 1.],
    [0., 0.4, 1.],
    [0., 0.86, 1.],
];

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Action {
    Left(usize),
    Right(usize),
    Shape(usize),
    Material(usize),
    Distance(usize),
    Load(usize),
    Metal(f32),
    Rough(f32),
    Opacity(f32),
    Intensity(f32),
    Scale(f32),
    Spin,
    Ruler,
    Light,
    Cull,
    Mixed,
    Reset,
    Clear,
    Export,
    Hands,
    Sweep,
    Suite,
    Guide(i32),
    Hide,
}

#[derive(Clone, Copy, Debug)]
pub struct Ray {
    pub pos: Vec3,
    pub dir: Vec3,
    pub pressed: bool,
    pub hand: bool,
}
impl Ray {
    fn at(self, z: f32) -> Option<Vec2> {
        if self.dir.z >= -0.01 {
            return None;
        }
        let t = (-z - self.pos.z) / self.dir.z;
        (t > 0.).then_some((self.pos + self.dir * t).truncate())
    }
    pub fn cursor(self) -> Option<Vec2> {
        self.at(crate::ui::Z).map(crate::ui::project)
    }
}

pub fn reanchor_ray_to_plane(ray: &mut Ray, origin: Vec3, plane_z: f32) {
    if ray.dir.z >= -0.01 {
        return;
    }
    let t = (-plane_z - ray.pos.z) / ray.dir.z;
    if t <= 0. {
        return;
    }
    let target = ray.pos + ray.dir * t;
    let dir = (target - origin).normalize_or_zero();
    if dir.length_squared() > 0. {
        ray.pos = origin;
        ray.dir = dir;
    }
}

#[derive(Default)]
pub struct Gestures {
    pub taps: u32,
    pub drags: u32,
    pub scales: u32,
    pub delta: Vec3,
    held: [bool; 2],
    drag: Option<(usize, Vec3, Vec2)>,
    moved: bool,
    pinch: Option<(f32, f32)>,
}

pub struct Bench {
    pub shape: usize,
    pub mat: usize,
    pub distance: usize,
    pub load: usize,
    pub metal: f32,
    pub rough: f32,
    pub opacity: f32,
    pub intensity: f32,
    pub scale: f32,
    pub yaw: f32,
    pub pitch: f32,
    pub spin: bool,
    pub light: bool,
    pub cull: usize,
    pub ruler: bool,
    pub mixed: bool,
    pub left: usize,
    pub right: usize,
    pub guide: usize,
    pub hidden: bool,
    pub gestures: Gestures,
    pub cursor: Option<Vec2>,
    pub input: &'static str,
    pub notice: (&'static str, f32),
    pub allowed: bool,
    pub hands_supported: bool,
    pub source: [bool; 2],
    displayed: [f32; 3],
}
impl Default for Bench {
    fn default() -> Self {
        Self {
            shape: 1,
            mat: 0,
            distance: 1,
            load: 0,
            metal: 0.94,
            rough: 0.08,
            opacity: 1.,
            intensity: 8.5,
            scale: 1.,
            yaw: -0.42,
            pitch: 0.36,
            spin: true,
            light: true,
            cull: 0,
            ruler: true,
            mixed: false,
            left: 0,
            right: 0,
            guide: 0,
            hidden: false,
            gestures: Gestures::default(),
            cursor: None,
            input: "Waiting",
            notice: ("", 0.),
            source: [false; 2],
            allowed: false,
            hands_supported: false,
            displayed: [1.25, 0.30, 1.],
        }
    }
}
impl Bench {
    pub fn diameter(&self) -> f32 {
        let d = DIAM[self.distance] * self.scale;
        if self.load == 0 {
            d
        } else {
            (0.43 * DIST[self.distance]).min(1.7 * d) / LOAD[self.load] as f32
        }
    }
    pub fn fov(&self) -> f32 {
        2. * (self.diameter() * 0.5)
            .atan2(DIST[self.distance])
            .to_degrees()
    }
    pub fn count(&self) -> u32 {
        LOAD[self.load].pow(2)
    }
    pub fn say(&mut self, msg: &'static str) {
        self.notice = (msg, 2.8);
    }
    pub fn tick(&mut self, dt: f32) {
        self.notice.1 = (self.notice.1 - dt).max(0.);
        if self.spin {
            self.yaw = (self.yaw + 0.42 * dt).rem_euclid(std::f32::consts::TAU);
        }
        for (i, target) in [DIST[self.distance], DIAM[self.distance], self.scale]
            .iter()
            .enumerate()
        {
            self.displayed[i] += (*target - self.displayed[i]) * (1. - (-12. * dt).exp());
        }
    }
    pub fn pose(&self) -> (Quat, [f32; 4], [f32; 4]) {
        let [z, d, s] = self.displayed;
        let turn = Quat::from_rotation_y(self.yaw) * Quat::from_rotation_x(self.pitch);
        (
            turn,
            [d * s, z, self.mat as f32, LOAD[self.load] as f32],
            [
                self.metal,
                self.rough,
                self.opacity,
                if self.light {
                    2f32.powf(self.intensity - 8.5)
                } else {
                    0.
                },
            ],
        )
    }
    pub fn action(&mut self, a: Action) {
        use Action::*;
        match a {
            Left(i) => self.left = i,
            Right(i) => self.right = i,
            Shape(i) => self.shape = i,
            Material(i) => {
                self.mat = i;
                [self.metal, self.rough, self.opacity] = PRESETS[i];
            }
            Distance(i) => {
                self.distance = i;
                self.scale = 1.;
            }
            Load(i) => self.load = i,
            Metal(v) => self.metal = (self.metal + v).clamp(0., 1.),
            Rough(v) => self.rough = (self.rough + v).clamp(0., 1.),
            Opacity(v) => self.opacity = (self.opacity + v).clamp(0.05, 1.),
            Intensity(v) => self.intensity = (self.intensity + v).clamp(4., 12.),
            Scale(v) => self.scale = (self.scale + v).clamp(0.5, 2.),
            Spin => self.spin = !self.spin,
            Ruler => self.ruler = !self.ruler,
            Light => self.light = !self.light,
            Cull => self.cull = (self.cull + 1) % 3,
            Mixed => self.mixed = !self.mixed,
            Reset => {
                let (held, allowed, hands_supported) =
                    (self.gestures.held, self.allowed, self.hands_supported);
                *self = Self::default();
                self.gestures.held = held;
                self.allowed = allowed;
                self.hands_supported = hands_supported;
                self.say("Scene reset");
            }
            Clear => {
                self.gestures = Gestures {
                    held: self.gestures.held,
                    ..Default::default()
                };
                self.say("New measurement started");
            }
            Guide(v) => self.guide = (self.guide as i32 + v).rem_euclid(5) as usize,
            Hide => self.hidden = !self.hidden,
            Hands | Export | Sweep | Suite => {}
        }
        log::info!("ACTION {a:?} {}", self.summary());
    }
    pub fn summary(&self) -> String {
        format!(
            "{} {} {:.2}m x{:.2} instances={} cull={} ibl={} mixed={}",
            SHAPES[self.shape],
            MATS[self.mat],
            DIST[self.distance],
            self.scale,
            self.count(),
            CULL[self.cull],
            self.light,
            self.mixed
        )
    }
    pub fn interact(
        &mut self,
        rays: [Option<Ray>; 2],
        buttons: &[Button],
        locked: bool,
    ) -> Option<Action> {
        self.source = rays.map(|r| r.is_some());
        let prev_held = self.gestures.held;
        let active_drag = self
            .gestures
            .drag
            .and_then(|(idx, _, _)| rays[idx].map(|r| (idx, r)));
        let primary = active_drag.or_else(|| {
            rays.iter()
                .enumerate()
                .filter_map(|(i, r)| r.map(|r| (i, r)))
                .find(|&(i, r)| r.pressed && !prev_held[i])
                .or_else(|| {
                    rays.iter()
                        .enumerate()
                        .filter_map(|(i, r)| r.map(|r| (i, r)))
                        .find(|&(_, r)| r.pressed)
                })
                .or_else(|| {
                    rays.iter()
                        .enumerate()
                        .filter_map(|(i, r)| r.map(|r| (i, r)))
                        .next()
                })
        });
        self.cursor = primary.and_then(|(_, r)| r.cursor());
        self.input = match primary {
            Some((_, r)) if r.hand => "Hand",
            Some(_) => "Controller",
            None => "Waiting",
        };
        let z = DIST[self.distance];
        let diameter = self.diameter();
        let radius = diameter * 0.65;
        let g = &mut self.gestures;
        let Some((idx, r)) = primary else {
            g.held = [false; 2];
            g.drag = None;
            g.pinch = None;
            return None;
        };
        if locked {
            g.drag = None;
            g.pinch = None;
            g.held = rays.map(|ray| ray.is_some_and(|x| x.pressed));
            let down = r.pressed && !prev_held[idx];
            return self
                .cursor
                .filter(|_| down)
                .and_then(|v| buttons.iter().rev().find(|b| b.contains(v)))
                .map(|b| b.action);
        }
        if let [Some(a), Some(b)] = rays {
            if a.pressed && b.pressed {
                let span = a.pos.distance(b.pos);
                if span > 0.025 {
                    let (initial, scale) = *g.pinch.get_or_insert((span, self.scale));
                    let next = (scale * span / initial).clamp(0.5, 2.);
                    if (next - self.scale).abs() > 0.002 {
                        g.scales += 1;
                        self.scale = next;
                    }
                }
                g.drag = None;
                g.held = [true, true];
                return None;
            }
        }
        g.pinch = None;
        let pressed = r.pressed && !prev_held[idx];
        g.held = rays.map(|ray| ray.is_some_and(|x| x.pressed));
        if !r.pressed {
            if g.drag.take().is_some() && !g.moved {
                g.taps += 1;
                return Some(Action::Spin);
            }
            return None;
        }
        if pressed {
            if let Some(hit) = self
                .cursor
                .and_then(|v| buttons.iter().rev().find(|b| b.contains(v)))
            {
                return Some(hit.action);
            }
            if let Some(p) = r.at(z) {
                let offset = p - Vec2::new(0., 0.055 * z);
                let hit_grid =
                    self.load > 0 && offset.abs().max_element() < z * 0.325 + diameter * 0.5;
                if offset.length() < radius || hit_grid {
                    g.drag = Some((idx, r.pos, p));
                    g.moved = false;
                    g.delta = Vec3::ZERO;
                }
            }
        }
        if let (Some((drag_idx, pos, last)), Some(p)) = (g.drag, r.at(z)) {
            if drag_idx == idx {
                let delta = p - last;
                if delta.length() > 0.003 * z || g.moved && delta.length() > 0.0005 {
                    g.moved = true;
                    g.drags += 1;
                    g.drag = Some((drag_idx, pos, p));
                    g.delta += Vec3::new(delta.x, delta.y, r.pos.z - pos.z - g.delta.z);
                    self.yaw += delta.x * 4. / z;
                    self.pitch = (self.pitch - delta.y * 4. / z)
                        .clamp(-std::f32::consts::FRAC_PI_4, std::f32::consts::FRAC_PI_4);
                    self.spin = false;
                }
            }
        }
        None
    }
    // Advance to a known, reproducible scene while keeping the active environment and input.
    pub fn set_case(&mut self, i: usize) {
        let (shape, mat, distance, light, cull) = case(i);
        let (mixed, allowed, hands_supported, held) = (
            self.mixed,
            self.allowed,
            self.hands_supported,
            self.gestures.held,
        );
        *self = Self {
            mixed,
            allowed,
            hands_supported,
            shape,
            mat,
            distance,
            light,
            cull,
            ..Self::default()
        };
        self.gestures.held = held;
        [self.metal, self.rough, self.opacity] = PRESETS[mat];
        self.displayed = [DIST[distance], DIAM[distance], 1.];
        log::info!("CASE {} {}", i + 1, self.summary());
    }
    pub fn snippet(&self) -> String {
        let cull = CULL[self.cull].to_uppercase();
        let rgb = ["#D6E4F0", "#38BDF8", "#22D3EE", "#34D399", "#F59E0B"][self.mat];
        let unlit = matches!(self.mat, 2 | 3);
        let ty = if unlit {
            "UnlitMaterial"
        } else {
            "PhysicallyBasedMaterial"
        };
        let blend = if unlit {
            "ADD"
        } else if self.opacity < 1. || self.mat == 1 {
            "TRANSPARENT"
        } else {
            "OPAQUE"
        };
        let mut s=format!("// PICO Spatial SDK 6.3.4 equivalent\n// {}\nval material = {ty}.create(BlendingMode.{blend}).apply {{\n    setBaseColor(Color4.fromSRGBHex(\"{rgb}\"))\n    setCullingMode(MaterialCullingMode.{cull})\n",self.summary());
        if unlit {
            if self.mat == 3 {
                s.push_str("    setPolygonFillMode(PolygonFillMode.LINE)\n");
            }
            s.push_str("    setApplyToneMapping(false)\n");
        } else {
            s += &format!(
                "    setMetallic({:.2}f)\n    setRoughness({:.2}f)\n",
                self.metal, self.rough
            );
            if blend == "TRANSPARENT" {
                s += &format!("    setOpacity({:.2}f)\n", self.opacity);
            }
        }
        if blend != "OPAQUE" {
            s.push_str("    setDepthWrite(false)\n");
        }
        s.push_str("}\n");
        if self.light && !unlit {
            s+=&format!("iblEntity.components.set(ImageBasedLightComponent(ImageBasedLightSource.Single(hdrTex), {:.2}f))\ntargetEntity.components.set(EnvironmentLightingSettingsComponent(0.0f))\ntargetEntity.components.set(ImageBasedLightReceiverComponent(iblEntity))\n",self.intensity);
        } else {
            s.push_str("targetEntity.components.set(EnvironmentLightingSettingsComponent(1.0f))\n");
        }
        s
    }
}

pub const CASES: usize = SHAPES.len() * MATS.len() + DIST.len() + 3;
pub fn case(i: usize) -> (usize, usize, usize, bool, usize) {
    let pairs = SHAPES.len() * MATS.len();
    if i < pairs {
        return (i / MATS.len(), i % MATS.len(), 1, true, 0);
    }
    let j = i - pairs;
    if j < DIST.len() {
        return (2, 0, j, true, 0);
    }
    let k = j - DIST.len();
    (2, 0, 1, k != 0, k)
}
