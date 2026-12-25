//! Vulkan objects are scoped to a single OpenXR session. Renderer must drop
//! before the swapchain, and the session before Gpu. Only android_main submits.
use anyhow::{ensure, Context, Result};
use ash::{vk, vk::Handle};
use log::info;
use openxr as xr;
use std::io::Cursor;

struct Instance {
    _entry: ash::Entry,
    vk: ash::Instance,
}
impl Drop for Instance {
    fn drop(&mut self) {
        unsafe {
            self.vk.destroy_instance(None);
        }
    }
}

pub struct Gpu {
    instance: Instance,
    phys: vk::PhysicalDevice,
    device: ash::Device,
    family: u32,
    queue: vk::Queue,
    stamp_bits: u32,
    stamp_ns: f32,
}
impl Drop for Gpu {
    fn drop(&mut self) {
        unsafe {
            self.device.destroy_device(None);
        }
    }
}

impl Gpu {
    pub fn new(x: &xr::Instance, system: xr::SystemId) -> Result<Self> {
        let limits = x.graphics_requirements::<xr::Vulkan>(system)?;
        info!("XR graphics requirements {limits:?}");
        ensure!(
            limits.min_api_version_supported <= xr::Version::new(1, 1, 0)
                && limits.max_api_version_supported >= xr::Version::new(1, 1, 0),
            "Unsupported Vulkan requirements"
        );
        // The Khronos loader and ash use ABI-compatible opaque instance handles.
        unsafe {
            let entry = ash::Entry::load()?;
            let get_proc = std::mem::transmute::<
                vk::PFN_vkGetInstanceProcAddr,
                xr::sys::platform::VkGetInstanceProcAddr,
            >(entry.static_fn().get_instance_proc_addr);
            let app = vk::ApplicationInfo::default()
                .application_name(c"Spatial Bench Native")
                .api_version(vk::API_VERSION_1_1);
            let ci = vk::InstanceCreateInfo::default().application_info(&app);
            let raw = x
                .create_vulkan_instance(system, get_proc, std::ptr::from_ref(&ci).cast())?
                .map_err(vk::Result::from_raw)?;
            let instance = Instance {
                vk: ash::Instance::load(entry.static_fn(), vk::Instance::from_raw(raw as _)),
                _entry: entry,
            };
            let phys = vk::PhysicalDevice::from_raw(
                x.vulkan_graphics_device(system, instance.vk.handle().as_raw() as _)? as _,
            );
            let props = instance.vk.get_physical_device_properties(phys);
            ensure!(
                props.api_version >= vk::API_VERSION_1_1,
                "Vulkan 1.1 required"
            );
            let families = instance
                .vk
                .get_physical_device_queue_family_properties(phys);
            let family = families
                .iter()
                .position(|p| p.queue_flags.contains(vk::QueueFlags::GRAPHICS))
                .context("No graphics queue")? as u32;
            let stamp_bits = families[family as usize].timestamp_valid_bits;
            let stamp_ns = props.limits.timestamp_period;
            info!(
                "GPU {:?} Vulkan {}.{} timestamp_bits={stamp_bits} ns_per_tick={stamp_ns}",
                props.device_name_as_c_str()?,
                vk::api_version_major(props.api_version),
                vk::api_version_minor(props.api_version)
            );
            let queues = [vk::DeviceQueueCreateInfo::default()
                .queue_family_index(family)
                .queue_priorities(&[1.])];
            let ci = vk::DeviceCreateInfo::default().queue_create_infos(&queues);
            let raw = x
                .create_vulkan_device(
                    system,
                    get_proc,
                    phys.as_raw() as _,
                    std::ptr::from_ref(&ci).cast(),
                )?
                .map_err(vk::Result::from_raw)?;
            let device = ash::Device::load(instance.vk.fp_v1_0(), vk::Device::from_raw(raw as _));
            let queue = device.get_device_queue(family, 0);
            Ok(Self {
                instance,
                phys,
                device,
                family,
                queue,
                stamp_bits,
                stamp_ns,
            })
        }
    }

    pub fn binding(&self) -> xr::vulkan::SessionCreateInfo {
        xr::vulkan::SessionCreateInfo {
            instance: self.instance.vk.handle().as_raw() as _,
            physical_device: self.phys.as_raw() as _,
            device: self.device.handle().as_raw() as _,
            queue_family_index: self.family,
            queue_index: 0,
        }
    }
}

