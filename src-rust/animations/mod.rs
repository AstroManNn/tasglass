use std::f32::consts::PI;

/// Физически достоверный демпфированный гармонический осциллятор (Spring).
#[derive(Debug, Clone, Copy)]
pub struct SpringValue {
    pub current: f32,
    pub target: f32,
    pub velocity: f32,
    pub stiffness: f32,
    pub damping: f32,
}

impl SpringValue {
    pub fn new(initial: f32, stiffness: f32, damping: f32) -> Self {
        Self {
            current: initial,
            target: initial,
            velocity: 0.0,
            stiffness,
            damping,
        }
    }

    pub fn set_target(&mut self, target: f32) {
        self.target = target;
    }

    /// Шаг интегрирования Semi-Implicit Euler. Возвращает true, если анимация всё ещё активна.
    pub fn step(&mut self, dt_sec: f32, speed_multiplier: f32, spring_enabled: bool) -> bool {
        let dt = (dt_sec * speed_multiplier.clamp(0.25, 3.0)).clamp(0.0005, 0.05);

        if !spring_enabled {
            let lerp_factor = (dt * 18.0).clamp(0.0, 1.0);
            self.current += (self.target - self.current) * lerp_factor;
            self.velocity = 0.0;
            if (self.target - self.current).abs() < 0.0005 {
                self.current = self.target;
                return false;
            }
            return true;
        }

        let displacement = self.current - self.target;
        let accel = -self.stiffness * displacement - self.damping * self.velocity;
        self.velocity += accel * dt;
        self.current += self.velocity * dt;

        if displacement.abs() < 0.0006 && self.velocity.abs() < 0.002 {
            self.current = self.target;
            self.velocity = 0.0;
            return false;
        }
        true
    }
}

/// Анимация подпрыгивания иконки при запуске приложения (macOS Dock bounce).
#[derive(Debug, Clone, Copy)]
pub struct LaunchBounce {
    pub elapsed: f32,
    pub active: bool,
    pub duration: f32,
}

impl LaunchBounce {
    pub fn idle() -> Self {
        Self {
            elapsed: 0.0,
            active: false,
            duration: 1.15,
        }
    }

    pub fn trigger(&mut self) {
        self.elapsed = 0.0;
        self.active = true;
    }

    /// Возвращает вертикальное смещение вверх в пикселях (0..18).
    pub fn sample(&mut self, dt_sec: f32, speed_multiplier: f32) -> f32 {
        if !self.active {
            return 0.0;
        }
        self.elapsed += dt_sec * speed_multiplier.clamp(0.4, 2.5);
        if self.elapsed >= self.duration {
            self.active = false;
            self.elapsed = 0.0;
            return 0.0;
        }
        let t = self.elapsed / self.duration;
        let envelope = (1.0 - t).powf(1.35);
        let bounce = (t * 2.0 * PI * 2.0).sin().abs();
        16.0 * envelope * bounce
    }
}

#[derive(Debug, Clone)]
pub struct DockIconAnimState {
    pub scale: SpringValue,
    pub lift_y: SpringValue,
    pub launch_bounce: LaunchBounce,
}

impl DockIconAnimState {
    pub fn new() -> Self {
        Self {
            scale: SpringValue::new(1.0, 340.0, 24.0),
            lift_y: SpringValue::new(0.0, 320.0, 23.0),
            launch_bounce: LaunchBounce::idle(),
        }
    }
}

/// Вычисляет кривую увеличения иконок Dock (волна Гаусса как в macOS).
pub fn compute_magnification_targets(
    icon_count: usize,
    cursor_x_px: Option<f32>,
    icon_centers_x: &[f32],
    base_icon_size: f32,
    icon_spacing: f32,
    magnification_intensity: f32,
) -> Vec<(f32, f32)> {
    let mut targets = Vec::with_capacity(icon_count);
    let max_boost = (magnification_intensity.clamp(0.0, 1.0)) * 0.65;
    let influence_radius = (base_icon_size + icon_spacing) * 2.45;

    for i in 0..icon_count {
        if let (Some(cx), Some(&ix)) = (cursor_x_px, icon_centers_x.get(i)) {
            let dist = (cx - ix).abs();
            if dist < influence_radius && max_boost > 0.001 {
                let norm = dist / influence_radius;
                // Плавный косинусно-гауссовый профиль без резких изломов
                let weight = (0.5 * (1.0 + (norm * PI).cos())).powf(1.35);
                let target_scale = 1.0 + max_boost * weight;
                let target_lift = (target_scale - 1.0) * base_icon_size * 0.42;
                targets.push((target_scale, target_lift));
                continue;
            }
        }
        targets.push((1.0, 0.0));
    }

    targets
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spring_converges_to_target() {
        let mut s = SpringValue::new(1.0, 320.0, 24.0);
        s.set_target(1.55);
        for _ in 0..180 {
            s.step(1.0 / 60.0, 1.0, true);
        }
        assert!((s.current - 1.55).abs() < 0.01);
    }

    #[test]
    fn magnification_peaks_at_hovered_icon() {
        let centers = vec![50.0, 110.0, 170.0, 230.0];
        let res = compute_magnification_targets(4, Some(110.0), &centers, 48.0, 12.0, 0.85);
        assert!(res[1].0 > res[0].0);
        assert!(res[1].0 > res[2].0);
        assert!(res[2].0 > res[3].0);
    }
}
