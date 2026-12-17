use bytemuck::{Pod, Zeroable};
use parking_lot::Mutex;
use slint::wgpu_30::wgpu;
use slint::{GraphicsAPI, RenderingState};
use std::sync::Arc;
use std::time::Instant;

#[repr(C)]
#[derive(Copy, Clone, Debug, Pod, Zeroable)]
pub struct GlassUniforms {
    pub resolution: [f32; 2],
    pub cursor_uv: [f32; 2],
    pub accent_rgb: [f32; 3],
    pub corner_radius: f32,
    pub opacity: f32,
    pub blur_intensity: f32,
    pub specular_brightness: f32,
    pub is_dark: f32,
    pub time_sec: f32,
    pub panel_padding: f32,
    pub _pad0: f32,
    pub _pad1: f32,
}

impl Default for GlassUniforms {
    fn default() -> Self {
        Self {
            resolution: [960.0, 84.0],
            cursor_uv: [0.5, 0.5],
            accent_rgb: [0.24, 0.55, 0.98],
            corner_radius: 22.0,
            opacity: 0.62,
            blur_intensity: 0.85,
            specular_brightness: 0.90,
            is_dark: 1.0,
            time_sec: 0.0,
            panel_padding: 6.0,
            _pad0: 0.0,
            _pad1: 0.0,
        }
    }
}

#[derive(Clone)]
pub struct GlassRenderState {
    pub uniforms: Arc<Mutex<GlassUniforms>>,
    pub start_time: Instant,
}

impl GlassRenderState {
    pub fn new(initial: GlassUniforms) -> Self {
        Self {
            uniforms: Arc::new(Mutex::new(initial)),
            start_time: Instant::now(),
        }
    }

    pub fn update_cursor(&self, uv_x: f32, uv_y: f32) {
        let mut guard = self.uniforms.lock();
        guard.cursor_uv = [uv_x.clamp(0.0, 1.0), uv_y.clamp(0.0, 1.0)];
    }

    pub fn update_appearance(
        &self,
        opacity: f32,
        blur_intensity: f32,
        specular_brightness: f32,
        accent_rgb: [f32; 3],
        is_dark: bool,
        corner_radius: f32,
    ) {
        let mut guard = self.uniforms.lock();
        guard.opacity = opacity;
        guard.blur_intensity = blur_intensity;
        guard.specular_brightness = specular_brightness;
        guard.accent_rgb = accent_rgb;
        guard.is_dark = if is_dark { 1.0 } else { 0.0 };
        guard.corner_radius = corner_radius;
    }
}

struct WgpuGlassPipeline {
    pipeline: wgpu::RenderPipeline,
    uniform_buffer: wgpu::Buffer,
    bind_group: wgpu::BindGroup,
    format: wgpu::TextureFormat,
}

impl WgpuGlassPipeline {
    fn new(device: &wgpu::Device, format: wgpu::TextureFormat) -> Self {
        let shader_src = include_str!("../../shaders/liquid_glass.wgsl");
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("LiquidGlassWGSL"),
            source: wgpu::ShaderSource::Wgsl(shader_src.into()),
        });

        let uniform_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("LiquidGlassUniforms"),
            size: std::mem::size_of::<GlassUniforms>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let bind_group_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("LiquidGlassBindGroupLayout"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });

        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("LiquidGlassBindGroup"),
            layout: &bind_group_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: uniform_buffer.as_entire_binding(),
            }],
        });

        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("LiquidGlassPipelineLayout"),
            bind_group_layouts: &[&bind_group_layout],
            push_constant_ranges: &[],
        });

        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("LiquidGlassPipeline"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                buffers: &[],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_main"),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
            cache: None,
        });

        Self {
            pipeline,
            uniform_buffer,
            bind_group,
            format,
        }
    }
}