#[path = "resources.rs"]
mod resources;
use crate::{
    bench::Bench,
    ui::{Ui, Vertex},
};
use resources::{Atlas, Buffer, Image};

fn bytes(vertices: &[Vertex]) -> &[u8] {
    // Vertex is repr(C) and contains only 10 adjacent f32 values.
    unsafe { std::slice::from_raw_parts(vertices.as_ptr().cast(), std::mem::size_of_val(vertices)) }
}

// Host-coherent per-image storage. Two camera blocks and three
// VkDrawIndirectCommand records shared between eyes.
const EYE_STRIDE: usize = 256;
const DRAWS: usize = 2 * EYE_STRIDE;
const FRAME_BYTES: usize = DRAWS + 3 * 16;
pub struct Renderer<'a> {
    gpu: &'a Gpu,
    area: vk::Rect2D,
    pass: vk::RenderPass,
    layout: vk::PipelineLayout,
    pipelines: Vec<vk::Pipeline>,
    atlas: Atlas<'a>,
    depth: Image<'a>,
    models: Buffer<'a>,
    ranges: Vec<(u32, u32)>,
    panels: Vec<Buffer<'a>>,
    shaders: Vec<vk::ShaderModule>,
    views: Vec<vk::ImageView>,
    targets: Vec<vk::Framebuffer>,
    pool: vk::CommandPool,
    commands: Vec<vk::CommandBuffer>,
    fences: Vec<vk::Fence>,
    timestamps: vk::QueryPool,
    pending: Vec<bool>,
    previous: Option<usize>,
    completed: Vec<Option<f64>>,
    recorded: Vec<Option<usize>>,
    frames: Vec<Buffer<'a>>,
    uploaded: Vec<Option<u64>>,
    encode: bool,
}
impl Drop for Renderer<'_> {
    fn drop(&mut self) {
        let d = &self.gpu.device;
        // Null handles are valid for vkDestroy*. This also unwinds partial setup.
        unsafe {
            let _ = d.device_wait_idle();
            d.destroy_command_pool(self.pool, None);
            for &f in &self.fences {
                d.destroy_fence(f, None);
            }
            d.destroy_query_pool(self.timestamps, None);
            for &fb in &self.targets {
                d.destroy_framebuffer(fb, None);
            }
            for &v in &self.views {
                d.destroy_image_view(v, None);
            }
            for &p in &self.pipelines {
                d.destroy_pipeline(p, None);
            }
            for &s in &self.shaders {
                d.destroy_shader_module(s, None);
            }
            d.destroy_pipeline_layout(self.layout, None);
            d.destroy_render_pass(self.pass, None);
        }
    }
}

