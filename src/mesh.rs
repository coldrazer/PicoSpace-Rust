use glam::Vec3;
use std::f32::consts::{PI, TAU};

#[derive(Default)]
pub struct Mesh {
    pub vertices: Vec<(Vec3, Vec3)>,
    pub indices: Vec<usize>,
}

impl Mesh {
    fn quad(&mut self, a: usize, b: usize, c: usize, d: usize) {
        self.indices.extend([a, b, c, a, c, d]);
    }

    fn facet(&mut self, a: Vec3, mut b: Vec3, mut c: Vec3) {
        let mut n = (b - a).cross(c - a).normalize();
        if n.dot(a) < 0. {
            std::mem::swap(&mut b, &mut c);
            n = -n;
        }
        for p in [a, b, c] {
            self.indices.push(self.vertices.len());
            self.vertices.push((p, n));
        }
    }
}

fn gem() -> Mesh {
    let mut m = Mesh::default();
    let radial = |i: f32| {
        let (s, c) = (i * TAU / 8.).sin_cos();
        Vec3::new(c, 0., s)
    };
    for i in 0..8 {
        let i = i as f32;
        let mid = radial(i + 0.5) * 0.5;
        let next = radial(i + 1.5) * 0.5;
        for up in [Vec3::Y, Vec3::NEG_Y] {
            let a = radial(i) * 0.37 + up * 0.14;
            let b = radial(i + 1.) * 0.37 + up * 0.14;
            m.facet(up * 0.5, b, a);
            m.facet(a, b, mid);
            m.facet(b, next, mid);
        }
    }
    m
}

fn torus(radius: f32, tube: f32, rows: usize, cols: usize) -> Mesh {
    let mut m = Mesh::default();
    for i in 0..rows {
        let (s, c) = (TAU * i as f32 / rows as f32).sin_cos();
        let radial = Vec3::new(c, 0., s);
        for j in 0..cols {
            let (v, u) = (TAU * j as f32 / cols as f32).sin_cos();
            let n = radial * u + Vec3::Y * v;
            m.vertices.push((radial * radius + n * tube, n));
            let a = i * cols;
            let b = (i + 1) % rows * cols;
            let k = (j + 1) % cols;
            m.quad(a + j, a + k, b + k, b + j);
        }
    }
    m
}

fn sphere() -> Mesh {
    let mut m = Mesh::default();
    let (rings, sectors) = (24, 36);
    for i in 0..=rings {
        let (r, y) = (PI * i as f32 / rings as f32).sin_cos();
        for j in 0..sectors {
            let (s, c) = (TAU * j as f32 / sectors as f32).sin_cos();
            let n = Vec3::new(r * c, y, r * s);
            m.vertices.push((n * 0.5, n));
            if i == rings {
                continue;
            }
            let a = i * sectors + j;
            let d = i * sectors + (j + 1) % sectors;
            if i > 0 {
                m.indices.extend([a, d, d + sectors]);
            }
            if i + 1 < rings {
                m.indices.extend([a, d + sectors, a + sectors]);
            }
        }
    }
    m
}

fn cuboid(x: f32, y: f32, z: f32) -> Mesh {
    let mut m = Mesh::default();
    let half = Vec3::new(x, y, z) * 0.5;
    for (axis, u) in [(Vec3::X, Vec3::Y), (Vec3::Y, Vec3::Z), (Vec3::Z, Vec3::X)] {
        for n in [axis, -axis] {
            let v = n.cross(u);
            let a = m.vertices.len();
            for p in [n - u - v, n + u - v, n + u + v, n - u + v] {
                m.vertices.push((p * half, n));
            }
            m.quad(a, a + 1, a + 2, a + 3);
        }
    }
    m
}

pub fn specimens() -> [Mesh; 4] {
    [
        sphere(),
        gem(),
        torus(0.365, 0.135, 56, 24),
        cuboid(1., 1., 1.),
    ]
}

#[test]
fn outward_winding_matches_normals() {
    for (id, (mesh, count)) in specimens()
        .into_iter()
        .zip([1656, 48, 2688, 12])
        .enumerate()
    {
        assert_eq!(mesh.indices.len(), count * 3);
        for tri in mesh.indices.as_chunks::<3>().0 {
            let [(a, n), (b, _), (c, _)] = [0, 1, 2].map(|i| mesh.vertices[tri[i]]);
            assert!(
                n.is_normalized() && (b - a).cross(c - a).dot(n) > 0.,
                "mesh {id}"
            );
        }
    }
}
