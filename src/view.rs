use glam::{Mat4, Quat, Vec3, Vec4};
use openxr as xr;

// Off-center OpenXR FOVs in a right-handed, -Z forward space. Vulkan depth is 0..1.
fn projection(f: xr::Fovf) -> Mat4 {
    let (l, r, b, t) = (
        f.angle_left.tan(),
        f.angle_right.tan(),
        f.angle_down.tan(),
        f.angle_up.tan(),
    );
    let (w, h) = (r - l, b - t);
    let (near, far) = (0.04, 100.0);
    let z = far / (near - far);
    Mat4::from_cols(
        Vec4::new(2. / w, 0., 0., 0.),
        Vec4::new(0., 2. / h, 0., 0.),
        Vec4::new((r + l) / w, (b + t) / h, z, -1.),
        Vec4::new(0., 0., z * near, 0.),
    )
}

pub fn constants(view: &xr::View, bench: &crate::bench::Bench, encode: bool) -> [f32; 32] {
    let p = view.pose.position;
    let q = view.pose.orientation;
    let q = Quat::from_xyzw(q.x, q.y, q.z, q.w);
    let orientation = if q.length_squared() > 0. {
        q.normalize()
    } else {
        Quat::IDENTITY
    };
    let pose = Mat4::from_rotation_translation(orientation, Vec3::new(p.x, p.y, p.z));
    let mut data = [0.; 32];
    data[..16].copy_from_slice(&(projection(view.fov) * pose.inverse()).to_cols_array());
    data[16..20].copy_from_slice(&[p.x, p.y, p.z, if encode { 1. } else { 0. }]);
    let (turn, model, surface) = bench.pose();
    data[20..24].copy_from_slice(&turn.to_array());
    data[24..28].copy_from_slice(&model);
    data[28..].copy_from_slice(&surface);
    data
}

#[cfg(test)]
mod tests {
    use super::*;
    fn fov() -> xr::Fovf {
        xr::Fovf {
            angle_left: (-0.7_f32).atan(),
            angle_right: 1.2_f32.atan(),
            angle_down: (-0.6_f32).atan(),
            angle_up: 0.9_f32.atan(),
        }
    }
    #[test]
    fn asymmetric_vulkan_frustum() {
        let m = projection(fov());
        let a = m.project_point3(Vec3::new(-0.7, 0.9, -1.0));
        let b = m.project_point3(Vec3::new(1.2, -0.6, -1.0));
        assert!((a.x + 1.).abs() < 1e-5 && (a.y + 1.).abs() < 1e-5);
        assert!((b.x - 1.).abs() < 1e-5 && (b.y - 1.).abs() < 1e-5);
        assert!(m.project_point3(Vec3::new(0., 0., -0.04)).z.abs() < 1e-5);
        assert!((m.project_point3(Vec3::new(0., 0., -100.)).z - 1.).abs() < 1e-5);
    }
    #[test]
    fn stereo_parallax() {
        let screen_x = |x| {
            let mut v = xr::View {
                pose: xr::Posef::IDENTITY,
                fov: fov(),
            };
            v.pose.position.x = x;
            let m = Mat4::from_cols_slice(&constants(&v, &Default::default(), false)[..16]);
            m.project_point3(Vec3::new(0., 0., -1.5)).x
        };
        assert!(screen_x(-0.032) > screen_x(0.032));
    }
}