impl<'a> Renderer<'a> {
    pub fn new(
        gpu: &'a Gpu,
        extent: vk::Extent2D,
        format: vk::Format,
        images: &[u64],
    ) -> Result<Self> {
        ensure!(!images.is_empty(), "Empty swapchain");
        let depth_format = [
            vk::Format::D32_SFLOAT,
            vk::Format::D24_UNORM_S8_UINT,
            vk::Format::D16_UNORM,
        ]
        .into_iter()
        .find(|&fmt| {
            let props = unsafe {
                gpu.instance
                    .vk
                    .get_physical_device_format_properties(gpu.phys, fmt)
            };
            props
                .optimal_tiling_features
                .contains(vk::FormatFeatureFlags::DEPTH_STENCIL_ATTACHMENT)
        })
        .unwrap_or(vk::Format::D16_UNORM);
        let mut vertices = vec![];
        let mut ranges = vec![];
        for mesh in crate::mesh::specimens() {
            let start = vertices.len() as u32;
            for (i, &index) in mesh.indices.iter().enumerate() {
                let (p, n) = mesh.vertices[index];
                vertices.push(Vertex {
                    pos: p.to_array(),
                    attr: n.to_array(),
                    data: [f32::from(i % 3 == 0), f32::from(i % 3 == 1), 1., 1.],
                });
            }
            ranges.push((start, mesh.indices.len() as u32));
        }
        let mut models = Buffer::new(
            gpu,
            bytes(&vertices).len(),
            vk::BufferUsageFlags::VERTEX_BUFFER,
        )?;
        models.write(bytes(&vertices))?;
        let mut frames = Vec::with_capacity(images.len());
        for _ in images {
            frames.push(Buffer::new(
                gpu,
                FRAME_BYTES,
                vk::BufferUsageFlags::UNIFORM_BUFFER | vk::BufferUsageFlags::INDIRECT_BUFFER,
            )?);
        }
        let mut r = Self {
            gpu,
            area: vk::Rect2D::default().extent(extent),
            pass: vk::RenderPass::null(),
            layout: vk::PipelineLayout::null(),
            pipelines: vec![],
            panels: vec![],
            models,
            ranges,
            atlas: Atlas::new(gpu, &frames)?,
            frames,
            depth: Image::new(gpu, extent, Some(depth_format))?,
            shaders: vec![],
            views: vec![],
            targets: vec![],
            pool: vk::CommandPool::null(),
            commands: vec![],
            fences: vec![],
            timestamps: vk::QueryPool::null(),
            pending: vec![false; images.len()],
            previous: None,
            completed: vec![None; images.len()],
            recorded: vec![None; images.len()],
            uploaded: vec![None; images.len()],
            encode: matches!(
                format,
                vk::Format::R8G8B8A8_UNORM | vk::Format::B8G8R8A8_UNORM
            ),
        };
        // Each runtime-owned array image has one layer for each eye. Framebuffers
        // reference only a single layer, so we don't require Vulkan multiview.
        unsafe {
            let d = &gpu.device;
            let attachment = [
                vk::AttachmentDescription::default()
                    .format(format)
                    .samples(vk::SampleCountFlags::TYPE_1)
                    .load_op(vk::AttachmentLoadOp::CLEAR)
                    .store_op(vk::AttachmentStoreOp::STORE)
                    .initial_layout(vk::ImageLayout::UNDEFINED)
                    .final_layout(vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL),
                vk::AttachmentDescription::default()
                    .format(depth_format)
                    .samples(vk::SampleCountFlags::TYPE_1)
                    .load_op(vk::AttachmentLoadOp::CLEAR)
                    .store_op(vk::AttachmentStoreOp::DONT_CARE)
                    .initial_layout(vk::ImageLayout::UNDEFINED)
                    .final_layout(vk::ImageLayout::DEPTH_STENCIL_ATTACHMENT_OPTIMAL),
            ];
            let depth = vk::AttachmentReference {
                attachment: 1,
                layout: vk::ImageLayout::DEPTH_STENCIL_ATTACHMENT_OPTIMAL,
            };
            // The transient depth attachment is shared across both eyes and all frames.
            let stages = vk::PipelineStageFlags::EARLY_FRAGMENT_TESTS
                | vk::PipelineStageFlags::LATE_FRAGMENT_TESTS
                | vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT;
            let deps = [vk::SubpassDependency::default()
                .src_subpass(vk::SUBPASS_EXTERNAL)
                .dst_subpass(0)
                .src_stage_mask(stages)
                .dst_stage_mask(stages)
                .src_access_mask(
                    vk::AccessFlags::DEPTH_STENCIL_ATTACHMENT_WRITE
                        | vk::AccessFlags::COLOR_ATTACHMENT_WRITE,
                )
                .dst_access_mask(
                    vk::AccessFlags::DEPTH_STENCIL_ATTACHMENT_READ
                        | vk::AccessFlags::DEPTH_STENCIL_ATTACHMENT_WRITE
                        | vk::AccessFlags::COLOR_ATTACHMENT_WRITE,
                )];
            let colors = [vk::AttachmentReference {
                attachment: 0,
                layout: vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL,
            }];
            let subpass = [vk::SubpassDescription::default()
                .pipeline_bind_point(vk::PipelineBindPoint::GRAPHICS)
                .color_attachments(&colors)
                .depth_stencil_attachment(&depth)];
            r.pass = d.create_render_pass(
                &vk::RenderPassCreateInfo::default()
                    .attachments(&attachment)
                    .subpasses(&subpass)
                    .dependencies(&deps),
                None,
            )?;
            r.create_pipeline()?;
            r.pool = d.create_command_pool(
                &vk::CommandPoolCreateInfo::default()
                    .queue_family_index(gpu.family)
                    .flags(vk::CommandPoolCreateFlags::RESET_COMMAND_BUFFER),
                None,
            )?;
            r.commands = d.allocate_command_buffers(
                &vk::CommandBufferAllocateInfo::default()
                    .command_pool(r.pool)
                    .command_buffer_count(images.len() as u32)
                    .level(vk::CommandBufferLevel::PRIMARY),
            )?;
            ensure!(!r.commands.is_empty(), "Empty swapchain");
            r.atlas.upload(r.commands[0])?;
            if gpu.stamp_bits > 0 && gpu.stamp_ns > 0. {
                r.timestamps = d.create_query_pool(
                    &vk::QueryPoolCreateInfo::default()
                        .query_type(vk::QueryType::TIMESTAMP)
                        .query_count(2 * images.len() as u32),
                    None,
                )?;
            }
            for &image in images {
                r.panels.push(Buffer::new(
                    gpu,
                    1024 * 1024,
                    vk::BufferUsageFlags::VERTEX_BUFFER,
                )?);
                r.fences
                    .push(d.create_fence(&vk::FenceCreateInfo::default(), None)?);
                for layer in 0..2 {
                    let range = vk::ImageSubresourceRange::default()
                        .aspect_mask(vk::ImageAspectFlags::COLOR)
                        .level_count(1)
                        .base_array_layer(layer)
                        .layer_count(1);
                    let view = d.create_image_view(
                        &vk::ImageViewCreateInfo::default()
                            .image(vk::Image::from_raw(image))
                            .view_type(vk::ImageViewType::TYPE_2D)
                            .format(format)
                            .subresource_range(range),
                        None,
                    )?;
                    r.views.push(view);
                    r.targets.push(
                        d.create_framebuffer(
                            &vk::FramebufferCreateInfo::default()
                                .render_pass(r.pass)
                                .attachments(&[view, r.depth.view])
                                .width(extent.width)
                                .height(extent.height)
                                .layers(1),
                            None,
                        )?,
                    );
                }
            }
        }
        Ok(r)
    }