/// Подключает кастомный WGPU Liquid Glass рендер к Slint окну в фазе BeforeRendering.
pub fn attach_wgpu_glass_underlay(
    window: &slint::Window,
    state: GlassRenderState,
) -> anyhow::Result<()> {
    let pipeline_holder: Arc<Mutex<Option<WgpuGlassPipeline>>> = Arc::new(Mutex::new(None));

    window
        .set_rendering_notifier(move |rendering_state, graphics_api| {
            match (rendering_state, graphics_api) {
                (
                    RenderingState::BeforeRendering,
                    GraphicsAPI::WGPU30 {
                        device,
                        queue,
                        surface_configuration,
                        target_view,
                        ..
                    },
                ) => {
                    let mut holder = pipeline_holder.lock();
                    let needs_rebuild = match holder.as_ref() {
                        Some(p) => p.format != surface_configuration.format,
                        None => true,
                    };
                    if needs_rebuild {
                        *holder = Some(WgpuGlassPipeline::new(
                            device,
                            surface_configuration.format,
                        ));
                    }

                    if let Some(glass) = holder.as_ref() {
                        let mut uniforms = *state.uniforms.lock();
                        uniforms.resolution = [
                            surface_configuration.width.max(1) as f32,
                            surface_configuration.height.max(1) as f32,
                        ];
                        uniforms.time_sec = state.start_time.elapsed().as_secs_f32();
                        queue.write_buffer(
                            &glass.uniform_buffer,
                            0,
                            bytemuck::bytes_of(&uniforms),
                        );

                        let mut encoder =
                            device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
                                label: Some("LiquidGlassUnderlayEncoder"),
                            });

                        {
                            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                                label: Some("LiquidGlassUnderlayPass"),
                                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                                    view: target_view,
                                    resolve_target: None,
                                    ops: wgpu::Operations {
                                        load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                                        store: wgpu::StoreOp::Store,
                                    },
                                })],
                                depth_stencil_attachment: None,
                                timestamp_writes: None,
                                occlusion_query_index: None,
                            });
                            pass.set_pipeline(&glass.pipeline);
                            pass.set_bind_group(0, &glass.bind_group, &[]);
                            pass.draw(0..3, 0..1);
                        }

                        queue.submit(std::iter::once(encoder.finish()));
                    }
                }
                (RenderingState::RenderingTeardown, _) => {
                    *pipeline_holder.lock() = None;
                }
                _ => {}
            }
        })
        .map_err(|e| anyhow::anyhow!("Ошибка регистрации WGPU rendering notifier: {e:?}"))
}

/// Применяет нативный Windows 11 Acrylic/Mica backdrop и прозрачную клиентскую область DWM.
pub fn configure_native_glass_window(window: &slint::Window, is_dark: bool, acrylic: bool) {
    #[cfg(target_os = "windows")]
    {
        use raw_window_handle::{HasWindowHandle, RawWindowHandle};
        use windows::Win32::Foundation::{BOOL, HWND};
        use windows::Win32::Graphics::Dwm::{
            DwmExtendFrameIntoClientArea, DwmSetWindowAttribute, DWMWA_SYSTEMBACKDROP_TYPE,
            DWMWA_USE_IMMERSIVE_DARK_MODE, DWMWA_WINDOW_CORNER_PREFERENCE, DWMSBT_MAINWINDOW,
            DWMSBT_TRANSIENTWINDOW, DWMWCP_ROUND,
        };
        use windows::Win32::UI::Controls::MARGINS;

        if let Ok(handle) = window.window_handle() {
            if let RawWindowHandle::Win32(win32) = handle.as_raw() {
                let hwnd = HWND(win32.hwnd.get() as _);
                unsafe {
                    let margins = MARGINS {
                        cxLeftWidth: -1,
                        cxRightWidth: -1,
                        cyTopHeight: -1,
                        cyBottomHeight: -1,
                    };
                    let _ = DwmExtendFrameIntoClientArea(hwnd, &margins);

                    let dark_mode: BOOL = BOOL::from(is_dark);
                    let _ = DwmSetWindowAttribute(
                        hwnd,
                        DWMWA_USE_IMMERSIVE_DARK_MODE,
                        &dark_mode as *const _ as *const _,
                        std::mem::size_of::<BOOL>() as u32,
                    );

                    let corner_pref = DWMWCP_ROUND.0 as u32;
                    let _ = DwmSetWindowAttribute(
                        hwnd,
                        DWMWA_WINDOW_CORNER_PREFERENCE,
                        &corner_pref as *const _ as *const _,
                        std::mem::size_of::<u32>() as u32,
                    );

                    let backdrop = if acrylic {
                        DWMSBT_TRANSIENTWINDOW.0 as u32
                    } else {
                        DWMSBT_MAINWINDOW.0 as u32
                    };
                    let _ = DwmSetWindowAttribute(
                        hwnd,
                        DWMWA_SYSTEMBACKDROP_TYPE,
                        &backdrop as *const _ as *const _,
                        std::mem::size_of::<u32>() as u32,
                    );
                }
            }
        }
    }

    #[cfg(not(target_os = "windows"))]
    {
        let _ = (window, is_dark, acrylic);
    }
}