    unsafe fn create_pipeline(&mut self) -> Result<()> {
        let d = &self.gpu.device;
        for bytes in [
            include_bytes!(concat!(env!("OUT_DIR"), "/bench.vert.spv")).as_slice(),
            include_bytes!(concat!(env!("OUT_DIR"), "/bench.frag.spv")).as_slice(),
        ] {
            let words = ash::util::read_spv(&mut Cursor::new(bytes))?;
            self.shaders.push(
                d.create_shader_module(&vk::ShaderModuleCreateInfo::default().code(&words), None)?,
            );
        }
        let stages = [vk::ShaderStageFlags::VERTEX, vk::ShaderStageFlags::FRAGMENT]
            .into_iter()
            .zip(&self.shaders)
            .map(|(stage, &shader)| {
                vk::PipelineShaderStageCreateInfo::default()
                    .stage(stage)
                    .module(shader)
                    .name(c"main")
            })
            .collect::<Vec<_>>();
        self.layout = d.create_pipeline_layout(
            &vk::PipelineLayoutCreateInfo::default().set_layouts(&[self.atlas.layout]),
            None,
        )?;
        let bindings = [vk::VertexInputBindingDescription::default()
            .binding(0)
            .stride(40)
            .input_rate(vk::VertexInputRate::VERTEX)];
        let attrs = [
            (0, 0, vk::Format::R32G32B32_SFLOAT),
            (1, 12, vk::Format::R32G32B32_SFLOAT),
            (2, 24, vk::Format::R32G32B32A32_SFLOAT),
        ]
        .map(
            |(location, offset, format)| vk::VertexInputAttributeDescription {
                binding: 0,
                location,
                format,
                offset,
            },
        );
        let vertex = vk::PipelineVertexInputStateCreateInfo::default()
            .vertex_binding_descriptions(&bindings)
            .vertex_attribute_descriptions(&attrs);
        let assembly = vk::PipelineInputAssemblyStateCreateInfo::default()
            .topology(vk::PrimitiveTopology::TRIANGLE_LIST);
        let size = self.area.extent;
        let views = [vk::Viewport::default()
            .width(size.width as f32)
            .height(size.height as f32)
            .max_depth(1.)];
        let scissors = [self.area];
        let viewport = vk::PipelineViewportStateCreateInfo::default()
            .viewports(&views)
            .scissors(&scissors);
        // 0 = panels and room. 1..3 = standard, 4..6 = additive, in Back/None/Front order.
        // Overlay, then three cull variants each for opaque, additive and alpha surfaces.
        for id in 0..10 {
            let cull = if id == 0 {
                vk::CullModeFlags::NONE
            } else {
                [
                    vk::CullModeFlags::BACK,
                    vk::CullModeFlags::NONE,
                    vk::CullModeFlags::FRONT,
                ][(id - 1) % 3]
            };
            let depth = vk::PipelineDepthStencilStateCreateInfo::default()
                .depth_test_enable(id > 0)
                .depth_write_enable(id > 0 && id < 4)
                .depth_compare_op(vk::CompareOp::LESS);
            let raster = vk::PipelineRasterizationStateCreateInfo::default()
                .line_width(1.)
                .cull_mode(cull)
                .front_face(vk::FrontFace::COUNTER_CLOCKWISE)
                .polygon_mode(vk::PolygonMode::FILL);
            let samples = vk::PipelineMultisampleStateCreateInfo::default()
                .rasterization_samples(vk::SampleCountFlags::TYPE_1);
            let additive = (4..7).contains(&id);
            let channels = [vk::PipelineColorBlendAttachmentState::default()
                .blend_enable(true)
                .src_color_blend_factor(vk::BlendFactor::SRC_ALPHA)
                .dst_color_blend_factor(if additive {
                    vk::BlendFactor::ONE
                } else {
                    vk::BlendFactor::ONE_MINUS_SRC_ALPHA
                })
                .src_alpha_blend_factor(if additive {
                    vk::BlendFactor::ZERO
                } else {
                    vk::BlendFactor::ONE
                })
                .dst_alpha_blend_factor(if additive {
                    vk::BlendFactor::ONE
                } else {
                    vk::BlendFactor::ONE_MINUS_SRC_ALPHA
                })
                .color_write_mask(vk::ColorComponentFlags::RGBA)];
            let blend = vk::PipelineColorBlendStateCreateInfo::default().attachments(&channels);
            let ci = vk::GraphicsPipelineCreateInfo::default()
                .stages(&stages)
                .vertex_input_state(&vertex)
                .input_assembly_state(&assembly)
                .viewport_state(&viewport)
                .rasterization_state(&raster)
                .multisample_state(&samples)
                .depth_stencil_state(&depth)
                .color_blend_state(&blend)
                .layout(self.layout)
                .render_pass(self.pass);
            self.pipelines.push(
                d.create_graphics_pipelines(vk::PipelineCache::null(), &[ci], None)
                    .map_err(|(_, e)| e)?[0],
            );
        }
        Ok(())
    }

    // Retire the preceding submission in the slack after xrEndFrame. Never
    // wait for the just-submitted frame here. A busy fence falls back to draw
    // on actual image reuse, including on a single-image runtime.
    pub fn retire_previous(&mut self, current: usize) -> Result<()> {
        if let Some(old) = self.previous.replace(current) {
            if old != current && self.pending[old] {
                self.collect(old, false)?;
            }
        }
        Ok(())
    }

    fn collect(&mut self, index: usize, blocking: bool) -> Result<()> {
        let d = &self.gpu.device;
        let fence = self.fences[index];
        let q = (index * 2) as u32;
        let timed = self.timestamps != vk::QueryPool::null();
        let mut gpu_ms = None;
        unsafe {
            if blocking {
                d.wait_for_fences(&[fence], true, u64::MAX)?;
            } else if !d.get_fence_status(fence)? {
                return Ok(());
            }
            if timed {
                // The emulator's transfer path returned corrupt timestamps.
                // Read completed queries directly once the image fence signals.
                // Without WAIT_BIT a driver may still report NOT_READY on a
                // non-blocking poll; defer collection to reuse rather than
                // failing the session.
                let mut ticks = [0_u64; 2];
                let flags = if blocking {
                    vk::QueryResultFlags::TYPE_64 | vk::QueryResultFlags::WAIT
                } else {
                    vk::QueryResultFlags::TYPE_64
                };
                match d.get_query_pool_results(self.timestamps, q, &mut ticks, flags) {
                    Ok(()) => {
                        let mask = u64::MAX >> 64u32.saturating_sub(self.gpu.stamp_bits);
                        let elapsed = ticks[1].wrapping_sub(ticks[0]) & mask;
                        if elapsed > 0 {
                            gpu_ms = Some(elapsed as f64 * self.gpu.stamp_ns as f64 / 1e6);
                        }
                    }
                    Err(vk::Result::NOT_READY) if !blocking => return Ok(()),
                    Err(e) => return Err(e.into()),
                }
            }
            d.reset_fences(&[fence])?;
        }
        self.completed[index] = gpu_ms;
        self.pending[index] = false;
        Ok(())
    }

    pub fn needs_collection(&self, index: usize) -> bool {
        self.pending[index]
    }

    pub fn draw(
        &mut self,
        index: usize,
        eyes: &[xr::View],
        bench: &Bench,
        ui: &Ui,
    ) -> Result<Option<f64>> {
        let d = &self.gpu.device;
        let cmd = self.commands[index];
        let fence = self.fences[index];
        let q = (index * 2) as u32;
        let timed = self.timestamps != vk::QueryPool::null();
        if self.pending[index] {
            self.collect(index, true)?;
        }
        let gpu_ms = self.completed[index].take();
        unsafe {
            let frame = &mut self.frames[index];
            if self.uploaded[index] != Some(ui.revision) {
                self.panels[index].write(bytes(&ui.vertices))?;
                self.uploaded[index] = Some(ui.revision);
            }
            ensure!(eyes.len() == 2, "Stereo views required");
            for (eye, view) in eyes.iter().enumerate() {
                let data = crate::view::constants(view, bench, self.encode);
                frame.write_at(
                    eye * EYE_STRIDE,
                    std::slice::from_raw_parts(data.as_ptr().cast(), std::mem::size_of_val(&data)),
                )?;
            }
            let (first, n) = self.ranges[bench.shape];
            let draws = [
                [ui.world_end, 1, 0, 0],
                [n, bench.count(), first, 0],
                [ui.vertices.len() as u32 - ui.world_end, 1, ui.world_end, 0],
            ];
            frame.write_at(
                DRAWS,
                std::slice::from_raw_parts(draws.as_ptr().cast(), std::mem::size_of_val(&draws)),
            )?;
            let pipeline = bench.cull
                + if matches!(bench.mat, 2 | 3) {
                    4
                } else if bench.mat == 1 || bench.opacity < 1.0 {
                    7
                } else {
                    1
                };
            // All variable draw parameters live in the mapped buffer. A pipeline
            // change is the only reason to re-record for this framebuffer.
            if self.recorded[index] != Some(pipeline) {
                if self.recorded[index].is_some() {
                    d.reset_command_buffer(cmd, vk::CommandBufferResetFlags::empty())?;
                }
                d.begin_command_buffer(cmd, &vk::CommandBufferBeginInfo::default())?;
                if timed {
                    d.cmd_reset_query_pool(cmd, self.timestamps, q, 2);
                    d.cmd_write_timestamp(
                        cmd,
                        vk::PipelineStageFlags::TOP_OF_PIPE,
                        self.timestamps,
                        q,
                    );
                }
                for eye in 0..2 {
                    let clear = [
                        vk::ClearValue {
                            color: vk::ClearColorValue {
                                float32: [0., 0., 0., 0.],
                            },
                        },
                        vk::ClearValue {
                            depth_stencil: vk::ClearDepthStencilValue {
                                depth: 1.,
                                stencil: 0,
                            },
                        },
                    ];
                    let pass = vk::RenderPassBeginInfo::default()
                        .render_pass(self.pass)
                        .framebuffer(self.targets[2 * index + eye])
                        .render_area(self.area)
                        .clear_values(&clear);
                    d.cmd_begin_render_pass(cmd, &pass, vk::SubpassContents::INLINE);
                    let bind = vk::PipelineBindPoint::GRAPHICS;
                    d.cmd_bind_descriptor_sets(
                        cmd,
                        bind,
                        self.layout,
                        0,
                        &[self.atlas.sets[2 * index + eye]],
                        &[],
                    );
                    let panel = self.panels[index].handle;
                    for (i, (p, buffer)) in [(0, panel), (pipeline, self.models.handle), (0, panel)]
                        .into_iter()
                        .enumerate()
                    {
                        d.cmd_bind_pipeline(cmd, bind, self.pipelines[p]);
                        d.cmd_bind_vertex_buffers(cmd, 0, &[buffer], &[0]);
                        d.cmd_draw_indirect(cmd, frame.handle, (DRAWS + 16 * i) as u64, 1, 16);
                    }
                    d.cmd_end_render_pass(cmd);
                }
                if timed {
                    d.cmd_write_timestamp(
                        cmd,
                        vk::PipelineStageFlags::BOTTOM_OF_PIPE,
                        self.timestamps,
                        q + 1,
                    );
                }
                d.end_command_buffer(cmd)?;
                self.recorded[index] = Some(pipeline);
            }
            d.queue_submit(
                self.gpu.queue,
                &[vk::SubmitInfo::default().command_buffers(&[cmd])],
                fence,
            )?;
        }
        self.pending[index] = true;
        Ok(gpu_ms)
    }
}
